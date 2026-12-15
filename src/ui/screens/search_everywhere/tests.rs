use super::*;
use crate::ui::theme::iced;
use crate::{
    app::search_everywhere::{Dialog, Scope},
    domain::workspace::{Project, Space},
    i18n::{I18n, Language},
};
use iced::{
    keyboard,
    widget::{button, container},
};
use std::{path::PathBuf, rc::Rc};

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.spaces = vec![Space {
        name: "Work".into(),
        collapsed: false,
        projects: vec![Project {
            name: "Alpha".into(),
            directory: PathBuf::from("/tmp/alpha"),
            pinned: false,
            all_projects_order: None,
        }],
        archived_projects: Vec::new(),
        deployments: Vec::new(),
    }];
    app.workspace.select_project(0, 0);
    app.search_everywhere.dialog = Some(Dialog {
        scope: Scope::All,
        query: "ma".into(),
        rows: vec![Row::File {
            name: "main.rs".into(),
            directory: String::new(),
            path: PathBuf::from("/tmp/alpha/main.rs"),
        }],
        selection: 0,
        symbols: None,
    });
    app
}

fn key_press(named: keyboard::key::Named, code: keyboard::key::Code) -> iced::Event {
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: keyboard::Key::Named(named),
        modified_key: keyboard::Key::Named(named),
        physical_key: keyboard::key::Physical::Code(code),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::NONE,
        repeat: false,
        text: None,
    })
}

#[test]
fn popup_keys_map_to_search_events() {
    use keyboard::key::Named;
    let press = |named: Named| match key_press(named, keyboard::key::Code::Escape) {
        iced::Event::Keyboard(event) => event,
        _ => unreachable!(),
    };
    assert_eq!(
        key_event(&press(Named::ArrowDown)),
        Some(Event::Moved(true))
    );
    assert_eq!(key_event(&press(Named::ArrowUp)), Some(Event::Moved(false)));
    assert_eq!(key_event(&press(Named::Enter)), Some(Event::Selected));
    assert_eq!(
        key_event(&press(Named::Tab)),
        Some(Event::CycleScope(false))
    );
    assert_eq!(key_event(&press(Named::Escape)), Some(Event::Cancel));
    // Typing keys stay with the input.
    assert_eq!(key_event(&press(Named::Backspace)), None);
}

#[test]
fn escape_and_arrows_reach_the_popup_with_a_focused_input() {
    for (named, code, expected) in [
        (
            keyboard::key::Named::Escape,
            keyboard::key::Code::Escape,
            Event::Cancel,
        ),
        (
            keyboard::key::Named::ArrowDown,
            keyboard::key::Code::ArrowDown,
            Event::Moved(true),
        ),
    ] {
        let app = app();
        let base = container(button("Background"))
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
        let view = overlay(&app, base);
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (900., 700.), view);
        ui.click(iced::widget::Id::new(INPUT_ID)).unwrap();
        ui.simulate([key_press(named, code)]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert_eq!(messages.len(), 1);
        assert!(
            matches!(&messages[0], Message::SearchEverywhere(event) if *event == expected),
            "expected {expected:?}, got {messages:?}"
        );
    }
}

#[test]
fn only_a_press_outside_the_search_panel_dismisses_it() {
    use iced::{Event as IcedEvent, mouse};
    let app = app();
    let view = overlay(
        &app,
        container(button("Background")).center(Length::Fill).into(),
    );
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (900., 700.), view);
    let input = ui
        .find(iced::widget::Id::new(INPUT_ID))
        .unwrap()
        .visible_bounds()
        .unwrap();
    for point in [input.center(), iced::Point::new(4., 4.)] {
        ui.point_at(point);
        ui.simulate([
            IcedEvent::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            IcedEvent::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
    }
    let messages: Vec<_> = ui.into_messages().collect();
    assert!(matches!(
        messages.as_slice(),
        [Message::SearchEverywhere(Event::Cancel)]
    ));
}

#[test]
fn localized_action_search_shows_the_effective_shortcut_and_accepts_enter() {
    use crate::domain::shortcuts::Command;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let mut binding = Command::ProjectFiles.default_binding();
        binding.key = "F6".into();
        binding.control = false;
        binding.super_key = false;
        app.workspace
            .preferences
            .shortcuts
            .assign(Command::ProjectFiles, binding.clone())
            .unwrap();
        let dialog = app.search_everywhere.dialog.as_mut().unwrap();
        dialog.scope = Scope::Actions;
        dialog.rows = vec![Row::Command(Command::ProjectFiles)];
        let view = overlay(
            &app,
            container(button("Background")).center(Length::Fill).into(),
        );
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (900., 700.), view);
        let label = ui.find(app.i18n.text(Key::ProjectFiles)).unwrap().bounds();
        let shortcut = ui.find(binding.compact_label()).unwrap().bounds();
        assert!(label.x < shortcut.x && shortcut.x + shortcut.width < 900.);
        ui.click(iced::widget::Id::new(INPUT_ID)).unwrap();
        ui.tap_key(keyboard::key::Named::Enter);
        assert_eq!(
            ui.into_messages()
                .filter(|m| matches!(m, Message::SearchEverywhere(Event::Selected)))
                .count(),
            1
        );
    }
}

#[test]
fn resize_shortcut_stays_local_to_the_selected_action_and_supports_repetition() {
    use crate::app::{panel_size::Target, search_everywhere::WorkspaceAction};
    use keyboard::key::{Code, Named};
    let mut app = app();
    let dialog = app.search_everywhere.dialog.as_mut().unwrap();
    dialog.scope = Scope::Actions;
    dialog.rows = vec![
        Row::Workspace(WorkspaceAction::Resize(Target::Spaces, true)),
        Row::Workspace(WorkspaceAction::Settings),
    ];
    for (selection, expected) in [(0, Event::RepeatResize), (1, Event::Selected)] {
        app.search_everywhere.dialog.as_mut().unwrap().selection = selection;
        let mut ui = iced_test::simulator(overlay(&app, iced::widget::space().into()));
        let mut shift_enter = key_press(Named::Enter, Code::Enter);
        if let iced::Event::Keyboard(keyboard::Event::KeyPressed { modifiers, .. }) =
            &mut shift_enter
        {
            *modifiers = keyboard::Modifiers::SHIFT;
        }
        ui.simulate([
            shift_enter,
            key_press(Named::PageDown, Code::PageDown),
            key_press(Named::PageUp, Code::PageUp),
        ]);
        let events = ui
            .into_messages()
            .filter_map(|m| {
                if let Message::SearchEverywhere(e) = m {
                    Some(e)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(events, [expected, Event::Page(true), Event::Page(false)]);
    }
}

#[test]
fn action_search_without_a_project_handles_list_keys_and_keeps_text_navigation() {
    use keyboard::key::{Code, Named};
    for (query, expected) in [
        (
            "",
            vec![
                Event::Boundary(true),
                Event::Boundary(false),
                Event::Moved(true),
            ],
        ),
        ("text", vec![Event::Moved(true)]),
    ] {
        let mut app = app();
        app.workspace.spaces.clear();
        let dialog = app.search_everywhere.dialog.as_mut().unwrap();
        dialog.scope = Scope::Actions;
        dialog.query = query.to_owned();
        let view = overlay(
            &app,
            container(button("Base"))
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        );
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (900., 700.), view);
        ui.click(iced::widget::Id::new(INPUT_ID)).unwrap();
        ui.simulate([
            key_press(Named::End, Code::End),
            key_press(Named::Home, Code::Home),
            key_press(Named::ArrowDown, Code::ArrowDown),
        ]);
        let events = ui
            .into_messages()
            .filter_map(|message| match message {
                Message::SearchEverywhere(event) => Some(event),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(events, expected);
    }
}
