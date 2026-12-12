//! Report active Git operations independently of the selected log or branch.
use super::{
    Alignment, App, Column, Element, Icon, Key, Length, Message, button, column, container,
    context_menu, row, scrollable, sized_icon, text, theme,
};
use crate::{
    app::changes::Event as Change,
    domain::changes::{InProgress, OperationKind},
    ui::modal,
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
        .on_press(Message::Worktree(Change::Operations(true))),
    )
    .id("git-activity")
    .into()
}

pub(in crate::ui::screens) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if !app.operations_visible() {
        return context_menu::idle(base);
    }
    let status = &app.changes.status;
    let mut items = Column::new().spacing(8);
    for (root, op) in &status.operations {
        let mut section = column![
            text(label(app, op))
                .size(15)
                .font(theme::semibold())
                .style(theme::YELLOW.text()),
            text(root.display().to_string())
                .size(12)
                .style(theme::MUTED.text())
        ]
        .spacing(4);
        if op.kind.command().is_some()
            && !op.head.is_empty()
            && app
                .repository
                .as_ref()
                .is_some_and(|repos| repos.get(root).is_some())
        {
            let ready = !app.modules.git.git_actions.pending;
            section = section.push(
                row![
                    theme::compact_button(app.i18n.text(Key::GitHistoryContinue)).on_press_maybe(
                        (ready && !op.blocked)
                            .then(|| Message::Worktree(Change::Resume(root.clone(), false)))
                    ),
                    theme::compact_button(app.i18n.text(Key::GitHistoryAbort)).on_press_maybe(
                        ready.then(|| Message::Worktree(Change::Resume(root.clone(), true)))
                    )
                ]
                .spacing(8)
                .wrap(),
            );
        }
        items = items.push(section);
    }
    if !status.conflicts.is_empty() {
        items = items.push(text(app.i18n.text(Key::GitReviewConflicts)).size(13));
        for path in &status.conflicts {
            let name = app
                .workspace
                .directory()
                .and_then(|root| path.strip_prefix(root).ok())
                .unwrap_or(path);
            items = items.push(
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
                .on_press(Message::Worktree(Change::Review(path.clone()))),
            );
        }
    }
    let title = if status.conflicts.is_empty() {
        Key::GitActivity
    } else {
        Key::GitConflicts
    };
    let body = modal::content(app.i18n.text(title))
        .push(container(scrollable(items.width(Length::Fill)).style(theme::scroll)).max_height(340))
        .push(
            modal::actions()
                .push(
                    theme::text_button(app.i18n.text(Key::Refresh))
                        .on_press(Message::Worktree(Change::RefreshManually)),
                )
                .push(
                    theme::text_button(app.i18n.text(Key::GitCloseActivity))
                        .on_press(Message::DismissDialog),
                ),
        );
    modal::overlay(base, body.into(), 560., Message::DismissDialog)
}
