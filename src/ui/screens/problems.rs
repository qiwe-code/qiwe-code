//! List diagnostics from the current revision and navigate to their source ranges.

use crate::ui::focus::{self, KeyboardButton};
use crate::{
    app::{App, Message, editor::Event},
    i18n::Key,
    ui::theme::{self, iced},
};
use iced::{
    Element, Length,
    widget::{button, column, text},
};

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let t = |key| app.i18n.text(key);
    let hint = |key| text(t(key)).size(13).style(theme::MUTED.text());
    let filter = &app.editor.problem_filter;
    use crate::{
        domain::shortcuts::Command,
        ui::{icons::Icon, presentation::IconButton, tooltip},
    };
    let mut tools = iced::widget::row![
        theme::compact_field(&t(Key::OutlineFilter), filter)
            .id("problem-filter")
            .on_input(|value| Message::Editor(Event::FilterProblems(value)))
    ]
    .align_y(iced::Alignment::Center);
    if app.has_file_problems() {
        let shortcuts = &app.workspace.preferences.shortcuts;
        for (command, icon, id) in [
            (Command::PreviousProblem, Icon::Up, "previous-problem"),
            (Command::NextProblem, Icon::Down, "next-problem"),
        ] {
            let mut label = t(crate::app::shortcuts::title(command));
            if !shortcuts.conflict(command) {
                label.push_str(&format!("  {}", shortcuts.binding(command).label()));
            }
            let button = IconButton::Compact
                .button(icon, None, false)
                .keyboard_action(
                    id,
                    Message::Editor(Event::StepProblem(command == Command::NextProblem)),
                );
            tools = tools.push(tooltip::view(
                button,
                text(label).size(12),
                tooltip::Position::Bottom,
            ));
        }
    }
    let mut rows = column![tools].spacing(6);
    if !app.can_view_file_problems() {
        return rows.push(hint(Key::ProblemsSelectFile)).into();
    }
    let Some(report) = app.current_diagnostic_report() else {
        return rows.push(hint(Key::Loading)).into();
    };
    if report.failed {
        return rows.push(hint(Key::ProblemsUnavailable)).into();
    }
    rows = rows.push(text(&app.preview().title).font(theme::semibold()).size(14));
    if report.diagnostics.is_empty() {
        return rows
            .push(
                text(t(Key::ProblemsEmpty))
                    .size(13)
                    .style(theme::MUTED.text()),
            )
            .into();
    }
    let query = filter.trim().to_lowercase();
    let mut found = false;
    for (index, diagnostic) in report.diagnostics.iter().enumerate() {
        let start = diagnostic.range.start;
        let severity = match diagnostic.severity {
            Some(1) => Key::ProblemError,
            Some(2) => Key::ProblemWarning,
            Some(4) => Key::ProblemHint,
            _ => Key::ProblemInfo,
        };
        let heading = format!(
            "{} · {}:{}",
            t(severity),
            start.line + 1,
            start.character + 1
        );
        if !query.is_empty()
            && !heading.to_lowercase().contains(&query)
            && !diagnostic.message.to_lowercase().contains(&query)
            && !diagnostic
                .origin()
                .is_some_and(|origin| origin.to_lowercase().contains(&query))
        {
            continue;
        }
        found = true;
        let mut row = column![
            text(heading).size(12).style(theme::MUTED.text()),
            text(&diagnostic.message).size(13)
        ]
        .spacing(2);
        if let Some(origin) = diagnostic.origin() {
            row = row.push(text(origin).size(12).style(theme::MUTED.text()));
        }
        let open = Message::Editor(Event::OpenProblem(
            report.tab,
            report.text.clone(),
            diagnostic.clone(),
        ));
        let fixes = app.problem_fixes_message(diagnostic);
        rows = rows.push(focus::tree_row(
            format!("problem-{}-{index}", report.tab),
            button(row)
                .width(Length::Fill)
                .padding([4, 6])
                .style(theme::tree_item(false))
                .on_press(open.clone()),
            open,
            0,
            None,
            fixes.clone(),
        ));
        if let Some(fixes) = fixes {
            rows = rows.push(
                theme::text_button(t(Key::ProblemFixes))
                    .keyboard_action(format!("problem-fixes-{}-{index}", report.tab), fixes),
            );
        }
    }
    if !found {
        rows = rows.push(hint(Key::SearchNoResults));
    }
    rows.into()
}
