use super::{
    GitPanel,
    selection::{Event as SelectionEvent, Target as SelectionTarget},
};
use crate::ui::presentation::{
    IconButton, center_message, divider, error_key, short, vertical_divider,
};
use crate::ui::theme::iced;
use Event as Message;

use crate::ui::focus::KeyboardButton;
use crate::ui::tooltip;
use crate::{
    domain::repository::{Branch, ReferenceKind, project::BranchKey},
    i18n::Key,
    ui::{
        changed_tree, context_menu, ellipsis, file_icons, focus, graph,
        icons::{Icon, icon},
        theme, tool_rail,
    },
};
use iced::{
    Alignment, Element, Font, Length, Size,
    widget::{
        Column, Row, button, column, container, pane_grid, responsive, row, scrollable, space, text,
    },
};

/// Show Git work in the shared status bar, including when the panel is hidden.
pub(crate) fn activity<'a>(app: View<'a>) -> Option<Element<'a, Message>> {
    let status = if app.state.git_actions.pending {
        Key::GitWorking
    } else if app.state.history_loading {
        Key::LoadingHistory
    } else if app.loading || app.state.changes_loading {
        Key::Loading
    } else {
        return None;
    };
    Some(
        container(tooltip::view(
            row![
                icon(Icon::Branch, theme::MUTED),
                container(ellipsis::compact_text(app.i18n.text(status), 12.)).max_width(180)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            text(app.i18n.text(status)).size(12),
            tooltip::Position::Top,
        ))
        .id("git-activity")
        .into(),
    )
}

pub(crate) fn view<'a>(app: View<'a>) -> Element<'a, Message> {
    let content: Element<'_, Message> = if let Some(error) = app.repository_error {
        center_message(app.i18n, error_key(error))
    } else if app.repository.is_some() {
        container(
            pane_grid(&app.state.git_panes, |_, panel, _| {
                let id = match panel {
                    GitPanel::Branches => "git-branches",
                    GitPanel::Commits => "git-commits",
                    GitPanel::Files => "git-files",
                };
                pane_grid::Content::new(
                    container(responsive(move |size| match panel {
                        GitPanel::Branches => branches(app, size.width),
                        GitPanel::Commits => commits(app),
                        GitPanel::Files => changed_files(app, size.width),
                    }))
                    .id(id)
                    .width(Length::Fill)
                    .height(Length::Fill),
                )
            })
            .spacing(theme::GIT_PANE_SPACING)
            .min_size(theme::GIT_PANE_MIN_SIZE)
            .on_resize(6, Message::ResizeGit)
            .style(theme::panes)
            .height(Length::Fill),
        )
        .style(theme::separator)
        .height(Length::Fill)
        .into()
    } else {
        space().width(Length::Fill).height(Length::Fill).into()
    };
    let tools = responsive(move |size| rail::view(app, size.height))
        .width(rail::WIDTH)
        .height(Length::Fill);
    let separator = vertical_divider();
    let content = row![tools, separator, content].height(Length::Fill);
    container(column![
        responsive(move |size| header(app, size.width)).height(Length::Shrink),
        divider(),
        content
    ])
    .height(Length::Fill)
    .style(theme::panel)
    .into()
}

fn header<'a>(app: View<'a>, width: f32) -> Element<'a, Message> {
    let toolbar_width = rail::WIDTH + 1.;
    let regions = app.state.git_panes.layout().pane_regions(
        theme::GIT_PANE_SPACING,
        theme::GIT_PANE_MIN_SIZE,
        Size::new((width - toolbar_width).max(0.), 1.),
    );
    let commits = app
        .state
        .git_panes
        .iter()
        .find_map(|(pane, panel)| {
            matches!(panel, GitPanel::Commits)
                .then(|| regions.get(pane))
                .flatten()
        })
        .copied()
        .unwrap_or_default();
    let commits_x = (commits.x + toolbar_width).max(112.);
    let left = if app.editor_log { 0. } else { commits_x };
    let mut bar = Row::new().align_y(Alignment::Center);
    let narrow = width - left < 240.;
    let hide = || {
        focus::panel(
            container(IconButton::Compact.keyboard_view(
                "git-hide-action",
                app.i18n,
                Icon::Minus,
                Key::HidePanel,
                Some(Message::Hide),
            ))
            .id("git-hide")
            .padding([0, 4]),
        )
    };
    if !app.editor_log {
        let mut title = row![log_tabs(app)].align_y(Alignment::Center);
        if narrow {
            title = title.push(hide());
        }
        bar = bar.push(container(title).width(left).padding([0, 4]));
    }
    bar = bar.push(focus::toolbar(filters::toolbar(
        app,
        (width - left - if app.editor_log || narrow { 0. } else { 32. }).max(96.),
    )));
    if !app.editor_log && !narrow {
        bar = bar.push(hide());
    }
    container(bar).center_y(theme::PANEL_HEADER_HEIGHT).into()
}

fn selectable_group<'a>(
    app: View<'_>,
    target: SelectionTarget,
    path: String,
    depth: usize,
    expanded: bool,
    content: iced::widget::Button<'a, Message>,
) -> Element<'a, Message> {
    let action = Message::ToggleBranchFolder(path.clone());
    let content = focus::tree_row(
        format!("branch-group:{path}"),
        content.on_press(action.clone()),
        action,
        depth,
        Some(expanded),
        None,
    );
    let menu_target = target.clone();
    let selectable = app
        .repository
        .as_ref()
        .is_some_and(|repos| !target.keys(repos).is_empty());
    context_menu::trigger(
        crate::ui::branch_selection::target(
            content,
            app.state.branch_selection.command() && selectable,
            target,
            Message::BranchSelection,
        ),
        move |point| Message::BranchSelection(SelectionEvent::Menu(menu_target.clone(), point)),
    )
}

fn group_selected<'a>(app: View<'a>, target: &SelectionTarget) -> bool {
    !app.state.branch_selection.selected.is_empty()
        && app
            .repository
            .as_ref()
            .is_some_and(|repos| app.state.branch_selection.covers(&target.keys(repos)))
}

fn branches<'a>(app: View<'a>, width: f32) -> Element<'a, Message> {
    use crate::ui::icons::sized_icon;
    let pane = &app.state.pane;
    let query = pane.search.trim().to_lowercase();
    let searching = pane.filtering();
    let expanded_folder = |path: &str| {
        if searching {
            !pane.folded_results.contains(path)
        } else {
            app.state.expanded_branch_folders.contains(path)
        }
    };
    let mut found = false;
    let mut items = Column::new().width(Length::Fill);
    if let Some(repos) = &app.repository {
        let multiple = repos.repositories.len() > 1;
        if multiple {
            items = items.push(focus::tree_row(
                "all-repositories".into(),
                theme::compact_button(app.i18n.text(Key::AllRepositories))
                    .on_press(Message::AllRepositories)
                    .width(Length::Fill)
                    .style(theme::action(app.state.branch.is_none())),
                Message::AllRepositories,
                0,
                None,
                None,
            ));
        }
        for (index, repo) in repos.repositories.iter().enumerate() {
            let indent = if multiple { 10. } else { 0. };
            let matches = |branch: &Branch| {
                (!pane.hide_tags || branch.kind != ReferenceKind::Tag)
                    && (query.is_empty() || branch.name.to_lowercase().contains(&query))
                    && pane.mine.as_ref().is_none_or(|keys| {
                        keys.contains(&BranchKey {
                            root: repo.root.clone(),
                            reference: branch.reference.clone(),
                        })
                    })
            };
            if searching && !repo.branches.iter().any(matches) {
                continue;
            }
            found = true;
            if multiple {
                let group = format!("repo:{}", repo.root.display());
                let expanded = expanded_folder(&group);
                let target = SelectionTarget::Group {
                    root: repo.root.clone(),
                    kind: None,
                    prefix: None,
                };
                let selected = group_selected(app, &target);
                items = items.push(selectable_group(
                    app,
                    target,
                    group,
                    0,
                    expanded,
                    button(
                        row![
                            file_icons::chevron(expanded),
                            sized_icon(Icon::Branch, theme::repository_color(index), 14.),
                            ellipsis::text(
                                repo.root
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                                12.
                            )
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .height(22)
                    .padding([1, 4])
                    .width(Length::Fill)
                    .style(theme::action(selected)),
                ));
                if !expanded {
                    continue;
                }
            }
            for (kind, group, label) in [
                (ReferenceKind::Local, "false", Key::LocalBranches),
                (ReferenceKind::Remote, "true", Key::RemoteBranches),
                (ReferenceKind::Tag, "tags", Key::Tags),
            ] {
                if !repo
                    .branches
                    .iter()
                    .any(|branch| branch.kind == kind && matches(branch))
                {
                    continue;
                }
                let group = if multiple {
                    format!("{}:{group}", repo.root.display())
                } else {
                    group.to_owned()
                };
                let collapsed = !expanded_folder(&group);
                let target = SelectionTarget::Group {
                    root: repo.root.clone(),
                    kind: Some(kind),
                    prefix: None,
                };
                let selected = group_selected(app, &target);
                items = items.push(selectable_group(
                    app,
                    target,
                    group.clone(),
                    usize::from(multiple),
                    !collapsed,
                    button(
                        row![
                            space().width(indent),
                            file_icons::chevron(!collapsed),
                            container(ellipsis::text(app.i18n.text(label), 11.)).style(|theme| {
                                container::Style {
                                    text_color: Some(theme::FAINT.resolve(theme)),
                                    ..Default::default()
                                }
                            }),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(22)
                    .padding([1, 4])
                    .style(theme::action(selected)),
                ));
                if collapsed {
                    continue;
                }
                let mut branches: Vec<_> = repo
                    .branches
                    .iter()
                    .filter(|branch| branch.kind == kind && matches(branch))
                    .collect();
                branches.sort_by_cached_key(|branch| branch_order(branch));
                let mut previous: Vec<&str> = Vec::new();
                for branch in branches {
                    let components: Vec<_> = if pane.flat || branch.current {
                        vec![branch.name.as_str()]
                    } else {
                        branch.name.split('/').collect()
                    };
                    let folders = &components[..components.len().saturating_sub(1)];
                    let common = folders
                        .iter()
                        .zip(&previous)
                        .take_while(|(a, b)| a == b)
                        .count();
                    let mut hidden = false;
                    for (depth, folder) in folders.iter().enumerate() {
                        let visual_depth = depth.min(5);
                        let path = format!("{group}/{}", folders[..=depth].join("/"));
                        let collapsed = !expanded_folder(&path);
                        if depth >= common {
                            let target = SelectionTarget::Group {
                                root: repo.root.clone(),
                                kind: Some(kind),
                                prefix: Some(format!("{}/", folders[..=depth].join("/"))),
                            };
                            let selected = group_selected(app, &target);
                            items = items.push(selectable_group(
                                app,
                                target,
                                path,
                                usize::from(multiple) + depth + 1,
                                !collapsed,
                                button(
                                    row![
                                        space().width(indent + 12. + (visual_depth * 10) as f32),
                                        sized_icon(
                                            if collapsed { Icon::Right } else { Icon::Down },
                                            theme::FAINT,
                                            14.
                                        ),
                                        sized_icon(Icon::Folder, theme::MUTED, 14.),
                                        ellipsis::text(*folder, 12.)
                                    ]
                                    .spacing(3)
                                    .align_y(Alignment::Center),
                                )
                                .width(Length::Fill)
                                .height(22)
                                .padding([2, 0])
                                .style(theme::action(selected)),
                            ));
                        }
                        if collapsed {
                            hidden = true;
                            break;
                        }
                    }
                    previous = folders.to_vec();
                    if hidden {
                        continue;
                    }
                    let key = BranchKey {
                        root: repo.root.clone(),
                        reference: branch.reference.clone(),
                    };
                    let active = if app.state.branch_selection.selected.is_empty() {
                        pane.focused.as_ref().or(app.state.branch.as_ref()) == Some(&key)
                    } else {
                        app.state.branch_selection.selected.contains(&key)
                    };
                    let favorite = pane.favorites.contains(&key);
                    let line = row![
                        space().width(indent + 12. + (folders.len().min(5) * 10) as f32),
                        sized_icon(
                            if favorite {
                                Icon::Star
                            } else if branch.current || kind == ReferenceKind::Tag {
                                Icon::Tag
                            } else {
                                Icon::Branch
                            },
                            if favorite || branch.current {
                                theme::YELLOW
                            } else {
                                theme::MUTED
                            },
                            14.
                        ),
                        ellipsis::text(components.last().copied().unwrap_or(&branch.name), 12.)
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center);
                    let action = if pane.navigate {
                        Message::BranchSelection(SelectionEvent::Tip(key.clone()))
                    } else {
                        Message::SelectBranch(key.clone())
                    };
                    let id = if multiple {
                        format!("branch-{}-{}", repo.root.display(), branch.reference)
                    } else {
                        format!("branch-{}", branch.reference)
                    };
                    let branch_row = button(line)
                        .width(Length::Fill)
                        .height(22)
                        .padding([3, 6])
                        .style(theme::action(active))
                        .on_press(action.clone());
                    items = items.push(tooltip::view(
                        context_menu::trigger(
                            crate::ui::branch_selection::target(
                                container(focus::tree_row(
                                    id.clone(),
                                    branch_row,
                                    action,
                                    usize::from(multiple) + folders.len() + 1,
                                    None,
                                    None,
                                ))
                                .id(id)
                                .width(Length::Fill),
                                app.state.branch_selection.command() && kind != ReferenceKind::Tag,
                                SelectionTarget::Branch(key.clone()),
                                Message::BranchSelection,
                            ),
                            move |position| {
                                Message::Git(crate::modules::git::actions::Message::Menu(
                                    key.clone(),
                                    position,
                                ))
                            },
                        ),
                        text(&branch.name).size(12),
                        tooltip::Position::Right,
                    ));
                }
            }
        }
        for (root, error) in &repos.failures {
            items = items.push(
                text(format!(
                    "{} · {}",
                    root.file_name().unwrap_or_default().to_string_lossy(),
                    app.i18n.text(error_key(*error))
                ))
                .size(11)
                .style(theme::YELLOW.text()),
            );
        }
    }
    if searching && !found {
        items = items.push(text(app.i18n.text(Key::BranchNoMatches)).size(12));
    }
    let header = container(
        row![
            sized_icon(Icon::Search, theme::MUTED, 13.),
            theme::compact_field(&app.i18n.text(Key::GitSearchBranch), &pane.search)
                .id(app.state.widget_id("git-branch-search"))
                .on_input(|v| Message::BranchSelection(SelectionEvent::Search(v)))
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .padding([3, 6])
    .width(Length::Fill)
    .id("git-branches-heading");
    let list = scrollable(container(items).padding(iced::Padding {
        left: theme::BRANCH_HEADER_INSET,
        ..iced::Padding::ZERO
    }))
    .id("git-branch-scroll")
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::default().spacing(0),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::scroll);
    let mut contents = column![focus::panel(header), focus::file_list(list.into(), false)];
    if !app.state.branch_selection.selected.is_empty() {
        contents = contents.push(column![
            divider(),
            container(
                text(bulk::count(app, app.state.branch_selection.selected.len()))
                    .size(12)
                    .style(theme::MUTED.text())
            )
            .id("branch-selection-count")
            .padding([8, 12])
            .width(Length::Fill),
        ]);
    }
    let content = container(contents)
        .width(width)
        .height(Length::Fill)
        .style(theme::surface);
    iced::widget::stack![
        content,
        container(space())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::branch_attention(
                app.state.branch_attention.is_some()
            )),
    ]
    .into()
}

fn branch_order(branch: &Branch) -> (bool, Vec<(bool, u8, &str)>) {
    let name = match branch.kind {
        ReferenceKind::Local => Some(branch.name.as_str()),
        ReferenceKind::Remote => branch.name.split_once('/').map(|(_, name)| name),
        ReferenceKind::Tag => None,
    };
    let priority = match name {
        Some("main") => 0,
        Some("master") => 1,
        _ => 2,
    };
    let parts: Vec<_> = branch.name.split('/').collect();
    let components = parts
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let folder = index + 1 < parts.len();
            (folder, if folder { 2 } else { priority }, *name)
        })
        .collect();
    (!branch.current, components)
}

fn commits<'a>(app: View<'a>) -> Element<'a, Message> {
    responsive(move |size| commit_table(app, size.width, size.height)).into()
}

fn history_date(value: &str) -> std::borrow::Cow<'_, str> {
    let Some((date, time)) = value.split_once(' ') else {
        return value.into();
    };
    let mut parts = date.split('-');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(year), Some(month), Some(day), None) => {
            format!("{day}.{month}.{year}, {time}").into()
        }
        _ => value.into(),
    }
}

fn commit_table<'a>(
    app: View<'a>,
    available_width: f32,
    available_height: f32,
) -> Element<'a, Message> {
    let Some(repo) = &app.repository else {
        return space().into();
    };
    use super::filter::Flag;
    let f = &app.state.filter;
    let case = f.has(Flag::Case);
    let query = if case {
        app.state.query.clone()
    } else {
        app.state.query.to_lowercase()
    };
    if f.has(Flag::Regex) && !query.is_empty() && f.regex.is_none() {
        return center_message(app.i18n, Key::LogInvalid);
    }
    let matches = |s: &str| {
        if f.has(Flag::Regex) {
            f.regex.as_ref().is_some_and(|r| r.is_match(s))
        } else if case {
            s.contains(&query)
        } else {
            s.to_lowercase().contains(&query)
        }
    };
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let graph_visible = !app.state.filtering() && !f.options.no_merges && !f.has(Flag::Collapse);
    let hash_width = if f.has(Flag::Hash) {
        theme::COMMIT_HASH_WIDTH + 8.
    } else {
        0.
    };
    let author_width = if f.has(Flag::HideAuthor) {
        0.
    } else {
        theme::COMMIT_AUTHOR_WIDTH + 8.
    };
    let date_width = if f.has(Flag::HideDate) {
        0.
    } else {
        theme::COMMIT_DATE_WIDTH + 8.
    };
    let metadata = author_width + date_width + if f.options.signature { 50. } else { 0. };
    let mut matching = app
        .state
        .git_actions
        .history
        .revealed
        .iter()
        .filter(|entry| repo.commit(&entry.key()).is_none())
        .chain(repo.commits.iter())
        .filter(|entry| {
            let c = &entry.commit;
            f.accepts(c, now)
                && (query.is_empty()
                    || [&c.id, &c.subject, &c.author, &c.refs, &c.date]
                        .iter()
                        .any(|s| matches(s))
                    || matches(&history_date(&c.date))
                    || matches(&entry.root.file_name().unwrap_or_default().to_string_lossy()))
        })
        .collect::<Vec<_>>();

    if f.has(Flag::Collapse) && !app.state.filtering() {
        let mut previous = None;
        matching.retain(|entry| {
            let c = &entry.commit;
            let keep = c.parents.len() != 1
                || !c.refs.is_empty()
                || previous != Some((&entry.root, &c.id))
                || app
                    .state
                    .selected_commit
                    .as_ref()
                    .is_some_and(|k| k.root == entry.root && k.id == c.id);
            previous = if c.parents.len() == 1 {
                Some((&entry.root, &c.parents[0]))
            } else {
                None
            };
            keep
        });
    }
    if matching.is_empty() {
        if app.state.history_loading {
            return space().width(Length::Fill).height(Length::Fill).into();
        }
        return column![
            center_message(
                app.i18n,
                if repo.commits.is_empty() {
                    Key::NoCommits
                } else {
                    Key::NoResults
                }
            ),
            focus::panel(history_footer(app)),
        ]
        .height(Length::Fill)
        .into();
    }
    let graph_padding = if repo.repositories.len() > 1 {
        theme::COMMIT_REPOSITORY_GRAPH_PADDING
    } else {
        theme::COMMIT_GRAPH_PADDING
    };
    let widest_graph = if graph_visible {
        matching
            .iter()
            .map(|entry| graph::width(&entry.commit.graph, graph_padding))
            .fold(0., f32::max)
    } else {
        8.
    };
    let table_width = available_width.max(widest_graph + 172. + metadata + hash_width);
    let start = ((app.state.history_scroll_y / theme::COMMIT_ROW_HEIGHT) as usize)
        .saturating_sub(8)
        .min(matching.len());
    let end = (start + (available_height / theme::COMMIT_ROW_HEIGHT).ceil() as usize + 16)
        .min(matching.len());
    let mut rows = Vec::with_capacity(end - start);
    for (index, entry) in matching[start..end].iter().enumerate() {
        let commit = &entry.commit;
        let key = entry.key();
        let selected = app.state.selected_commit.as_ref() == Some(&key);
        let graph_width = if graph_visible {
            graph::width(&commit.graph, graph_padding)
        } else {
            8.
        };
        let subject_width = table_width - graph_width - metadata - 20.;
        let graph: Element<'_, Message> = if graph_visible {
            container(graph::view(
                &commit.graph,
                graph_width,
                f.has(Flag::ShortEdges),
            ))
            .id(format!(
                "commit-graph-{}-{}",
                entry.root.display(),
                commit.id
            ))
            .into()
        } else {
            space().width(8).into()
        };
        let refs = commit
            .refs
            .split(", ")
            .filter(|name| !f.has(Flag::HideTags) || !name.starts_with("tag: "))
            .collect::<Vec<_>>()
            .join(", ");
        let has_refs = !refs.is_empty()
            && subject_width
                > 270.
                    + hash_width
                    + if repo.repositories.len() > 1 {
                        theme::COMMIT_REPOSITORY_MAX_WIDTH + 8.
                    } else {
                        0.
                    };
        let bold = (f.has(Flag::Merges) && commit.parents.len() > 1)
            || (f.has(Flag::Current)
                && f.current
                    .get(&entry.root)
                    .is_some_and(|ids| ids.contains(&commit.id)))
            || (f.has(Flag::Unpicked)
                && f.unpicked
                    .get(&entry.root)
                    .is_some_and(|ids| ids.contains(&commit.id)));
        let active = if entry.root == repo.active_root {
            app.active_pipelines(&commit.id)
        } else {
            Vec::new()
        };
        let mut subject = Row::new();
        if repo.repositories.len() > 1 {
            let index = repo
                .repositories
                .iter()
                .position(|member| member.root == entry.root)
                .unwrap_or_default();
            subject = subject.push(tooltip::view(
                container(ellipsis::compact_text(
                    entry
                        .root
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    10.,
                ))
                .id(format!(
                    "commit-repository-{}-{}",
                    entry.root.display(),
                    commit.id
                ))
                .max_width(theme::COMMIT_REPOSITORY_MAX_WIDTH)
                .padding([2, 5])
                .style(move |theme| iced::widget::container::Style {
                    text_color: Some(theme::repository_color(index).resolve(theme)),
                    ..theme::badge(theme)
                }),
                text(entry.root.display().to_string()).size(12),
                tooltip::Position::Top,
            ));
        }
        if !active.is_empty() {
            let running = active
                .iter()
                .any(|run| matches!(run.status.as_str(), "running" | "in_progress"));
            let description = format!(
                "{}: {} ({})",
                app.i18n.text(Key::Pipelines),
                app.i18n
                    .text(if running { Key::Running } else { Key::Pending }),
                active.len()
            );
            subject = subject.push(tooltip::view(
                container(icon(
                    Icon::Play,
                    if running { theme::GREEN } else { theme::YELLOW },
                ))
                .id(format!("commit-pipeline-{}", commit.id)),
                text(description).size(12),
                tooltip::Position::Top,
            ));
        }
        let hash = tooltip::copy(
            container(
                button(
                    text(commit.id.chars().take(7).collect::<String>())
                        .font(Font::MONOSPACE)
                        .size(11)
                        .style(theme::FAINT.text())
                        .wrapping(text::Wrapping::None),
                )
                .on_press(Message::CopyCommitId(commit.id.clone()))
                .padding([3, 4])
                .width(theme::COMMIT_HASH_WIDTH)
                .style(theme::action(false)),
            )
            .id(format!(
                "copy-commit-id-{}-{}",
                entry.root.display(),
                commit.id
            )),
            app.i18n,
            Key::CopyCommitId,
            &commit.id,
            app.state.copied_commit.as_ref() == Some(&commit.id),
            tooltip::Position::Bottom,
        );
        let natural_width = ellipsis::measured_width(&commit.subject, 13.).ceil()
            + hash_width
            + if bold { 36. } else { 0. };
        let mut line = row![tooltip::view(
            ellipsis::text_with_font(
                &commit.subject,
                13.,
                if bold {
                    theme::semibold()
                } else {
                    theme::font()
                }
            ),
            text(format!(
                "{}\n{} · {}",
                commit.subject, commit.author, commit.id
            ))
            .size(12),
            tooltip::Position::Bottom
        )];
        if f.has(Flag::Hash) {
            line = line.push(hash);
        }
        let title = container(
            container(
                line.spacing(8)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .max_width(natural_width),
        )
        .width(Length::Fill);
        let badge = || {
            tooltip::view(
                container(
                    text(short(
                        &refs,
                        if f.has(Flag::FullRefs) {
                            (subject_width / 14.) as usize
                        } else {
                            15
                        },
                    ))
                    .size(10)
                    .style(theme::BLUE.text())
                    .wrapping(text::Wrapping::None),
                )
                .padding([2, 5])
                .style(theme::badge),
                text(refs.clone()).size(12),
                tooltip::Position::Bottom,
            )
        };
        if has_refs && f.has(Flag::Left) {
            subject = subject.push(badge());
        }
        subject = subject
            .push(title)
            .spacing(8)
            .align_y(Alignment::Center)
            .width(subject_width);
        if has_refs && !f.has(Flag::Left) {
            subject = subject.push(badge());
        }
        let mut item = row![graph, subject];
        if author_width > 0. {
            item = item.push(tooltip::view(
                container(ellipsis::text_with_font(
                    commit.author.as_str(),
                    theme::COMMIT_METADATA_SIZE,
                    if commit.is_current_author && !f.has(Flag::NoMine) {
                        theme::semibold()
                    } else {
                        theme::font()
                    },
                ))
                .width(theme::COMMIT_AUTHOR_WIDTH),
                text(&commit.author).size(12),
                tooltip::Position::Bottom,
            ));
        }
        if date_width > 0. {
            item = item.push(
                text(history_date(
                    if f.has(Flag::Timestamp) && !commit.committed.is_empty() {
                        &commit.committed
                    } else {
                        &commit.date
                    },
                ))
                .size(theme::COMMIT_METADATA_SIZE)
                .style(theme::MUTED.text())
                .wrapping(text::Wrapping::None)
                .width(theme::COMMIT_DATE_WIDTH),
            );
        }
        if f.options.signature {
            item = item.push(
                text(&commit.signature)
                    .size(12)
                    .width(42)
                    .font(Font::MONOSPACE),
            );
        }
        let item = item
            .spacing(8)
            .align_y(Alignment::Center)
            .height(theme::COMMIT_ROW_HEIGHT);
        let target = key.clone();
        let action = Message::SelectCommit(key);
        rows.push(context_menu::trigger(
            container(focus::tree_row(
                app.state.history_row_id(start + index),
                button(item)
                    .on_press(action.clone())
                    .width(Length::Fill)
                    .padding([0, 6])
                    .style(theme::action(selected)),
                action,
                0,
                None,
                None,
            ))
            .id(format!("git-commit-{}", target.id)),
            move |point| {
                history::event(crate::modules::git::actions::history::Event::Menu(
                    target.clone(),
                    point,
                ))
            },
        ));
    }
    let total = matching.len();
    let height = theme::COMMIT_ROW_HEIGHT;
    let visible = (available_height - 16.).max(height);
    let maximum = (total as f32 * height - visible).max(0.);
    let offset = app.state.history_scroll_y.min(maximum);
    let first = (offset / height).ceil() as usize;
    let can_load = repo.next_history.is_some() && !app.loading && !app.state.history_loading;
    container(focus::virtual_list(
        scrollable(
            column![
                space().height(start as f32 * theme::COMMIT_ROW_HEIGHT),
                // Appending a page keeps the existing row states in place.
                // Each control resets its own state when its row ID changes.
                Column::with_children(rows),
                space().height((matching.len() - end) as f32 * theme::COMMIT_ROW_HEIGHT),
                container(history_footer(app)).width(available_width),
                space().height(16),
            ]
            .width(table_width),
        )
        .id(app.state.widget_id("commit-history"))
        .on_scroll(|viewport| Message::HistoryScrolled {
            offset: viewport.absolute_offset().y,
            remaining: viewport.absolute_offset_reversed().y,
        })
        .style(theme::scroll)
        .direction(scrollable::Direction::Both {
            vertical: scrollable::Scrollbar::default(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .height(Length::Fill)
        .width(Length::Fill),
        app.state.history_row_id(first.min(total - 1)).into(),
        move |row, key| {
            use iced::keyboard::key::Named;
            let current = start + row;
            let page = (visible / height).floor() as usize;
            if current == total - 1
                && matches!(key, Named::ArrowDown | Named::PageDown | Named::End)
                && can_load
            {
                return Some(Message::LoadMoreHistory);
            }
            let target = match key {
                Named::ArrowUp => current.saturating_sub(1),
                Named::ArrowDown => current + 1,
                Named::PageUp => current.saturating_sub(page),
                Named::PageDown => current + page,
                Named::Home => 0,
                Named::End => total - 1,
                _ => return None,
            }
            .min(total - 1);
            let top = target as f32 * height;
            let desired = match key {
                Named::PageUp => offset - page as f32 * height,
                Named::PageDown => offset + page as f32 * height,
                _ => offset,
            };
            let y = desired
                .clamp(top - (visible - height), top)
                .clamp(0., maximum);
            if y == offset
                && !matches!(key, Named::PageUp | Named::PageDown)
                && (start..end).contains(&target)
            {
                return None;
            }
            Some(Message::FocusHistory {
                index: target,
                offset: y,
                remaining: maximum - y,
            })
        },
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .style(theme::surface)
    .into()
}

fn history_footer<'a>(app: View<'a>) -> Element<'a, Message> {
    if app.state.history_loading {
        return space().height(0).into();
    }
    if app
        .repository
        .as_ref()
        .is_none_or(|repo| repo.next_history.is_none())
    {
        return space().height(0).into();
    }
    let mut content = Column::new().spacing(8).align_x(Alignment::Center);
    if app.state.history_error.is_some() {
        content = content.push(
            text(app.i18n.text(Key::HistoryLoadFailed))
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    content = content.push(
        theme::compact_button(app.i18n.text(if app.state.history_error.is_some() {
            Key::Retry
        } else {
            Key::LoadOlderCommits
        }))
        .keyboard_action(
            app.state.widget_id("load-older"),
            (!app.loading).then_some(Message::LoadMoreHistory),
        ),
    );
    container(content).padding(12).center_x(Length::Fill).into()
}

fn changed_files<'a>(app: View<'a>, width: f32) -> Element<'a, Message> {
    container(responsive(move |size| {
        changed_files_content(app, size.width, size.height)
    }))
    .width(width)
    .height(Length::Fill)
    .padding(5)
    .style(theme::surface)
    .into()
}

fn changed_files_content<'a>(app: View<'a>, width: f32, height: f32) -> Element<'a, Message> {
    use super::log::{Action, Panel};
    let state = &app.state.files;
    let id = app.state.log_id;
    let panel = move |event| Message::Log(Action::Panel(id, event));
    let tool = |name, symbol, key, msg| {
        IconButton::Small.keyboard_view(app.state.widget_id(name), app.i18n, symbol, key, msg)
    };
    let selected = state
        .selected
        .filter(|&i| i < app.state.changed_files.len());
    let heading = row![
        tool(
            "commit-file-diff",
            Icon::SplitDiff,
            Key::GitLogDiff,
            selected.map(Message::OpenCommitFile)
        ),
        tool(
            "commit-file-revert",
            Icon::Rollback,
            Key::GitFileRevert,
            selected
                .filter(|_| !app.state.git_actions.pending)
                .map(|_| panel(Panel::Revert))
        ),
        tool(
            "commit-file-history",
            Icon::Clock,
            Key::GitHistoryUntil,
            selected.map(|_| panel(Panel::History))
        ),
        focus::menu_trigger(
            app.state.widget_id("commit-view-action"),
            container(tool("commit-view", Icon::Eye, Key::GitLogView, None))
                .id("commit-view-options"),
            move |p| panel(Panel::Menu(p))
        ),
        container(tooltip::view(
            text(app.state.changed_files.len())
                .size(11)
                .style(theme::FAINT.text()),
            text(app.i18n.text(Key::ChangedFiles)).size(12),
            tooltip::Position::Top
        ))
        .center_x(Length::Fill),
        tool(
            "commit-file-expand",
            Icon::ExpandLines,
            Key::CommitExpand,
            (!state.flat).then(|| panel(Panel::Expand(true)))
        ),
        tool(
            "commit-file-collapse",
            Icon::CollapseLines,
            Key::CommitCollapse,
            (!state.flat).then(|| panel(Panel::Expand(false)))
        )
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    let heading: Element<'a, Message> = if width < 190. {
        scrollable(heading.width(190.))
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            ))
            .into()
    } else {
        heading.into()
    };
    let entries = app
        .state
        .changed_files
        .iter()
        .enumerate()
        .map(|(index, file)| changed_tree::Entry {
            original: file.original.clone(),
            inclusion: None,
            flat: state.flat,
            path: file.path.clone(),
            status: crate::domain::changes::FileStatus::from_git(file.status),
            selected: selected == Some(index),
            open: if state.preview {
                panel(Panel::Select(index))
            } else {
                Message::OpenCommitFile(index)
            },
        })
        .collect();
    let mut files = Column::new().push(changed_tree::view(
        entries,
        &app.state.collapsed_commit_folders,
        app.i18n,
        Message::ToggleCommitFolder,
        width,
        0,
        None,
    ));
    if let Some(error) = app.state.changes_error {
        files = files.push(
            text(app.i18n.text(error_key(error)))
                .size(12)
                .style(theme::YELLOW.text()),
        );
    }
    let mut content = column![
        focus::strip(heading, true),
        divider(),
        crate::ui::focus::file_list(
            scrollable(files)
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default()
                })
                .style(theme::scroll)
                .height(Length::Fill)
                .width(Length::Fill)
                .into(),
            false
        )
    ]
    .spacing(6);
    if state.preview && selected.is_some() {
        content = content.push(divider()).push(focus::panel(focus::reading(
            app.state.widget_id("commit-preview"),
            patch_view(&state.patch),
        )));
    }
    if !state.hide_details
        && let Some(commit) = &state.commit
    {
        let author = text(&commit.author).size(12);
        let name: Element<'a, Message> = if state.email.is_empty() {
            author.into()
        } else {
            tooltip::view(author, text(&state.email).size(12), tooltip::Position::Top).into()
        };
        let mut details = column![
            text(&commit.subject).font(theme::semibold()).size(13),
            iced::widget::Row::new()
                .push(
                    text(format!(
                        "{} · {}",
                        commit.id.get(..8).unwrap_or(&commit.id),
                        history_date(&commit.date)
                    ))
                    .size(12)
                )
                .push(name)
                .spacing(6)
                .wrap()
        ]
        .spacing(6)
        .padding(iced::Padding::new(5.).bottom(6));
        if !state.branches.is_empty() {
            details = details.push(
                text(format!(
                    "{} · {}",
                    app.i18n.text(Key::Branches),
                    state.branches
                ))
                .size(12)
                .style(theme::MUTED.text()),
            );
        }
        content = content.push(divider()).push(focus::panel(focus::reading(
            app.state.widget_id("commit-details"),
            container(scrollable(details).style(theme::scroll))
                .max_height((height * 0.31).min(112.)),
        )));
    }
    content.height(Length::Fill).into()
}

use crate::{
    domain::{
        Failure,
        repository::{Pipeline, project::RepositorySet},
    },
    i18n::I18n,
};

#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub state: &'a super::State,
    pub tabs: &'a [(u64, String)],
    pub editor_log: bool,
    pub i18n: &'a I18n,
    pub repository: &'a Option<RepositorySet>,
    pub repository_error: Option<Failure>,
    pub loading: bool,
    pub active_runs: &'a [Pipeline],
    pub bulk_allowed: [bool; 3],
    pub confirmations: &'a std::collections::BTreeSet<crate::domain::confirmation::Kind>,
    pub skipped_confirmations: &'a std::collections::BTreeSet<crate::domain::confirmation::Kind>,
}
impl<'a> View<'a> {
    fn hide_pending_confirmation(self, kind: Option<crate::domain::confirmation::Kind>) -> bool {
        self.state.git_actions.pending
            && kind.is_some_and(|kind| self.skipped_confirmations.contains(&kind))
    }

    fn confirmation(
        self,
        kind: crate::domain::confirmation::Kind,
    ) -> crate::ui::modal::Confirmation<Event> {
        crate::ui::modal::Confirmation {
            kind,
            checked: self.confirmations.contains(&kind),
            dispatch: Event::Confirmation,
        }
    }
    fn active_pipelines(self, commit: &str) -> Vec<&'a Pipeline> {
        self.active_runs
            .iter()
            .filter(|run| run.commit.as_deref() == Some(commit) && run.is_active())
            .collect()
    }
    fn bulk_allowed(self, action: super::actions::bulk::Action) -> bool {
        use super::actions::bulk::Action;
        self.bulk_allowed[match action {
            Action::Push => 0,
            Action::Delete => 1,
            Action::Pull => 2,
        }]
    }
}
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Log(super::log::Action),
    Confirmation(crate::domain::confirmation::Choice<Event>),
    Git(super::actions::Message),
    BranchSelection(super::selection::Event),
    Refresh,
    Hide,
    ResizeGit(iced::widget::pane_grid::ResizeEvent),
    Filter(super::filter::Event),
    Search(String),
    AllRepositories,
    ToggleBranchFolder(String),
    SelectBranch(crate::domain::repository::project::BranchKey),
    SelectCommit(crate::domain::repository::project::CommitKey),
    Explain(
        crate::domain::explain::Target,
        crate::domain::explain::Agent,
    ),
    CopyCommitId(String),
    FocusHistory {
        index: usize,
        offset: f32,
        remaining: f32,
    },
    HistoryScrolled {
        offset: f32,
        remaining: f32,
    },
    LoadMoreHistory,
    OpenCommitFile(usize),
    ToggleCommitFolder(String),
}

mod actions;
mod bulk;
mod filters;
mod history;
mod rail;
pub(crate) use actions::overlay;
pub(crate) use rail::tools;

pub(crate) fn log_tabs<'a>(app: View<'a>) -> Element<'a, Message> {
    responsive(move |size| tab_strip(app, size.width))
        .width(Length::Fill)
        .height(theme::PANEL_HEADER_HEIGHT)
        .into()
}

fn tab_strip<'a>(app: View<'a>, width: f32) -> Element<'a, Message> {
    use super::log::Action;
    if app.editor_log {
        return space().width(Length::Fill).into();
    }
    let mut tabs = Row::new().align_y(Alignment::Center);
    let mut total = 0.;
    for (id, label) in std::iter::once((0, app.i18n.text(Key::Log))).chain(app.tabs.iter().cloned())
    {
        let active = id == app.state.log_id;
        let tab_width =
            ellipsis::measured_width(&label, 12.).ceil() + if id == 0 { 16. } else { 34. };
        total += tab_width;
        let mut tab = row![
            button(text(label).size(12).wrapping(text::Wrapping::None))
                .padding([5, 7])
                .style(theme::action(false))
                .keyboard_action(format!("git-select-{id}"), Message::Log(Action::Select(id)))
        ]
        .align_y(Alignment::Center);
        if id != 0 {
            tab = tab.push(
                button(crate::ui::icons::sized_icon(Icon::Close, theme::MUTED, 12.))
                    .padding(3)
                    .style(theme::action(false))
                    .keyboard_action(format!("git-close-{id}"), Message::Log(Action::Close(id))),
            );
        }
        tabs = tabs.push(
            container(
                column![
                    tab,
                    container(space())
                        .height(2)
                        .width(Length::Fill)
                        .style(theme::tab_indicator(active))
                ]
                .width(tab_width),
            )
            .id(format!("git-log-{id}")),
        );
    }
    let title_width = if width >= 175. { 38. } else { 0. };
    let title: Element<'_, Message> = if title_width > 0. {
        container(
            text(app.i18n.text(Key::Git))
                .font(theme::semibold())
                .size(12),
        )
        .center_x(title_width)
        .into()
    } else {
        space().into()
    };
    focus::strip(
        container(
            row![
                title,
                scrollable(tabs)
                    .id("git-log-tabs")
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden()
                    ))
                    .width(total.min((width - title_width - 48.).max(0.)))
                    .style(theme::scroll),
                container(IconButton::Compact.keyboard_view(
                    "git-add-log",
                    app.i18n,
                    Icon::Plus,
                    Key::GitNewLog,
                    Some(Message::Log(Action::New))
                ))
                .id("git-new-log"),
                focus::menu_trigger(
                    "git-log-menu-action",
                    container(IconButton::Compact.view(
                        app.i18n,
                        Icon::Down,
                        Key::GitLogMenu,
                        None
                    ))
                    .id("git-log-menu"),
                    |p| Message::Log(Action::Menu(Some(p)))
                )
            ]
            .align_y(Alignment::Center),
        )
        .center_y(theme::PANEL_HEADER_HEIGHT),
        true,
    )
}

pub(crate) fn patch_view<M: 'static>(patch: &str) -> Element<'_, M> {
    let lines = Column::with_children(patch.lines().map(|line| {
        let color = if line.starts_with('+') {
            theme::GREEN
        } else if line.starts_with('-') {
            theme::RED
        } else if line.starts_with("@@") {
            theme::BLUE
        } else {
            theme::MUTED
        };
        text(line)
            .font(iced::Font::MONOSPACE)
            .size(12)
            .style(color.text())
            .wrapping(text::Wrapping::None)
            .into()
    }));

    container(
        scrollable(lines)
            .direction(scrollable::Direction::Both {
                horizontal: Default::default(),
                vertical: Default::default(),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::scroll),
    )
    .height(Length::Fill)
    .padding(6)
    .style(theme::code_surface)
    .into()
}
