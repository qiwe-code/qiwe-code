//! Search the loaded references without changing the history selection.
use super::{column, iced, *};
use crate::{
    app::branch_popup::{INPUT, LIST},
    domain::{
        repository::{Branch, ReferenceKind, project::BranchKey},
        workspace::BranchOptions,
    },
    modules::git::actions::{Action, Message as Git},
    ui::file_icons,
};
use iced::widget::space;
use std::collections::BTreeMap;

fn event(value: Event) -> Message {
    Message::BranchPopup(value)
}

pub(super) fn settings(app: &App) -> Element<'_, Message> {
    let p = app.workspace.preferences.branch_popup;
    let option = |key, checked: bool, next| {
        context_menu::row(
            row![ellipsis::text(app.i18n.text(key), 13.)]
                .extend(checked.then(|| sized_icon(Icon::Check, theme::BLUE, 14.)))
                .align_y(Alignment::Center),
        )
        .on_press(event(Event::Options(next)))
    };
    column![
        option(
            Key::BranchActionsSearch,
            !p.hide_actions,
            BranchOptions {
                hide_actions: !p.hide_actions,
                ..p
            }
        ),
        context_menu::separator(),
        option(
            Key::BranchGroupPrefix,
            p.group_prefix,
            BranchOptions {
                group_prefix: !p.group_prefix,
                ..p
            }
        ),
        option(
            Key::BranchShowRecent,
            !p.hide_recent,
            BranchOptions {
                hide_recent: !p.hide_recent,
                ..p
            }
        ),
        option(
            Key::BranchShowTags,
            p.show_tags,
            BranchOptions {
                show_tags: !p.show_tags,
                ..p
            }
        )
    ]
    .into()
}

fn key(repo: &Repository, branch: &Branch) -> BranchKey {
    BranchKey {
        root: repo.root.clone(),
        reference: branch.reference.clone(),
    }
}

fn group(label: String, id: String, expanded: bool, indent: f32) -> Element<'static, Message> {
    context_menu::row(
        row![
            space().width(indent),
            file_icons::chevron(expanded),
            ellipsis::text(label, 13.)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .on_press(event(Event::Toggle(id)))
    .into()
}

fn branch_row<'a>(
    app: &App,
    repo: &Repository,
    branch: &'a Branch,
    section: &str,
    indent: f32,
) -> Element<'a, Message> {
    let id = format!("header-{section}-{}", branch.reference);
    let label = if indent > 20. {
        branch.name.rsplit('/').next().unwrap_or(&branch.name)
    } else {
        &branch.name
    };
    let symbol = if branch.current {
        Icon::Check
    } else {
        Icon::Branch
    };
    let line = row![
        space().width(indent),
        sized_icon(
            symbol,
            if branch.current {
                theme::BLUE
            } else {
                theme::MUTED
            },
            14.
        ),
        ellipsis::text(label, 13.),
        sized_icon(Icon::Right, theme::MUTED, 12.)
    ]
    .align_y(Alignment::Center)
    .spacing(6);
    let command = event(Event::Actions(key(repo, branch), id.clone()));
    iced::widget::mouse_area(
        container(
            context_menu::row(line)
                .on_press_maybe((!app.modules.git.git_actions.pending).then_some(command.clone())),
        )
        .id(id),
    )
    .on_right_press(command)
    .into()
}

pub(super) fn view<'a>(app: &'a App, repo: &'a Repository) -> Element<'a, Message> {
    let popup = &app.branch_popup;
    let options = app.workspace.preferences.branch_popup;
    let mut field = theme::compact_field(&app.i18n.text(Key::BranchSearch), &popup.query)
        .id(INPUT)
        .on_input(|value| event(Event::Query(value)));
    let query = popup.query.trim().to_lowercase();
    let matches = |name: &str| query.is_empty() || name.to_lowercase().contains(&query);
    if !query.is_empty() && popup.settings.is_none() && !app.modules.git.git_actions.pending {
        for (kind, section) in [
            (ReferenceKind::Local, "local"),
            (ReferenceKind::Remote, "remote"),
            (ReferenceKind::Tag, "tags"),
        ] {
            if kind == ReferenceKind::Tag && !options.show_tags {
                continue;
            }
            if let Some(branch) = repo
                .branches
                .iter()
                .find(|b| b.kind == kind && matches(&b.name))
            {
                field = field.on_submit(event(Event::Actions(
                    key(repo, branch),
                    format!("header-{section}-{}", branch.reference),
                )));
                break;
            }
        }
    }
    let gear = button(sized_icon(Icon::Settings, theme::MUTED, 16.))
        .padding(5)
        .style(theme::action(popup.settings.is_some()))
        .on_press(event(Event::Settings(None)));
    let top = row![
        sized_icon(Icon::Search, theme::MUTED, 16.),
        field,
        focus::menu_trigger(
            "header-branch-options",
            container(gear).id("branch-options"),
            |point| event(Event::Settings(Some(point)))
        )
    ]
    .align_y(Alignment::Center)
    .spacing(6);
    let body = column![top, context_menu::separator()].spacing(6);

    let mut rows = Column::new();
    let mut any = false;
    if query.is_empty() || !options.hide_actions {
        let mut commands = vec![
            (Key::GitFetchAll, Message::Git(Git::Fetch)),
            (Key::WorkingChanges, event(Event::Changes)),
        ];
        if let Some(current) = repo.branches.iter().find(|b| b.current) {
            for (label, action) in [
                (Key::GitUpdate, Action::Update),
                (Key::GitPush, Action::Push),
                (Key::GitNewBranch, Action::Create),
            ] {
                if crate::modules::git::actions::allowed(action, current) {
                    commands.push((label, Message::Git(Git::Choose(action, key(repo, current)))));
                }
            }
        }
        commands.push((
            Key::BranchHistory,
            Message::RevealRepositoryBranches(repo.root.clone()),
        ));
        for (label, message) in commands {
            let title = app.i18n.text(label);
            if matches(&title) {
                any = true;
                let enabled =
                    !app.modules.git.git_actions.pending || !matches!(message, Message::Git(_));
                rows = rows.push(
                    context_menu::action(label, title).on_press_maybe(enabled.then_some(message)),
                );
            }
        }
    }
    if any {
        rows = rows.push(context_menu::separator());
    }
    if query.is_empty() && !options.hide_recent {
        let recent = popup
            .recent
            .iter()
            .filter(|k| k.root == repo.root)
            .filter_map(|k| repo.branches.iter().find(|b| b.reference == k.reference))
            .take(5)
            .collect::<Vec<_>>();
        if !recent.is_empty() {
            any = true;
            let expanded = !popup.collapsed.contains("recent");
            rows = rows.push(group(
                app.i18n.text(Key::BranchRecent),
                "recent".into(),
                expanded,
                0.,
            ));
            if expanded {
                for branch in recent {
                    rows = rows.push(branch_row(app, repo, branch, "recent", 14.));
                }
            }
        }
    }
    let mut remaining = popup.limit;
    'groups: for (kind, section, title) in [
        (ReferenceKind::Local, "local", Key::LocalBranches),
        (ReferenceKind::Remote, "remote", Key::RemoteBranches),
        (ReferenceKind::Tag, "tags", Key::Tags),
    ] {
        if kind == ReferenceKind::Tag && !options.show_tags {
            continue;
        }
        let mut entries = repo
            .branches
            .iter()
            .filter(|b| b.kind == kind && matches(&b.name))
            .peekable();
        if entries.peek().is_none() {
            continue;
        }
        any = true;
        if query.is_empty() {
            let expanded = !popup.collapsed.contains(section);
            rows = rows.push(group(app.i18n.text(title), section.into(), expanded, 0.));
            if !expanded {
                continue;
            }
        } else {
            rows = rows.push(
                container(
                    text(app.i18n.text(title))
                        .size(12)
                        .style(theme::MUTED.text()),
                )
                .padding([4, 8]),
            );
        }
        let mut folders = BTreeMap::new();
        for branch in entries {
            if remaining == 0 {
                rows = rows.push(
                    context_menu::text_row(app.i18n.text(Key::BranchMore))
                        .on_press(event(Event::More)),
                );
                break 'groups;
            }
            if query.is_empty()
                && options.group_prefix
                && let Some((prefix, _)) = branch.name.rsplit_once('/')
            {
                folders.entry(prefix).or_insert_with(Vec::new).push(branch);
            } else {
                remaining -= 1;
                rows = rows.push(branch_row(app, repo, branch, section, 14.));
            }
        }
        for (folder, children) in folders {
            let id = format!("{section}/{folder}");
            let expanded = !popup.collapsed.contains(&id);
            rows = rows.push(group(folder.to_string(), id, expanded, 14.));
            if expanded {
                for branch in children {
                    if remaining == 0 {
                        rows = rows.push(
                            context_menu::text_row(app.i18n.text(Key::BranchMore))
                                .on_press(event(Event::More)),
                        );
                        break 'groups;
                    }
                    remaining -= 1;
                    rows = rows.push(branch_row(app, repo, branch, section, 30.));
                }
            }
        }
    }
    if !any {
        rows = rows.push(container(text(app.i18n.text(Key::BranchNoMatches)).size(13)).padding(8));
    }
    body.push(
        container(
            scrollable(rows)
                .id(LIST)
                .style(theme::scroll)
                .height(Length::Shrink),
        )
        .max_height(360),
    )
    .into()
}
