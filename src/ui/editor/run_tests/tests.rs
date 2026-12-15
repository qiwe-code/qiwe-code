use super::*;
use crate::{
    app::editor::{self, run_tests::Event},
    i18n::{I18n, Language},
    infrastructure::language_server::run_tests::{Report, Test},
};
use std::{rc::Rc, sync::Arc};

#[test]
fn test_panel_opens_failures_and_requires_explicit_stop_and_rerun() {
    use super::iced::keyboard::key::Named::*;
    let test: Test = serde_json::from_value(serde_json::json!({
        "name":"example", "program":"go", "format":"go-json","directory":".","arguments":[],
        "choices":[{"mode":"race","name":"race","format":"go-json","arguments":[]}]
    }))
    .unwrap();
    let result = Phase::Result(Arc::new(Report {
        outcome: Outcome::Failed,
        elapsed: Default::default(),
        output: "test output\n".repeat(80),
        failure: Some(("file.go".into(), 3)),
    }));
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let app = App::new(Rc::new(I18n::new(language)));
        let run = |phase, keys: &[super::iced::keyboard::key::Named]| {
            let panel = view(&app, phase, Some(&test), None);
            let mut ui =
                iced_test::simulator(focus::panels(panel, &app.workspace.preferences.shortcuts));
            ui.tap_key(F6);
            for key in keys {
                ui.tap_key(*key);
            }
            ui.into_messages().collect::<Vec<_>>()
        };
        let messages = run(&Phase::Running, &[Enter, Space, Escape]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Editor(editor::Event::FocusSource)]
            ),
            "{messages:?}"
        );
        let messages = run(&Phase::Running, &[Tab, Enter]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Editor(editor::Event::Tests(Event::Stop))]
            ),
            "{messages:?}"
        );
        let messages = run(&result, &[End, PageUp, Home, Tab, Tab, Enter]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Editor(editor::Event::Tests(Event::OpenFailure))]
            ),
            "{messages:?}"
        );
        let messages = run(&result, &[Tab, Tab, Tab, Space]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Editor(editor::Event::Tests(Event::Again))]
            ),
            "{messages:?}"
        );
        let messages = run(&result, &[Tab, Tab, Tab, Tab, Tab, Enter]);
        assert!(
            matches!(
                messages.as_slice(),
                [Message::Editor(editor::Event::Tests(Event::ChooseMode(
                    Some(Mode::Race)
                )))]
            ),
            "{messages:?}"
        );
    }
}
