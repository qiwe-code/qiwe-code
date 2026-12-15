//! Show the active launch, paused call stack, variables, and watch expression.
use crate::ui::focus::{self, KeyboardButton};
use crate::{
    app::{
        App, Message,
        editor::debugger::{self, Event, Phase, Session},
    },
    domain::shortcuts::Command,
    i18n::Key,
    ui::theme::{self, iced},
};
use iced::{
    Element, Length,
    widget::{column, container, row, scrollable, text},
};

pub(super) fn panel<'a>(app: &'a App, s: &'a Session) -> Element<'a, Message> {
    let t = |key| app.i18n.text(key);
    let button = |key, event| {
        theme::text_button(t(key))
            .keyboard_action(format!("debug-{key:?}"), debugger::message(event))
    };
    let mut first = "debug-status";
    let project = s.project_action.is_some();
    let key = match &s.phase {
        Phase::Loading | Phase::Starting if project => Key::Loading,
        Phase::Stopping if project => Key::ProjectStopping,
        Phase::Stopped if project => Key::ProjectStopped,
        Phase::Finished if project => {
            if s.report.as_ref().is_some_and(|r| {
                r.outcome == crate::infrastructure::language_server::run_tests::Outcome::Passed
            }) {
                Key::TargetFinished
            } else {
                Key::TargetFailed
            }
        }
        Phase::Saving => Key::TestSaving,
        Phase::Loading | Phase::Starting => Key::DebugStarting,
        Phase::Choosing => Key::DebugChoose,
        Phase::Running => Key::DebugRunning,
        Phase::Paused(_) => Key::DebugPaused,
        Phase::Finished if !s.paused_once => Key::DebugMissed,
        Phase::Finished => Key::DebugFinished,
        Phase::Stopping => Key::DebugStopping,
        Phase::Stopped => Key::DebugStopped,
        Phase::Error(k) => *k,
    };
    let mut header = row![focus::reading(
        "debug-status",
        text(t(key)).size(14).font(theme::semibold())
    )]
    .spacing(6)
    .align_y(iced::Alignment::Center);
    if !s.name.is_empty() {
        header = header.push(text(&s.name).size(13));
    }
    if matches!(s.phase, Phase::Running | Phase::Starting | Phase::Paused(_)) {
        header = header.push(button(
            if project {
                Key::ProjectStop
            } else {
                Key::DebugStop
            },
            Event::Stop,
        ));
    }
    if matches!(s.phase, Phase::Error(_) | Phase::Choosing | Phase::Finished) {
        header = header.push(button(Key::DebugEditConfig, Event::EditConfig));
    }
    header = header.push(button(
        if project {
            Key::TestClose
        } else {
            Key::DebugClose
        },
        Event::Close,
    ));
    let mut contents = column![header].spacing(4);
    if let Some(report) = &s.report {
        contents = contents.push(text(format!("{:.2?}", report.elapsed)).size(12));
        if !report.output.trim_end().is_empty() {
            first = "debug-output";
            contents = contents.push(super::session::output(app, first, &report.output));
        }
    }
    if matches!(s.phase, Phase::Choosing) {
        first = "debug-config-0";
        let mut choices = column![].spacing(2);
        for (i, config) in s.configs.iter().enumerate() {
            let choose = debugger::message(Event::Choose(i));
            choices = choices.push(focus::tree_row(
                format!("debug-config-{i}"),
                theme::text_button(config.name.clone()).on_press(choose.clone()),
                choose,
                0,
                None,
                None,
            ));
        }
        contents = contents.push(focus::rows(container(scrollable(choices)).max_height(164)));
    }
    if !project && matches!(s.phase, Phase::Running | Phase::Starting | Phase::Paused(_)) {
        let point = if s.verified {
            Key::DebugBreakpointActive
        } else {
            Key::DebugBreakpointPending
        };
        contents = contents.push(
            row![
                text(t(point)).size(12),
                text(format!(
                    "{}:{}",
                    s.file.file_name().unwrap_or_default().to_string_lossy(),
                    s.line + 1
                ))
                .size(12)
            ]
            .spacing(6),
        );
    }
    if let Phase::Paused(p) = &s.phase {
        let step = |command| {
            let shortcuts = &app.workspace.preferences.shortcuts;
            let mut label = t(crate::app::shortcuts::title(command));
            if !shortcuts.conflict(command) {
                label.push_str(&format!("  {}", shortcuts.binding(command).label()));
            }
            theme::text_button(label).keyboard_action(
                format!("debug-{command:?}"),
                crate::app::shortcuts::command_message(command),
            )
        };
        contents = contents.push(
            row![
                step(Command::DebugContinue),
                step(Command::DebugNext),
                step(Command::DebugInto),
                step(Command::DebugOut)
            ]
            .spacing(6)
            .wrap(),
        );
        let mut frames =
            column![text(t(Key::DebugStack)).size(12).font(theme::semibold())].spacing(2);
        for (index, frame) in p.frames.iter().enumerate() {
            let select = debugger::message(Event::SelectFrame(index));
            let frame_button = theme::text_button(
                frame
                    .source
                    .as_ref()
                    .and_then(|(file, line)| {
                        file.file_name().map(|name| {
                            format!("{}  {}:{}", frame.name, name.to_string_lossy(), line + 1)
                        })
                    })
                    .unwrap_or_else(|| frame.name.clone()),
            )
            .on_press_maybe((index != p.selected).then(|| select.clone()));
            frames = frames.push(focus::tree_row(
                format!("debug-frame-{index}"),
                frame_button,
                select,
                0,
                None,
                None,
            ));
        }
        let mut values =
            column![text(t(Key::DebugLocals)).size(12).font(theme::semibold())].spacing(3);
        for (name, value) in &p.locals {
            values = values.push(text(format!("{name} = {value}")).size(12));
        }
        contents = contents.push(
            row![
                focus::rows(
                    container(scrollable(frames))
                        .width(Length::FillPortion(1))
                        .max_height(100)
                ),
                focus::reading(
                    "debug-locals",
                    container(scrollable(values))
                        .width(Length::FillPortion(1))
                        .max_height(100)
                )
            ]
            .spacing(12),
        );
        contents = contents.push(
            row![
                theme::compact_field(&t(Key::DebugWatch), &s.expression)
                    .id("debug-watch")
                    .on_input(|v| debugger::message(Event::Expression(v)))
                    .on_submit(debugger::message(Event::Evaluate)),
                button(Key::DebugEvaluate, Event::Evaluate)
            ]
            .spacing(6),
        );
        if let Some((expr, value)) = &s.watch {
            contents = contents.push(
                text(format!(
                    "{expr} = {}",
                    value.clone().unwrap_or_else(|| t(Key::DebugValueMissing))
                ))
                .size(13),
            );
        }
    }
    super::session::panel(
        container(contents).padding([6, 12]).width(Length::Fill),
        first,
    )
}
