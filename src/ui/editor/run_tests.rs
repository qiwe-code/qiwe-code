//! Show the selected test's result alongside the editable source.
use crate::app::{App, Message};
use crate::i18n::Key;
use crate::ui::focus::{self, KeyboardButton};
use crate::ui::theme::{self, iced};
use crate::{
    app::editor::run_tests::{self, Phase, Session},
    infrastructure::language_server::run_tests::{Mode, Outcome},
};
use iced::{
    Element, Length,
    widget::{column, container, row, space, text},
};

pub(super) fn panel<'a>(app: &'a App, session: &'a Session) -> Element<'a, Message> {
    view(
        app,
        &session.phase,
        session.selected.as_deref(),
        session.mode,
    )
}

fn view<'a>(
    app: &'a App,
    phase: &'a Phase,
    selected: Option<&'a crate::infrastructure::language_server::run_tests::Test>,
    mode: Option<Mode>,
) -> Element<'a, Message> {
    let mut first = "test-status";
    let result = match phase {
        Phase::Result(report) => Some(report),
        _ => None,
    };
    let executable = selected.is_some_and(|t| t.is_executable());
    let key = match phase {
        Phase::Saving => Key::TestSaving,
        Phase::Selecting => Key::TestSelecting,
        Phase::Running if executable => Key::TargetRunning,
        Phase::Running => Key::TestRunning,
        Phase::Stopping => Key::TestStopping,
        Phase::Error(key) => *key,
        Phase::Stopped => Key::TestStopped,
        Phase::Result(r) => match r.outcome {
            Outcome::Passed if executable => Key::TargetFinished,
            Outcome::Failed if executable => Key::TargetFailed,
            Outcome::Passed => Key::TestPassed,
            Outcome::Failed => Key::TestFailed,
            Outcome::Stopped => Key::TestStopped,
            Outcome::NoMatch => Key::TestNoMatch,
        },
    };
    let action = |key, event| {
        theme::text_button(app.i18n.text(key))
            .keyboard_action(format!("test-{key:?}"), run_tests::message(event))
    };
    let mut header = row![focus::reading(
        "test-status",
        text(app.i18n.text(key)).size(14).font(theme::semibold())
    )]
    .align_y(iced::Alignment::Center)
    .spacing(8);
    if let Some(t) = selected {
        let name = mode
            .and_then(|m| t.choice(m))
            .map_or(t.name.as_str(), |choice| choice.name.as_str());
        header = header.push(text(name).size(13));
    }
    if let Some(r) = result {
        header = header.push(
            text(format!("{:.2?}", r.elapsed))
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    header = header.push(space::horizontal());
    if result.is_some_and(|r| r.outcome == Outcome::Failed && r.failure.is_some()) {
        header = header.push(action(Key::TestOpenFailure, run_tests::Event::OpenFailure));
    }
    if matches!(phase, Phase::Saving | Phase::Selecting | Phase::Running) {
        header = header.push(action(Key::TestStop, run_tests::Event::Stop));
    } else if selected.is_some() && !matches!(phase, Phase::Stopping) {
        header = header.push(action(Key::TestAgain, run_tests::Event::Again));
    }
    header = header.push(action(Key::TestClose, run_tests::Event::Close));
    let mut contents = column![header].spacing(4);
    if let Some(test) = selected
        && !test.choices.is_empty()
        && matches!(phase, Phase::Result(_) | Phase::Stopped | Phase::Error(_))
    {
        let mut modes = row![].spacing(8);
        if mode.is_some() {
            modes = modes.push(action(
                Key::TestRunSelected,
                run_tests::Event::ChooseMode(None),
            ));
        }
        for choice in &test.choices {
            if mode == Some(choice.mode) {
                continue;
            }
            let key = match choice.mode {
                Mode::Race => Key::TestRunRace,
                Mode::Package => Key::TestRunPackage,
                Mode::Fuzz => Key::TestRunFuzz,
            };
            modes = modes.push(action(key, run_tests::Event::ChooseMode(Some(choice.mode))));
        }
        contents = contents.push(modes.wrap());
    }
    if let Some(r) = result
        && !r.output.trim().is_empty()
    {
        first = "test-output";
        contents = contents.push(super::session::output(app, first, &r.output));
    }
    super::session::panel(
        container(contents).padding([6, 12]).width(Length::Fill),
        first,
    )
}

#[cfg(test)]
mod tests;
