//! Controls shared by both comparison layouts.
use super::*;
use crate::ui::focus;
use crate::ui::theme::iced::widget::column;
use crate::ui::{icons::Icon, presentation::IconButton};
use crate::{
    app::tabs::comparison::Event,
    domain::{shortcuts::Command, workspace::DiffView},
    ui::{
        changed_tree,
        code::comparison::{Highlight, Options, SpacePolicy},
        context_menu, tooltip,
    },
};
use std::fmt;

#[derive(Clone, PartialEq)]
struct Choice<T>(T, String);
impl<T> fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.1)
    }
}

fn select<'a, T: Copy + PartialEq + 'a>(
    id: &'static str,
    app: &App,
    items: &[(T, Key)],
    active: T,
    on_pick: impl Fn(T) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let choices = items
        .iter()
        .map(|(value, key)| Choice(*value, app.i18n.text(*key)))
        .collect::<Vec<_>>();
    let current = choices.iter().find(|choice| choice.0 == active).cloned();
    let select =
        theme::Select::Compact.view(choices, current, move |choice: Choice<T>| on_pick(choice.0));
    let Some(index) = items.iter().position(|item| item.0 == active) else {
        return select.into();
    };
    let previous = items[index.saturating_sub(1)].0;
    let next = items[(index + 1).min(items.len() - 1)].0;
    focus::adjustable(id, select, move |forward| {
        on_pick(if forward { next } else { previous })
    })
}

fn tool<'a>(
    app: &App,
    symbol: Icon,
    label: Key,
    action: Option<Message>,
    active: bool,
    shortcut: Option<Command>,
) -> Element<'a, Message> {
    let mut hint = app.i18n.text(label);
    match label {
        Key::DiffPreviousFile => hint.push_str(if cfg!(target_os = "macos") {
            "  ⌥←"
        } else {
            "  Alt+←"
        }),
        Key::DiffNextFile => hint.push_str(if cfg!(target_os = "macos") {
            "  ⌥→"
        } else {
            "  Alt+→"
        }),
        _ => {}
    }
    if let Some(command) = shortcut
        && !app.workspace.preferences.shortcuts.conflict(command)
    {
        let keys = app.workspace.preferences.shortcuts.binding(command).label();
        hint.push_str(&format!("  {keys}"));
        if command == Command::OpenWorkingSource && cfg!(target_os = "macos") {
            hint.push_str("  ⌘↓");
        }
    }
    let button = IconButton::Compact.button(symbol, action.clone(), active);
    let id = match label {
        Key::ExpandUnchanged | Key::CollapseUnchanged => "diff-fold".to_owned(),
        _ => format!("diff-{label:?}"),
    };
    let control = focus::optional_setting(id, button, action);
    tooltip::view(control, text(hint).size(12), tooltip::Position::Bottom).into()
}

pub(crate) fn toolbar(app: &App) -> Option<Element<'_, Message>> {
    let tab = app.preview();
    let document = tab.document.as_ref().filter(|d| d.comparison.is_some());
    if document.is_none() && tab.commit_index().is_none() {
        return None;
    }
    let count = document
        .and_then(|doc| doc.comparison.as_ref())
        .map_or(0, |c| c.hunks.len());
    let selected = tab.selected_hunk.filter(|index| *index < count);
    let nav = |next, label, icon, id| {
        container(tool(
            app,
            icon,
            label,
            (count > 0).then_some(Message::Comparison(Event::Step(next))),
            false,
            Some(if next {
                Command::NextChange
            } else {
                Command::PreviousChange
            }),
        ))
        .id(id)
    };
    let mut args = FluentArgs::new();
    args.set("current", selected.map_or(0, |index| index + 1) as i64);
    args.set("count", count as i64);
    let mut actions = row![
        nav(
            false,
            Key::DiffPreviousChange,
            Icon::Up,
            "diff-previous-change"
        ),
        nav(true, Key::DiffNextChange, Icon::Down, "diff-next-change")
    ]
    .spacing(2)
    .align_y(Alignment::Center);
    if tab.working_comparison() || tab.commit_comparison() {
        actions = actions.push(
            container(tool(
                app,
                Icon::External,
                Key::OpenWorkingSource,
                Some(Message::OpenWorkingSource),
                false,
                Some(Command::OpenWorkingSource),
            ))
            .id("diff-source"),
        );
    }
    if let Some(index) = tab.commit_index() {
        let go = |i| Message::Comparison(Event::File(i));
        actions = actions
            .push(vertical_divider().height(16))
            .push(
                container(tool(
                    app,
                    Icon::Back,
                    Key::DiffPreviousFile,
                    index.checked_sub(1).map(go),
                    false,
                    None,
                ))
                .id("diff-prev-file"),
            )
            .push(
                container(tool(
                    app,
                    Icon::Right,
                    Key::DiffNextFile,
                    (index + 1 < tab.commit_files.len()).then(|| go(index + 1)),
                    false,
                    None,
                ))
                .id("diff-next-file"),
            )
            .push(tooltip::view(
                focus::menu_trigger(
                    "diff-files-trigger",
                    container(crate::ui::icons::icon(Icon::List, theme::MUTED))
                        .center(24)
                        .id("diff-files"),
                    |point| Message::Comparison(Event::Files(Some(point))),
                ),
                text(app.i18n.text(Key::DiffFiles)).size(12),
                tooltip::Position::Bottom,
            ));
    }
    // Keep navigation available during loading and if Git cannot read this file.
    let Some(document) = document else {
        return Some(panel(row![actions]));
    };
    let options = tab.diff_options;
    let mode = app.workspace.preferences.diff_view;
    let id = tab.id;
    let mut bar = row![
        actions,
        container(select(
            "diff-view-choice",
            app,
            &[
                (DiffView::SideBySide, Key::DiffColumns),
                (DiffView::Unified, Key::DiffSingle)
            ],
            mode,
            |view| Message::Comparison(Event::View(view))
        ))
        .id("diff-view"),
        container(select(
            "diff-spaces-choice",
            app,
            &[
                (SpacePolicy::Exact, Key::DiffExact),
                (SpacePolicy::Trim, Key::DiffTrim),
                (SpacePolicy::Ignore, Key::DiffIgnore),
                (SpacePolicy::IgnoreBlank, Key::DiffBlank)
            ],
            options.spaces,
            move |spaces| Message::Comparison(Event::Configure(Options { spaces, ..options }))
        ))
        .id("diff-spaces"),
        container(select(
            "diff-highlight-choice",
            app,
            &[
                (Highlight::Words, Key::DiffWords),
                (Highlight::Lines, Key::DiffLines),
                (Highlight::Split, Key::DiffSplit),
                (Highlight::Characters, Key::DiffChars),
                (Highlight::Off, Key::DiffOff)
            ],
            options.highlight,
            move |highlight| Message::Comparison(Event::Configure(Options {
                highlight,
                ..options
            }))
        ))
        .id("diff-highlight")
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    let mut toggles = Row::new().spacing(2).align_y(Alignment::Center);
    if app.has_git_conflict() {
        toggles = toggles.push(
            container(tool(
                app,
                Icon::Wand,
                Key::DiffResolve,
                tab.can_edit_comparison()
                    .then_some(Message::Comparison(Event::Resolve(tab.id))),
                false,
                None,
            ))
            .id("diff-resolve-simple"),
        );
    }
    if document.can_fold() {
        let folded = tab.folding.collapsed;
        toggles = toggles.push(
            container(tool(
                app,
                if folded {
                    Icon::ExpandLines
                } else {
                    Icon::CollapseLines
                },
                if folded {
                    Key::ExpandUnchanged
                } else {
                    Key::CollapseUnchanged
                },
                Some(Message::ToggleUnchanged(id)),
                folded,
                None,
            ))
            .id("fold-unchanged"),
        );
    }
    if mode == DiffView::SideBySide {
        toggles = toggles.push(
            container(tool(
                app,
                Icon::SyncScroll,
                Key::DiffSync,
                Some(Message::Comparison(Event::Sync)),
                tab.independent_after.is_none(),
                None,
            ))
            .id("diff-sync"),
        );
    }
    bar = bar.push(
        toggles.push(
            text(app.i18n.format(Key::DiffChangeCount, &args))
                .size(12)
                .style(theme::MUTED.text()),
        ),
    );
    if app.has_git_conflict() {
        let saved = tab.can_edit_comparison()
            && !tab.stage_pending
            && tab
                .editor
                .as_ref()
                .is_some_and(|buffer| !buffer.protected() && buffer.error.is_none());
        let action = saved.then_some(Message::Comparison(Event::MarkResolved(tab.id)));
        bar = bar.push(
            container(focus::optional_setting(
                "diff-mark-resolved",
                theme::compact_button(app.i18n.text(Key::GitMarkResolved))
                    .on_press_maybe(action.clone()),
                action,
            ))
            .id("git-mark-resolved"),
        );
    } else if tab.working_comparison() {
        let message = |event: fn(u64, [u8; 32], usize) -> Event| {
            selected.map(|index| Message::Comparison(event(tab.id, document.fingerprint, index)))
        };
        let restore = message(Event::Restore).filter(|_| tab.can_restore_hunk());
        let restore = focus::optional_setting(
            "diff-restore-action",
            theme::compact_button(app.i18n.text(Key::DiffRestore)).on_press_maybe(restore.clone()),
            restore,
        );
        let action = message(Event::Stage).filter(|_| tab.can_stage_hunk());
        let stage =
            theme::compact_button(app.i18n.text(Key::DiffStage)).on_press_maybe(action.clone());
        let stage = container(stage).id("diff-stage-selected");
        let stage: Element<'_, Message> =
            if tab.editor.as_ref().is_some_and(|buffer| buffer.protected()) {
                crate::ui::tooltip::view(
                    stage,
                    text(app.i18n.text(Key::DiffStageSaveFirst)).size(12),
                    crate::ui::tooltip::Position::Bottom,
                )
                .into()
            } else {
                stage.into()
            };
        let stage = focus::optional_setting("diff-stage-action", stage, action);
        let edits = row![container(restore).id("diff-restore-selected"), stage].spacing(4);
        bar = if options.spaces == SpacePolicy::Exact {
            bar.push(edits)
        } else {
            bar.push(tooltip::view(
                edits,
                text(app.i18n.text(Key::DiffExactRequired)).size(12),
                tooltip::Position::Bottom,
            ))
        };
    }
    Some(panel(bar))
}

fn panel(bar: Row<'_, Message>) -> Element<'_, Message> {
    focus::toolbar(column![
        container(bar.wrap())
            .width(Length::Fill)
            .padding([2, 8])
            .style(theme::surface),
        divider()
    ])
}

pub(crate) fn file_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let tab = app.preview();
    let Some(point) = tab.commit_menu else {
        return context_menu::idle(base);
    };
    context_menu::overlay(
        base,
        point,
        iced::Size::new(390., 390.),
        move || {
            let current = tab.commit_index();
            let entries = tab
                .commit_files
                .iter()
                .enumerate()
                .map(|(i, file)| changed_tree::Entry {
                    original: file.original.clone(),
                    inclusion: None,
                    flat: false,
                    path: file.path.clone(),
                    status: crate::domain::changes::FileStatus::from_git(file.status),
                    selected: current == Some(i),
                    open: Message::Comparison(Event::File(i)),
                })
                .collect();
            let tree = changed_tree::view(
                entries,
                &tab.commit_folders,
                &app.i18n,
                |path| Message::Comparison(Event::Folder(path)),
                350.,
                0,
                None,
            );
            column![
                text(app.i18n.text(Key::DiffFiles)).size(13),
                divider(),
                crate::ui::focus::file_list(
                    scrollable(tree)
                        .height(340)
                        .direction(scrollable::Direction::Both {
                            vertical: Default::default(),
                            horizontal: Default::default()
                        })
                        .style(theme::scroll)
                        .into(),
                    true
                )
            ]
            .spacing(5)
            .into()
        },
        Message::Comparison(Event::Files(None)),
    )
}
