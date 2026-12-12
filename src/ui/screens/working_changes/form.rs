//! Compact controls above the tree and a fixed commit editor below it.
use super::{column, iced, *};
use crate::{
    app::{
        changes,
        commit::{Event, INPUT, Panel},
    },
    ui::{context_menu, icons::sized_icon, tooltip},
};
use iced::widget::{scrollable, space, text_editor};

fn event(value: Event) -> Message {
    Message::Commit(value)
}
fn tool(
    app: &App,
    symbol: Icon,
    key: Key,
    action: Option<Message>,
    active: bool,
) -> Element<'static, Message> {
    let color = if action.is_some() {
        theme::TEXT
    } else {
        theme::FAINT
    };
    let panel = match &action {
        Some(Message::Commit(Event::Panel(panel))) => Some(*panel),
        _ => None,
    };
    let control = button(sized_icon(symbol, color, 18.))
        .style(theme::action(active))
        .padding([4, 2])
        .on_press_maybe(action);
    let control: Element<'static, Message> = if let Some(panel) = panel {
        context_menu::anchored(container(control).id(panel.id()), move |point| {
            event(Event::Show(panel, point))
        })
    } else {
        control.into()
    };
    tooltip::view(
        control,
        text({
            let label = app.i18n.text(key);
            match key {
                Key::CommitHistory => format!("{label} · Ctrl+Alt+Y"),
                Key::CommitGroup => format!("{label} · Ctrl+Alt+G"),
                Key::CommitRollback => format!("{label} · Ctrl+Alt+Z"),
                _ => label,
            }
        })
        .size(12),
        tooltip::Position::Bottom,
    )
    .into()
}
fn option(app: &App, key: Key, checked: bool, toggle: Event) -> Element<'static, Message> {
    theme::checkbox(checked)
        .size(theme::COMMIT_CHECKBOX_SIZE)
        .text_size(12)
        .label(app.i18n.text(key))
        .on_toggle(move |_| event(toggle.clone()))
        .into()
}
pub(in crate::ui::screens) fn toolbar(app: &App, width: f32) -> Element<'_, Message> {
    let f = &app.changes.commit;
    let grouped = f.showing(Panel::Group);
    let empty = f.selected.is_empty();
    let tools = row![
        tool(
            app,
            Icon::Refresh,
            Key::RefreshWorkingChanges,
            Some(Message::Worktree(changes::Event::RefreshManually)),
            false
        ),
        tool(
            app,
            Icon::Rollback,
            Key::CommitRollback,
            (!empty && !f.pending).then(|| event(Event::Panel(Panel::Rollback))),
            f.showing(Panel::Rollback)
        ),
        tool(
            app,
            Icon::Eye,
            Key::CommitGroup,
            Some(event(Event::Panel(Panel::Group))),
            grouped
        ),
        tool(
            app,
            Icon::ExpandLines,
            Key::CommitExpand,
            Some(event(Event::Expand(true))),
            false
        ),
        tool(
            app,
            Icon::CollapseLines,
            Key::CommitCollapse,
            Some(event(Event::Expand(false))),
            false
        ),
        space().width(Length::Fill),
        tool(
            app,
            Icon::Check,
            if empty {
                Key::CommitSelectAll
            } else {
                Key::CommitClear
            },
            Some(event(Event::All)),
            !empty
        ),
        text(f.selected.len().to_string())
            .size(11)
            .style(theme::MUTED.text())
    ]
    .spacing(if width < 210. { 1 } else { 5 })
    .align_y(Alignment::Center);
    container(tools)
        .id("working-changes-toolbar")
        .padding([2, 6])
        .width(Length::Fill)
        .into()
}

pub(in crate::ui::screens) fn footer(app: &App, width: f32) -> Element<'_, Message> {
    let f = &app.changes.commit;
    let mut body = Column::new().padding(7).spacing(5).width(Length::Fill);
    let cmd = if cfg!(target_os = "macos") {
        "⌘"
    } else {
        "Ctrl+"
    };
    if let Some(key) = f.notice {
        body = body.push(
            text(app.i18n.text(key)).size(12).style(
                if matches!(key, Key::CommitSuccess | Key::CommitRestored) {
                    theme::GREEN
                } else {
                    theme::YELLOW
                }
                .text(),
            ),
        );
    }
    if f.pending && !f.showing(Panel::History) {
        body = body.push(text(app.i18n.text(Key::GitWorking)).size(12));
    }
    let amend = tooltip::view(
        option(app, Key::CommitAmend, f.amend.is_some(), Event::Amend),
        text(format!("{} · Ctrl+Alt+M", app.i18n.text(Key::CommitHint))).size(12),
        tooltip::Position::Top,
    );
    body = body.push(
        row![
            amend,
            tool(
                app,
                Icon::Clock,
                Key::CommitHistory,
                Some(event(Event::Panel(Panel::History))),
                f.showing(Panel::History)
            ),
            space().width(Length::Fill),
            tool(
                app,
                Icon::Settings,
                Key::CommitSettings,
                Some(event(Event::Panel(Panel::Settings))),
                f.showing(Panel::Settings)
            )
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    );
    let editor = theme::multiline_field(&f.content)
        .id(INPUT)
        .height(72)
        .size(13)
        .placeholder(app.i18n.text(Key::GitHistoryCommitMessage))
        .on_action(|a| event(Event::Edit(a)))
        .key_binding(|key| {
            if matches!(key.status, text_editor::Status::Focused { .. })
                && key.modifiers.command()
                && !key.modifiers.alt()
                && key.key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
            {
                return Some(text_editor::Binding::Custom(event(Event::Submit(
                    key.modifiers.shift(),
                ))));
            }
            text_editor::Binding::from_key_press(key)
        });
    let submit = |push: bool| {
        let label = app.i18n.text(if push {
            Key::CommitPush
        } else {
            Key::CommitSubmit
        });
        let shortcut = if push {
            format!("{cmd}Shift+Enter")
        } else {
            format!("{cmd}Enter")
        };
        tooltip::view(
            theme::compact_button(label.clone())
                .style(if push {
                    theme::secondary
                } else {
                    theme::primary
                })
                .on_press_maybe(
                    (!f.pending && !app.modules.git.git_actions.pending)
                        .then(|| event(Event::Submit(push))),
                ),
            text(format!("{label} · {shortcut}")).size(12),
            tooltip::Position::Top,
        )
    };
    body = body.push(editor);
    if width < 250. {
        body = body.push(submit(false)).push(submit(true));
    } else {
        body = body.push(row![submit(false), submit(true)].spacing(4));
    }
    crate::ui::focus::form(body.into())
}

pub(in crate::ui::screens) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some((panel, point)) = app.changes.commit.popup.filter(|_| {
        app.file_panel_visible && app.file_panel == crate::domain::workspace::FilePanel::Changes
    }) else {
        return context_menu::idle(base);
    };
    let width = match panel {
        Panel::Group => 268.,
        Panel::Settings => 294.,
        Panel::History | Panel::Rollback => 350.,
    };
    context_menu::overlay(
        base,
        point,
        iced::Size::new(width, 240.),
        move || popup(app, panel),
        event(Event::Close),
    )
}
fn popup(app: &App, panel: Panel) -> Element<'_, Message> {
    let f = &app.changes.commit;
    if panel == Panel::Group {
        return column![
            text(app.i18n.text(Key::CommitGroup))
                .size(12)
                .style(theme::MUTED.text()),
            option(app, Key::CommitDirectories, !f.flat, Event::Directories),
            option(
                app,
                Key::CommitRepositories,
                !f.combined,
                Event::Repositories
            ),
            option(app, Key::CommitIgnored, f.ignored, Event::Ignored)
        ]
        .spacing(8)
        .padding(5)
        .into();
    }
    let mut body = Column::new().width(Length::Fill).spacing(8).padding(5);
    if f.showing(Panel::Rollback) {
        let mut paths = Column::new();
        for path in &f.selected {
            paths = paths.push(text(path.to_string_lossy().into_owned()).size(12));
        }
        return body
            .push(text(app.i18n.text(Key::CommitConfirm)).size(13))
            .push(scrollable(paths).height(76).style(theme::scroll))
            .push(
                row![
                    theme::compact_button(app.i18n.text(Key::Cancel))
                        .style(theme::secondary)
                        .on_press(event(Event::Close)),
                    theme::compact_button(app.i18n.text(Key::CommitRollback))
                        .style(theme::danger)
                        .on_press_maybe((!f.selected.is_empty()).then(|| event(Event::Restore)))
                ]
                .spacing(4),
            )
            .into();
    }
    if f.showing(Panel::Settings) {
        body = body
            .push(
                theme::compact_field(&app.i18n.text(Key::CommitAuthor), &f.author)
                    .id("commit-author")
                    .on_input(|s| event(Event::Author(s))),
            )
            .push(option(app, Key::CommitSign, f.sign, Event::Sign))
            .push(option(app, Key::CommitCheck, f.check, Event::Check));
    }
    if f.showing(Panel::History) {
        if f.pending {
            return text(app.i18n.text(Key::GitWorking)).size(13).into();
        }
        let mut rows = Column::new().width(Length::Fill);
        for (i, (_, msg)) in f.history.iter().enumerate() {
            rows = rows.push(
                button(crate::ui::ellipsis::text(
                    msg.lines().next().unwrap_or_default().to_owned(),
                    12.,
                ))
                .padding(4)
                .width(Length::Fill)
                .style(theme::action(false))
                .on_press(event(Event::Use(i))),
            );
        }
        body = body.push(scrollable(rows).height(196).style(theme::scroll));
    }

    body.into()
}
