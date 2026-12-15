//! Explore a package, its consumers, and the files supplied by the installed language adapter.

use crate::app::dependencies::management::{Event as Edit, Phase, Session};
use crate::infrastructure::language_server::dependencies::management::Action;
use crate::{
    app::{App, Message, dependencies::Event},
    domain::language::dependencies::{Kind, Origin, Package, PlatformStatus, SourceKind, Target},
    i18n::Key,
    ui::{
        ellipsis,
        icons::{Icon, sized_icon},
        presentation::divider,
        theme::{self, iced},
        tooltip,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{button, column, container, row, text},
};

fn action<'a>(label: String, event: Event) -> Element<'a, Message> {
    action_at(label, event, "")
}
fn action_at<'a>(label: String, event: Event, context: &str) -> Element<'a, Message> {
    let glyph = match event {
        Event::Members => Some(Icon::Back),
        Event::Open(_) | Event::Archive(_) => Some(Icon::Code),
        Event::Manage(Edit::Start(Action::Add, _)) => Some(Icon::Plus),
        _ => None,
    };
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        line = line.push(sized_icon(glyph, theme::MUTED, 15.));
    }
    control(line.push(text(label).size(13)), event, context)
}

fn control<'a>(
    content: impl Into<Element<'a, Message>>,
    event: Event,
    context: &str,
) -> Element<'a, Message> {
    let id = match &event {
        Event::Manage(Edit::Close) => "dependency-operation-close".to_owned(),
        _ => format!("dependency-{context}-{event:?}"),
    };
    let primary = matches!(
        event,
        Event::Manage(Edit::Start(Action::Add, _) | Edit::Confirm | Edit::Prepare)
    );
    let result = matches!(
        event,
        Event::Member(_)
            | Event::Select(_)
            | Event::Open(_)
            | Event::Archive(_)
            | Event::More
            | Event::Members
    );
    let message = Message::Dependencies(event);
    let button = button(content)
        .height(Length::Shrink)
        .width(Length::Fill)
        .padding([6, 8])
        .style(move |palette, status| {
            if primary {
                theme::primary(palette, status)
            } else {
                theme::tree_item(false)(palette, status)
            }
        })
        .on_press(message.clone());
    if result {
        return crate::ui::focus::tree_row(id, button, message, 0, None, None);
    }
    crate::ui::focus::control(
        id,
        button,
        Some(message),
        |id| Message::Dependencies(Event::Focus(id)),
        |message, _| message,
    )
}

fn version<'a>(version: &str) -> Element<'a, Message> {
    container(ellipsis::compact_text(version.to_owned(), 11.))
        .max_width(88)
        .padding([3, 6])
        .style(theme::badge)
        .into()
}

fn package_row<'a>(
    package: &Package,
    detail: Option<String>,
    event: Event,
    context: &str,
) -> Element<'a, Message> {
    let mut heading = row![ellipsis::text(package.name.clone(), 13.)]
        .width(Length::Fill)
        .spacing(8)
        .align_y(Alignment::Center);
    if !package.version.is_empty() {
        heading = heading.push(version(&package.version));
    }
    let mut content = column![heading].spacing(3).width(Length::Fill);
    if let Some(detail) = detail {
        content = content.push(caption(detail));
    }
    control(content, event, context)
}

fn section<'a>(label: String, count: usize) -> Element<'a, Message> {
    column![
        divider(),
        row![
            text(label)
                .size(12)
                .font(theme::semibold())
                .width(Length::Fill),
            version(&count.to_string()),
        ]
        .padding([0, 2])
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(7)
    .padding(iced::padding::top(6))
    .into()
}

fn summary<'a>(app: &App, package: &Package) -> Element<'a, Message> {
    let origin = match package.origin {
        Origin::Workspace => Key::DependencyWorkspace,
        Origin::Local => Key::DependencyLocal,
        Origin::Registry => Key::DependencyRegistry,
        Origin::Git => Key::DependencyGit,
        Origin::Standard => Key::DependencyStandard,
        Origin::Extension => Key::DependencyExtension,
        Origin::Runtime => Key::DependencyInterpreter,
    };
    let mut details = row![caption(app.i18n.text(origin))]
        .spacing(8)
        .align_y(Alignment::Center);
    if !package.version.is_empty() {
        details = details.push(version(&package.version));
    }
    container(
        row![
            container(sized_icon(Icon::Cube, theme::BLUE, 19.))
                .center(34.)
                .style(theme::badge),
            column![
                ellipsis::text_with_font(package.name.clone(), 16., theme::semibold()),
                details,
            ]
            .spacing(5)
            .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .width(Length::Fill)
    .style(theme::tooltip)
    .into()
}

fn panel_status(symbol: Icon, label: String, retry: Option<String>) -> Element<'static, Message> {
    let mut status = column![
        container(sized_icon(symbol, theme::BLUE, 20.))
            .center(36.)
            .style(theme::badge),
        caption(label),
    ]
    .spacing(8);
    if let Some(label) = retry {
        status = status.push(action(label, Event::Refresh));
    }
    container(status)
        .padding(12)
        .width(Length::Fill)
        .style(theme::tooltip)
        .into()
}

fn caption(label: String) -> Element<'static, Message> {
    text(label).size(12).style(theme::MUTED.text()).into()
}

fn manage(label: String, event: Edit) -> Element<'static, Message> {
    action(label, Event::Manage(event))
}
fn operation(app: &App, session: &Session) -> Element<'static, Message> {
    let t = |key| app.i18n.text(key);
    let request = &session.request;
    let title = match request.action {
        Action::Add => Key::DependencyAdd,
        Action::Update => Key::DependencyUpdate,
        Action::Remove => Key::DependencyRemove,
    };
    let mut pane = column![
        text(t(title)).font(theme::semibold()).size(15),
        text(session.member_name.clone()).size(13)
    ]
    .spacing(6);
    let event = |edit| Message::Dependencies(Event::Manage(edit));
    if request.action != Action::Add {
        pane = pane.push(caption(if request.alias.is_empty() {
            request.name.clone()
        } else {
            request.alias.clone()
        }));
    }
    match &session.phase {
        Phase::Input => {
            if request.action == Action::Add {
                pane = pane.push(
                    theme::compact_field(&t(Key::DependencyName), &request.name)
                        .id("dependency-name")
                        .on_input(|s| Message::Dependencies(Event::Manage(Edit::Name(s))))
                        .on_submit(event(Edit::Prepare)),
                );
            }
            if request.action != Action::Remove {
                pane = pane.push(
                    theme::compact_field(&t(Key::DependencyVersion), &request.version)
                        .id("dependency-version")
                        .on_input(|s| Message::Dependencies(Event::Manage(Edit::Version(s))))
                        .on_submit(event(Edit::Prepare)),
                );
            }
            pane = pane.push(manage(t(Key::DependencyReview), Edit::Prepare));
        }
        Phase::Preparing => pane = pane.push(caption(t(Key::Loading))),
        Phase::Review(plan) | Phase::Running(plan) | Phase::Finished(plan, _) => {
            pane = pane
                .push(caption(plan.directory.display().to_string()))
                .push(text(plan.display()).font(iced::Font::MONOSPACE).size(12));
            match &session.phase {
                Phase::Review(_) => {
                    for file in plan.files().iter().take(session.shown) {
                        pane = pane.push(caption(
                            file.strip_prefix(&plan.root)
                                .unwrap_or(file)
                                .display()
                                .to_string(),
                        ));
                    }
                    if plan.files().len() > session.shown {
                        pane = pane.push(manage(t(Key::DependencyMore), Edit::More));
                    }
                    pane = pane
                        .push(caption(t(Key::DependencyTrust)))
                        .push(manage(t(Key::DependencyRun), Edit::Confirm));
                }
                Phase::Running(_) => pane = pane.push(caption(t(Key::DependencyRunning))),
                Phase::Finished(_, report) => {
                    let key = match report.result {
                        Ok(()) if report.changes.is_empty() => Key::DependencyUnchanged,
                        Ok(()) => Key::DependencyDone,
                        Err(crate::domain::Failure::Storage) => Key::DependencyStale,
                        Err(crate::domain::Failure::MissingTool) => Key::DependencyManagerMissing,
                        Err(_) => Key::DependencyFailed,
                    };
                    pane = pane
                        .push(caption(t(key)))
                        .push(manage(t(Key::TestClose), Edit::Close));
                    for change in report.changes.iter().take(session.shown) {
                        let label = change
                            .path
                            .strip_prefix(&plan.root)
                            .unwrap_or(&change.path)
                            .display()
                            .to_string();
                        pane = pane.push(action(
                            label,
                            Event::Open(Target {
                                path: change.path.clone(),
                                line: 0,
                                character: 0,
                            }),
                        ));
                        if !change.preview.is_empty() {
                            pane = pane.push(
                                text(change.preview.clone())
                                    .font(iced::Font::MONOSPACE)
                                    .size(12),
                            );
                        }
                    }
                    if report.changes.len() > session.shown {
                        pane = pane.push(manage(t(Key::DependencyMore), Edit::More));
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(key) = session.error {
        pane = pane.push(caption(t(key)));
    }
    if matches!(
        session.phase,
        Phase::Input | Phase::Preparing | Phase::Review(_)
    ) {
        pane = pane.push(manage(t(Key::Cancel), Edit::Close));
    }
    pane.into()
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    if let Some(session) = app.dependency_session() {
        return operation(app, session);
    }
    let state = &app.dependencies;
    let t = |key| app.i18n.text(key);
    if state.loading {
        return panel_status(Icon::Refresh, t(Key::Loading), None);
    }
    if state.error.is_some() {
        return panel_status(
            Icon::Warning,
            t(Key::DependencyReadError),
            Some(t(Key::Retry)),
        );
    }
    let Some(graph) = &state.graph else {
        return panel_status(Icon::Cube, t(Key::DependencyNoModel), None);
    };
    let input = theme::text_field(&t(Key::DependencySearch), &state.query)
        .id("dependency-search")
        .on_input(|s| Message::Dependencies(Event::Search(s)))
        .on_submit(Message::Dependencies(Event::FirstResult));
    let mut search = row![sized_icon(Icon::Search, theme::MUTED, 17.), input]
        .spacing(8)
        .align_y(Alignment::Center);
    if !state.query.is_empty() {
        let event = Message::Dependencies(Event::Search(String::new()));
        let clear = button(sized_icon(Icon::Close, theme::MUTED, 15.))
            .width(26)
            .height(26)
            .padding(4)
            .style(theme::tree_item(false))
            .on_press(event.clone());
        search = search.push(tooltip::view(
            crate::ui::focus::control(
                "dependency-search-clear",
                clear,
                Some(event),
                |id| Message::Dependencies(Event::Focus(id)),
                |event, _| event,
            ),
            text(t(Key::DependencyClearSearch)).size(12),
            tooltip::Position::Bottom,
        ));
    }
    let mut content = column![search].spacing(8).width(Length::Fill);
    if state.has_declared_graph() {
        content = content.push(
            container(caption(t(Key::DependencyDeclaredOnly)))
                .width(Length::Fill)
                .padding([6, 8])
                .style(theme::badge),
        );
    }
    if let Some(ids) = &state.candidates {
        if ids.is_empty() {
            content = content.push(caption(t(Key::DependencySymbolMissing)));
        } else {
            content = content.push(caption(t(Key::DependencySymbolChoices)));
            for id in ids {
                content = content.push(package_row(
                    &graph.packages[id],
                    None,
                    Event::Select(id.clone()),
                    "symbol",
                ));
            }
            return content.into();
        }
    }
    if !state.query.is_empty() {
        let matches = state.results();
        if matches.is_empty() {
            return content.push(caption(t(Key::DependencyNoMatches))).into();
        }
        for id in matches.iter().take(state.shown) {
            content = content.push(package_row(
                &graph.packages[*id],
                None,
                Event::Select((*id).to_owned()),
                "result",
            ));
        }
        if matches.len() > state.shown {
            content = content.push(action(t(Key::DependencyMore), Event::More));
        }
        return content.into();
    }
    let Some((id, package)) = state
        .selected
        .as_ref()
        .and_then(|id| graph.packages.get(id).map(|p| (id, p)))
    else {
        content = content.push(section(t(Key::DependencyMembers), graph.members.len()));
        for id in &graph.members {
            content = content.push(package_row(
                &graph.packages[id],
                None,
                Event::Member(id.clone()),
                "member",
            ));
        }
        return content.into();
    };
    content = content.push(action(t(Key::DependencyMembers), Event::Members));
    content = content.push(summary(app, package));
    if graph.manages_dependencies
        && let Some(member_id) = &state.member
    {
        if member_id == id {
            content = content.push(manage(
                t(Key::DependencyAdd),
                Edit::Start(Action::Add, None),
            ));
        } else {
            let member = &graph.packages[member_id];
            for (index, edge) in member
                .dependencies
                .iter()
                .enumerate()
                .filter(|(_, edge)| edge.declared() && &edge.package == id)
            {
                let mut scope = edge.alias.clone();
                if let Some(group) = match edge.kind {
                    Kind::Normal => None,
                    Kind::Dev => Some(Key::DependencyDev),
                    Kind::Peer => Some(Key::DependencyPeer),
                    Kind::Test => Some(Key::DependencyTest),
                    Kind::Build => Some(Key::DependencyBuild),
                } {
                    scope.push_str(&format!(" · {}", t(group)));
                }
                if let Some(platform) = &edge.platform {
                    scope.push_str(&format!(" · {platform}"));
                }
                if scope != package.name {
                    content = content.push(caption(scope));
                }
                content = content
                    .push(manage(
                        t(Key::DependencyUpdate),
                        Edit::Start(Action::Update, Some(index)),
                    ))
                    .push(manage(
                        t(Key::DependencyRemove),
                        Edit::Start(Action::Remove, Some(index)),
                    ));
            }
        }
    }
    if let Some(interpreter) = &package.interpreter {
        content = content
            .push(caption(t(Key::DependencyInterpreter)))
            .push(caption(interpreter.version.clone()))
            .push(caption(interpreter.executable.display().to_string()));
    }
    if let Some(status) = package.platform_status {
        content = content.push(caption(t(match status {
            PlatformStatus::Success => Key::DependencyPlatformCompatible,
            PlatformStatus::Missing => Key::DependencyPlatformMissing,
            PlatformStatus::Failed => Key::DependencyPlatformIncompatible,
        })));
    } else if package.installed == Some(false) {
        content = content.push(caption(t(Key::DependencyMissing)));
    } else if let Some(actual) = &package.installed_version
        && actual != &package.version
    {
        let mut args = crate::i18n::FluentArgs::new();
        args.set("version", actual.as_str());
        content = content.push(caption(
            app.i18n.format(Key::DependencyInstalledVersion, &args),
        ));
    }
    let mut chain = vec![id.as_str()];
    while let Some(parent) = state.parents.get(*chain.last().unwrap()) {
        chain.push(parent);
    }
    if chain.len() > 1 {
        chain.reverse();
        content = content.push(caption(
            chain
                .iter()
                .map(|id| graph.packages[*id].name.as_str())
                .collect::<Vec<_>>()
                .join(" → "),
        ));
    }
    for (key, target) in [
        (
            Key::DependencyManifest,
            package.manifest.as_ref().map(|path| Target {
                path: path.clone(),
                line: 0,
                character: 0,
            }),
        ),
        (Key::DependencyLock, package.locked.clone()),
        (
            match package.source_kind {
                Some(SourceKind::Stub) => Key::DependencyStub,
                Some(SourceKind::Declaration) => Key::DependencyDeclaration,
                None => Key::DependencySource,
            },
            package.source.as_ref().map(|path| Target {
                path: path.clone(),
                line: 0,
                character: 0,
            }),
        ),
    ] {
        if let Some(target) = target {
            content = content.push(action(t(key), Event::Open(target)));
        }
    }
    if package.archive.is_some() && package.source.is_none() {
        content = content.push(action(t(Key::DependencySource), Event::Archive(id.clone())));
    }
    for (indirect, label) in [
        (false, Key::DependencyDirect),
        (true, Key::DependencyIndirect),
    ] {
        let mut edges = package
            .dependencies
            .iter()
            .filter(|e| e.indirect == indirect)
            .peekable();
        if edges.peek().is_none() {
            continue;
        }
        content = content.push(section(t(label), edges.clone().count()));
        let mut group = column![].spacing(2);
        for (index, edge) in edges.enumerate() {
            let target = &graph.packages[&edge.package];
            let kind = match edge.kind {
                Kind::Normal => None,
                Kind::Dev => Some(Key::DependencyDev),
                Kind::Build => Some(Key::DependencyBuild),
                Kind::Peer => Some(Key::DependencyPeer),
                Kind::Test => Some(Key::DependencyTest),
            };
            let mut details = Vec::new();
            if edge.alias != target.name {
                details.push(edge.alias.clone());
            }
            if let Some(req) = &edge.requirement
                && !req.is_empty()
            {
                let mut args = crate::i18n::FluentArgs::new();
                args.set("version", req.as_str());
                details.push(app.i18n.format(Key::DependencyRequirement, &args));
            }
            if let Some(kind) = kind {
                details.push(t(kind));
            }
            if edge.optional {
                details.push(t(Key::DependencyOptional));
            }
            if let Some(platform) = &edge.platform {
                details.push(platform.clone());
            }
            group = group.push(package_row(
                target,
                (!details.is_empty()).then(|| details.join(" · ")),
                Event::Select(edge.package.clone()),
                &format!("edge-{indirect}-{index}"),
            ));
        }
        content = content.push(group);
    }
    if graph.members.contains(id) && package.dependencies.is_empty() {
        content = content.push(caption(t(Key::DependencyNoEntries)));
    }
    if let Some(features) = &package.active_features {
        if features.is_empty() {
            content = content.push(caption(t(Key::DependencyNoFeatures)));
        } else {
            let mut args = crate::i18n::FluentArgs::new();
            args.set("features", features.join(", "));
            content = content.push(caption(app.i18n.format(Key::DependencyFeatures, &args)));
        }
    }
    if !package.build_targets.is_empty() {
        content = content.push(section(
            t(Key::DependencyTargets),
            package.build_targets.len(),
        ));
    }
    for (index, target) in package.build_targets.iter().enumerate() {
        let mut args = crate::i18n::FluentArgs::new();
        args.set("kind", target.kind.as_str());
        args.set("name", target.name.as_str());
        args.set("edition", target.edition.as_str());
        let label = app.i18n.format(Key::DependencyCargoTarget, &args);
        content = content.push(action_at(
            label,
            Event::Open(Target {
                path: target.source.clone(),
                line: 0,
                character: 0,
            }),
            &format!("target-{index}"),
        ));
        if let Some(required) = &target.requires
            && !required.is_empty()
        {
            args.set("features", required.join(", "));
            content = content.push(caption(
                app.i18n.format(Key::DependencyRequiredFeatures, &args),
            ));
        }
    }
    let mut users = graph
        .packages
        .iter()
        .filter(|(_, p)| p.dependencies.iter().any(|e| &e.package == id))
        .peekable();
    if users.peek().is_some() {
        content = content.push(section(t(Key::DependencyUsedBy), users.clone().count()));
        for (id, package) in users {
            content = content.push(package_row(
                package,
                None,
                Event::Select(id.clone()),
                "consumer",
            ));
        }
    }
    content.into()
}
