//! Report active Git operations independently of the selected log or branch.
use super::{
    Alignment, App, Column, Element, Icon, Key, Length, Message, button, column, container,
    context_menu, row, scrollable, sized_icon, text, theme,
};
use crate::{
    app::changes::{Event as Change, conflict_id},
    domain::changes::{InProgress, OperationKind},
    ui::{
        focus::{self, KeyboardButton},
        modal,
    },
};

fn label(app: &App, op: &InProgress) -> String {
    let key = match op.kind {
        OperationKind::Rebase => Key::GitRebasing,
        OperationKind::Merge => Key::GitMerging,
        OperationKind::Pick => Key::GitPicking,
        OperationKind::Revert => Key::GitReverting,
        OperationKind::Apply => Key::GitApplying,
        OperationKind::Bisect => Key::GitBisecting,
        OperationKind::Sequence => Key::GitSequencing,
    };
    let mut title = app.i18n.text(key);
    if let Some((step, total)) = op.step {
        title.push_str(&format!(" {step}/{total}"));
    }
    title
}

pub(in crate::ui::screens) fn indicator(app: &App) -> Element<'_, Message> {
    let status = &app.changes.status;
    let mut parts = Vec::new();
    if let Some(op) = status.operations.values().next() {
        parts.push(label(app, op));
        if status.operations.len() > 1 {
            parts.push(format!("+{}", status.operations.len() - 1));
        }
    }
    let (symbol, tone) = if status.conflicts.is_empty() {
        (Icon::Branch, theme::YELLOW)
    } else {
        parts.push(format!(
            "{} ({})",
            app.i18n.text(Key::GitConflicts),
            status.conflicts.len()
        ));
        (Icon::Warning, theme::RED)
    };
    focus::header_strip(
        container(
            button(
                row![
                    sized_icon(symbol, tone, 15.),
                    text(parts.join(" · "))
                        .size(12)
                        .font(theme::semibold())
                        .style(tone.text()),
                    sized_icon(Icon::Down, tone, 12.)
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 6])
            .style(theme::branch_badge)
            .keyboard_action(
                "git-activity-trigger",
                Message::Worktree(Change::Operations(true)),
            ),
        )
        .id("git-activity"),
    )
}

pub(in crate::ui::screens) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if !app.operations_visible() {
        return context_menu::idle(base);
    }
    modal::bounded_overlay(
        base,
        move |height| dialog(app, height),
        560.,
        Message::DismissDialog,
    )
}

fn dialog(app: &App, height: f32) -> Element<'_, Message> {
    let status = &app.changes.status;
    let mut items = Column::new().spacing(8);
    let mut operations = Column::new().spacing(8);
    for (root, op) in &status.operations {
        let section = column![
            text(label(app, op))
                .size(15)
                .font(theme::semibold())
                .style(theme::YELLOW.text()),
            text(root.display().to_string())
                .size(12)
                .style(theme::MUTED.text())
        ]
        .spacing(4);
        let actionable = op.kind.command().is_some()
            && !op.head.is_empty()
            && app
                .repository
                .as_ref()
                .is_some_and(|repos| repos.get(root).is_some());
        let ready = actionable && !app.modules.git.git_actions.pending;
        let section = if actionable {
            section.push(
                row![
                    theme::compact_button(app.i18n.text(Key::GitHistoryContinue)).keyboard_action(
                        format!("git-continue-{root:?}"),
                        (ready && !op.blocked)
                            .then(|| Message::Worktree(Change::Resume(root.clone(), false)))
                    ),
                    theme::compact_button(app.i18n.text(Key::GitHistoryAbort)).keyboard_action(
                        format!("git-abort-{root:?}"),
                        ready.then(|| Message::Worktree(Change::Resume(root.clone(), true)))
                    )
                ]
                .spacing(8)
                .wrap(),
            )
        } else {
            section
        };
        let section = if ready {
            section.into()
        } else {
            focus::reading(format!("git-operation-{root:?}"), section)
        };
        operations = operations.push(focus::action_row(section));
    }
    if !status.operations.is_empty() {
        items = items.push(focus::panel(operations));
    }
    if !status.conflicts.is_empty() {
        items = items.push(text(app.i18n.text(Key::GitReviewConflicts)).size(13));
        let mut files = Column::new().spacing(8);
        for path in &status.conflicts {
            let name = app
                .workspace
                .directory()
                .and_then(|root| path.strip_prefix(root).ok())
                .unwrap_or(path);
            let review = Message::Worktree(Change::Review(path.clone()));
            files = files.push(focus::tree_row(
                conflict_id(path),
                button(
                    row![
                        sized_icon(Icon::Warning, theme::RED, 15.),
                        text(name.display().to_string()).size(13)
                    ]
                    .align_y(Alignment::Center)
                    .spacing(8),
                )
                .style(theme::action(false))
                .width(Length::Fill)
                .padding([5, 6])
                .on_press(review.clone()),
                review.clone(),
                0,
                None,
                Some(review),
            ));
        }
        items = items.push(focus::panel(files));
    }
    let title = if status.conflicts.is_empty() {
        Key::GitActivity
    } else {
        Key::GitConflicts
    };
    let body = modal::content(app.i18n.text(title))
        .push(
            container(focus::rows(
                scrollable(items.width(Length::Fill)).style(theme::scroll),
            ))
            .max_height((height - 96.).clamp(48., 340.)),
        )
        .push(focus::strip(
            modal::actions()
                .push(
                    theme::text_button(app.i18n.text(Key::Refresh)).keyboard_action(
                        "git-activity-refresh",
                        Message::Worktree(Change::RefreshManually),
                    ),
                )
                .push(
                    theme::text_button(app.i18n.text(Key::GitCloseActivity))
                        .keyboard_action("git-activity-close", Message::DismissDialog),
                ),
            true,
        ));
    focus::panels(
        container(focus::retain_rows(body, Some("git-activity-close")))
            .id("git-activity-dialog")
            .into(),
        &app.workspace.preferences.shortcuts,
    )
}
