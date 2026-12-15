use super::*;
use crate::i18n::{I18n, Language};
use iced::keyboard::{Key as KeyboardKey, Modifiers, key};
use std::rc::Rc;

#[test]
fn deployment_shortcuts_use_physical_keys_for_russian_layouts() {
    for (letter, code, compare) in [("С", key::Code::KeyC, true), ("Ф", key::Code::KeyA, false)] {
        let message = key_message(
            &KeyboardKey::Character(letter.into()),
            key::Physical::Code(code),
            Modifiers::COMMAND | Modifiers::SHIFT,
            &crate::domain::shortcuts::Shortcuts::default(),
        );
        assert!(
            matches!(message, Some(Message::Module(crate::app::modules::Event::Deployment(crate::modules::deployment::Event::CurrentFile(value)))) if value == compare)
        );
    }
}

fn press(id: window::Id, name: &str, code: key::Code, modifiers: Modifiers) -> Event {
    Event::Key(
        id,
        keyboard::Event::KeyPressed {
            key: KeyboardKey::Character(name.into()),
            modified_key: KeyboardKey::Character(name.into()),
            physical_key: key::Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            repeat: false,
            text: None,
        },
        Status::Ignored,
    )
}

#[test]
fn recording_skips_the_button_key_and_accepts_modified_space() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    for (name, code) in [
        (key::Named::Enter, key::Code::Enter),
        (key::Named::Space, key::Code::Space),
    ] {
        let _ = app.update_shortcuts(Event::Record(Command::CompleteSymbol));
        let _ = app.update_shortcuts(Event::Key(
            id,
            keyboard::Event::KeyPressed {
                key: KeyboardKey::Named(name),
                modified_key: KeyboardKey::Named(name),
                physical_key: key::Physical::Code(code),
                location: keyboard::Location::Standard,
                modifiers: Modifiers::NONE,
                repeat: false,
                text: None,
            },
            Status::Captured,
        ));
        assert_eq!(app.shortcuts.recording, Some(Command::CompleteSymbol));
        assert!(app.shortcuts.error.is_none());
        let _ = app.update_shortcuts(press(id, " ", key::Code::Space, Modifiers::CTRL));
        assert!(app.shortcuts.recording.is_none());
    }
}

#[test]
fn recording_rejects_conflicts_then_applies_new_binding_without_executing_it() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    let original = app
        .workspace
        .preferences
        .shortcuts
        .binding(Command::CloseTab);
    let _ = app.update_shortcuts(Event::Record(Command::CloseTab));
    let _ = app.update_shortcuts(press(id, "c", key::Code::KeyC, Modifiers::COMMAND));
    assert_eq!(app.shortcuts.error, Some(Key::ShortcutConflict));
    assert_eq!(app.shortcuts.owner, Some(Command::Copy));
    assert_eq!(app.shortcuts.recording, Some(Command::CloseTab));
    assert_eq!(
        app.workspace
            .preferences
            .shortcuts
            .binding(Command::CloseTab),
        original
    );
    let _ = app.update_shortcuts(press(id, "k", key::Code::KeyK, Modifiers::COMMAND));
    assert!(app.shortcuts.recording.is_none());
    assert_eq!(
        app.workspace
            .preferences
            .shortcuts
            .binding(Command::CloseTab)
            .key,
        "K"
    );
    assert!(app.windows.settings.is_some());
}

#[test]
fn recording_checks_physical_editing_keys_and_native_close_only_cancels_the_recorder() {
    for (locale, undo, cut, paste) in [
        (Language::English, "z", "x", "v"),
        (Language::Russian, "я", "ч", "м"),
        (Language::Spanish, "z", "x", "v"),
    ] {
        let mut app = App::new(Rc::new(I18n::new(locale)));
        let id = window::Id::unique();
        app.windows.settings = Some(id);
        app.settings_tab = SettingsTab::Shortcuts;
        let _ = app.update_shortcuts(Event::Record(Command::Copy));
        for (name, code, modifiers) in [
            (undo, key::Code::KeyZ, Modifiers::COMMAND),
            (undo, key::Code::KeyZ, Modifiers::COMMAND | Modifiers::SHIFT),
            (cut, key::Code::KeyX, Modifiers::COMMAND),
            (paste, key::Code::KeyV, Modifiers::COMMAND),
        ] {
            let _ = app.update_shortcuts(press(id, name, code, modifiers));
            assert_eq!(app.shortcuts.error, Some(Key::ShortcutConflict));
            assert_eq!(app.shortcuts.owner, None);
            assert_eq!(app.shortcuts.recording, Some(Command::Copy));
        }
        let _ = app.update(Message::Window(super::super::windows::Event::Close(id)));
        assert_eq!(app.shortcuts.recording, None);
        assert_eq!(app.windows.settings, Some(id));
        assert_eq!(
            app.workspace.preferences.shortcuts.binding(Command::Copy),
            Command::Copy.default_binding()
        );
    }
}

#[test]
fn pending_editor_decision_owns_keys_above_the_recorder_and_escape_only_cancels_one_layer() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update_shortcuts(Event::Record(Command::GoToLine));
    app.editor.pending = Some(Box::new(Message::CloseActiveTab));
    let _ = app.update_shortcuts(press(id, "k", key::Code::KeyK, Modifiers::COMMAND));
    assert_eq!(app.shortcuts.recording, Some(Command::GoToLine));
    assert_eq!(
        app.workspace
            .preferences
            .shortcuts
            .binding(Command::GoToLine),
        Command::GoToLine.default_binding()
    );
    let _ = app.update(Message::Window(super::super::windows::Event::Close(id)));
    assert!(app.editor.pending.is_none());
    let _ = app.update_shortcuts(escape(id, Status::Captured));
    assert_eq!(app.shortcuts.recording, Some(Command::GoToLine));
    let mut ui =
        iced_test::Simulator::with_size(Default::default(), (1024., 680.), app.view_window(id));
    ui.tap_key(key::Named::Escape);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(), [Message::Shortcut(Event::Cancel)]),
        "{messages:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert!(app.shortcuts.recording.is_none());
    assert_eq!(app.windows.settings, Some(id));
}

#[test]
fn configured_close_key_dismisses_the_active_connections_dialog_only() {
    let mut app = App::new(Rc::new(I18n::new(Language::Russian)));
    let connections = window::Id::unique();
    app.windows.connections = Some(connections);
    app.windows.settings = Some(window::Id::unique());
    app.modules.deployment.key_dialog = true;
    assert!(!app.can_select_settings_tab(SettingsTab::Connections));
    assert!(app.can_select_settings_tab(SettingsTab::General));
    let mut binding = Command::CloseTab.default_binding();
    binding.key = "K".into();
    app.workspace
        .preferences
        .shortcuts
        .assign(Command::CloseTab, binding)
        .unwrap();
    let _ = app.update_shortcuts(press(connections, "ц", key::Code::KeyW, Modifiers::COMMAND));
    assert!(app.modules.deployment.key_dialog);
    let _ = app.update_shortcuts(press(connections, "л", key::Code::KeyK, Modifiers::COMMAND));
    assert!(!app.modules.deployment.key_dialog);
    assert_eq!(app.windows.connections, Some(connections));
}

#[test]
fn opening_a_deployment_window_preserves_an_unfinished_settings_recording() {
    let mut app = App::new(Rc::new(I18n::new(Language::Spanish)));
    let _ = app.open_settings();
    let settings = app.windows.settings.unwrap();
    let _ = app.update(Message::SelectSettingsTab(SettingsTab::Shortcuts));
    let _ = app.update_shortcuts(Event::Record(Command::CloseTab));
    let _ = app.update_shortcuts(press(settings, "c", key::Code::KeyC, Modifiers::COMMAND));
    assert_eq!(app.shortcuts.owner, Some(Command::Copy));
    assert!(!app.can_select_settings_tab(SettingsTab::General));
    let _ = app.update(Message::SelectSettingsTab(SettingsTab::General));
    assert_eq!(app.shortcuts.recording, Some(Command::CloseTab));
    for tab in [SettingsTab::Connections, SettingsTab::Deployment] {
        assert!(app.can_select_settings_tab(tab));
        let _ = app.update(Message::SelectSettingsTab(tab));
        assert_eq!(app.windows.settings, Some(settings));
        assert_eq!(app.settings_tab, SettingsTab::Shortcuts);
        assert_eq!(app.shortcuts.recording, Some(Command::CloseTab));
        assert_eq!(app.shortcuts.owner, Some(Command::Copy));
    }
    assert!(app.windows.connections.is_some() && app.windows.deployment.is_some());
}

#[test]
fn recording_ignores_other_windows_and_cancels_without_changes() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update_shortcuts(Event::Record(Command::GoToLine));
    let _ = app.update_shortcuts(press(
        window::Id::unique(),
        "k",
        key::Code::KeyK,
        Modifiers::COMMAND,
    ));
    assert_eq!(app.shortcuts.recording, Some(Command::GoToLine));
    let _ = app.update_shortcuts(press(id, "k", key::Code::KeyK, Modifiers::NONE));
    assert_eq!(app.shortcuts.error, Some(Key::ShortcutInvalid));
    let _ = app.update_shortcuts(Event::Cancel);
    assert!(app.shortcuts.recording.is_none());
    assert_eq!(
        app.workspace
            .preferences
            .shortcuts
            .binding(Command::GoToLine),
        Command::GoToLine.default_binding()
    );
}

#[test]
fn reassignment_changes_runtime_dispatch_and_releases_previous_combination() {
    let mut bindings = crate::domain::shortcuts::Shortcuts::default();
    let mut custom = Command::CloseTab.default_binding();
    custom.key = "K".into();
    bindings.assign(Command::CloseTab, custom).unwrap();
    assert!(
        key_message(
            &KeyboardKey::Character("w".into()),
            key::Physical::Code(key::Code::KeyW),
            Modifiers::COMMAND,
            &bindings
        )
        .is_none()
    );
    assert!(matches!(
        key_message(
            &KeyboardKey::Character("л".into()),
            key::Physical::Code(key::Code::KeyK),
            Modifiers::COMMAND,
            &bindings
        ),
        Some(Message::CloseActiveTab)
    ));
}

#[test]
fn shortcut_recording_dialog_keeps_the_settings_layout_and_displays_errors() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let settings = window::Id::unique();
        app.windows.settings = Some(settings);
        app.settings_tab = SettingsTab::Shortcuts;
        let label = app
            .workspace
            .preferences
            .shortcuts
            .binding(Command::GoToLine)
            .label();
        let size = (1080., 900.);
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            size,
            app.view_window(settings),
        );
        let nav = iced::widget::Id::new("settings-navigation");
        let nav_bounds = ui.find(nav.clone()).unwrap().bounds();
        let control = iced::widget::Id::new("shortcut-GoToLine");
        let control_bounds = ui.find(control.clone()).unwrap().bounds();
        ui.click(label).unwrap();
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            messages.iter().any(|message| matches!(
                message,
                Message::Shortcut(Event::Record(Command::GoToLine))
            ))
        );
        for message in messages {
            let _ = app.update(message);
        }
        app.shortcuts.error = Some(Key::ShortcutConflict);
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            size,
            app.view_window(settings),
        );
        assert_eq!(ui.find(nav).unwrap().bounds(), nav_bounds);
        assert_eq!(ui.find(control).unwrap().bounds(), control_bounds);
        let frame = ui
            .find(iced::widget::Id::new("settings-window-frame"))
            .unwrap()
            .bounds();
        let dialog = ui
            .find(iced::widget::Id::new("shortcut-recording-dialog"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!((dialog.center_x() - frame.center_x()).abs() < 1.);
        assert!((dialog.center_y() - frame.center_y()).abs() < 1.);
        for key in [
            Key::ShortcutRecording,
            Key::ShortcutInstructions,
            Key::ShortcutConflict,
            Key::Cancel,
        ] {
            assert!(
                ui.find(app.i18n.text(key))
                    .unwrap()
                    .visible_bounds()
                    .is_some()
            );
        }
        ui.click(iced::widget::Id::new("settings-tab-general"))
            .unwrap();
        ui.click(iced::widget::Id::new("shortcut-recording-cancel"))
            .unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [Message::Shortcut(Event::Cancel)]
        ));
    }
}

fn escape(id: window::Id, status: Status) -> Event {
    Event::Key(
        id,
        keyboard::Event::KeyPressed {
            key: KeyboardKey::Named(key::Named::Escape),
            modified_key: KeyboardKey::Named(key::Named::Escape),
            physical_key: key::Physical::Code(key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::NONE,
            repeat: false,
            text: None,
        },
        status,
    )
}

#[tokio::test]
async fn escape_closes_only_the_focused_secondary_window() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task, window::Action as WindowAction};
    for deployment in [false, true] {
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        let main = window::Id::unique();
        let settings = window::Id::unique();
        let server = window::Id::unique();
        app.window_id = Some(main);
        app.windows.settings = Some(settings);
        app.windows.deployment = Some(server);
        let focused = if deployment { server } else { settings };
        let tabs = app.tabs.files.len();
        let action = app.update_shortcuts(escape(focused, Status::Ignored));
        let actions = task::into_stream(action).unwrap().collect::<Vec<_>>().await;
        assert_eq!(actions.len(), 1);
        assert!(matches!(actions[0], Action::Window(WindowAction::Close(id)) if id == focused));
        assert_eq!(app.tabs.files.len(), tabs);
        assert_eq!(app.window_id, Some(main));
        let _ = app.update(Message::Window(super::super::windows::Event::Closed(
            focused,
        )));
        assert_eq!(
            app.windows.settings,
            if deployment { Some(settings) } else { None }
        );
        assert_eq!(
            app.windows.deployment,
            if deployment { None } else { Some(server) }
        );
    }
}

#[tokio::test]
async fn escape_dismisses_nested_dialogs_and_shortcut_recording_before_closing_windows() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let settings = window::Id::unique();
    let connections = window::Id::unique();
    app.windows.settings = Some(settings);
    app.windows.connections = Some(connections);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update_shortcuts(Event::Record(Command::DebugOut));
    let restore = app.update_shortcuts(escape(settings, Status::Ignored));
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut ui = UserInterface::build(
        app.view_window(settings),
        iced::Size::new(1080., 720.),
        user_interface::Cache::default(),
        &mut renderer,
    );
    let mut actions = task::into_stream(restore).unwrap();
    let Some(Action::Widget(mut op)) = actions.next().await else {
        panic!("Expected focus restoration")
    };
    ui.operate(&renderer, op.as_mut());
    let operation::Outcome::Chain(mut reveal) = op.finish() else {
        panic!("Expected scroll to shortcut")
    };
    ui.operate(&renderer, reveal.as_mut());
    let mut focused = operation::focusable::find_focused();
    ui.operate(&renderer, &mut operation::black_box(&mut focused));
    assert!(
        matches!(focused.finish(),operation::Outcome::Some(id) if id==iced::widget::Id::new("record-DebugOut"))
    );
    drop(reveal);
    drop(op);
    assert!(actions.next().await.is_none());
    drop(ui);
    assert!(app.shortcuts.recording.is_none());
    assert_eq!(app.windows.settings, Some(settings));
    let _ = app.update(super::super::modules::deployment_message(
        crate::modules::deployment::Event::NewKey,
    ));
    assert_eq!(
        app.update_shortcuts(escape(connections, Status::Ignored))
            .units(),
        0
    );
    assert!(!app.modules.deployment.has_dialog());
    assert_eq!(app.windows.connections, Some(connections));
    assert_eq!(
        app.update_shortcuts(escape(settings, Status::Captured))
            .units(),
        0
    );
    assert_eq!(app.windows.settings, Some(settings));
}

fn workspace_app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.spaces = vec![crate::domain::workspace::Space {
        name: "Work".into(),
        collapsed: false,
        projects: vec![crate::domain::workspace::Project {
            name: "Alpha".into(),
            directory: std::path::PathBuf::from("/tmp/alpha"),
            pinned: false,
            all_projects_order: None,
        }],
        archived_projects: Vec::new(),
        deployments: Vec::new(),
    }];
    app.workspace.select_project(0, 0);
    app
}

fn shift(id: window::Id) -> Event {
    Event::Key(
        id,
        keyboard::Event::KeyPressed {
            key: KeyboardKey::Named(key::Named::Shift),
            modified_key: KeyboardKey::Named(key::Named::Shift),
            physical_key: key::Physical::Code(key::Code::ShiftLeft),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::SHIFT,
            repeat: false,
            text: None,
        },
        Status::Ignored,
    )
}

#[test]
fn pressing_shift_twice_within_the_window_opens_search_everywhere() {
    let mut app = workspace_app();
    let id = window::Id::unique();
    app.window_id = Some(id);
    let _ = app.update_shortcuts(shift(id));
    let _ = app.update_shortcuts(shift(id));
    assert!(app.search_everywhere.dialog.is_some());
    assert_eq!(
        app.search_everywhere
            .dialog
            .as_ref()
            .map(|dialog| dialog.scope),
        Some(crate::app::search_everywhere::Scope::All)
    );
}

#[test]
fn spaced_or_interrupted_shift_presses_do_not_open_search_everywhere() {
    let mut app = workspace_app();
    let id = window::Id::unique();
    app.window_id = Some(id);

    let _ = app.update_shortcuts(shift(id));
    std::thread::sleep(std::time::Duration::from_millis(350));
    let _ = app.update_shortcuts(shift(id));
    assert!(app.search_everywhere.dialog.is_none());

    app.shortcuts.last_shift = None;
    let _ = app.update_shortcuts(shift(id));
    let _ = app.update_shortcuts(press(id, "a", key::Code::KeyA, Modifiers::NONE));
    let _ = app.update_shortcuts(shift(id));
    assert!(app.search_everywhere.dialog.is_none());

    app.shortcuts.last_shift = None;
    let _ = app.update_shortcuts(shift(id));
    let mut select = press(id, "ArrowRight", key::Code::ArrowRight, Modifiers::SHIFT);
    if let Event::Key(_, _, status) = &mut select {
        *status = Status::Captured;
    }
    let _ = app.update_shortcuts(select);
    let _ = app.update_shortcuts(shift(id));
    assert!(app.search_everywhere.dialog.is_none());

    app.shortcuts.last_shift = None;
    let settings = window::Id::unique();
    app.windows.settings = Some(settings);
    let _ = app.update_shortcuts(shift(settings));
    let _ = app.update_shortcuts(shift(settings));
    assert!(app.search_everywhere.dialog.is_none());
}

#[test]
fn file_and_project_search_route_separately_on_russian_layout() {
    for (modifiers, project) in [
        (Modifiers::COMMAND, false),
        (Modifiers::COMMAND | Modifiers::SHIFT, true),
    ] {
        assert!(
            matches!(key_message(&KeyboardKey::Character("а".into()),key::Physical::Code(key::Code::KeyF),modifiers,&crate::domain::shortcuts::Shortcuts::default()),Some(Message::TextSearch(crate::app::text_search::Event::Open(value))) if value == project)
        );
    }
}

#[test]
fn zoom_is_global_even_when_a_text_widget_captures_the_key() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let id = window::Id::unique();
    app.window_id = Some(id);
    let mut event = press(
        id,
        "+",
        key::Code::Equal,
        Modifiers::COMMAND | Modifiers::SHIFT,
    );
    if let Event::Key(_, _, status) = &mut event {
        *status = Status::Captured;
    }
    let _ = app.update_shortcuts(event);
    assert_eq!(app.workspace.preferences.window_zoom, 110);
    let _ = app.update_shortcuts(press(id, "0", key::Code::Digit0, Modifiers::COMMAND));
    assert_eq!(app.workspace.preferences.window_zoom, 100);
}

#[test]
fn recent_and_navigation_keys_dispatch_on_physical_keys() {
    use search_everywhere::Scope;
    for (code, shift, scope) in [
        (key::Code::KeyE, false, Scope::Recent),
        (key::Code::KeyE, true, Scope::Locations(false)),
        (key::Code::ArrowUp, false, Scope::Navigation(None)),
        (
            if cfg!(target_os = "macos") {
                key::Code::KeyO
            } else {
                key::Code::KeyN
            },
            true,
            Scope::Files,
        ),
    ] {
        let modifiers = Modifiers::COMMAND
            | if shift {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            };
        let message = key_message(
            &KeyboardKey::Character("у".into()),
            key::Physical::Code(code),
            modifiers,
            &Default::default(),
        );
        assert!(
            matches!(message,Some(Message::SearchEverywhere(search_everywhere::Event::Open(value))) if scope==value)
        );
    }
}

#[test]
fn debugger_keys_route_steps_and_respect_saved_assignments() {
    use crate::app::editor::{self, debugger};
    use crate::domain::{debugger::Movement, shortcuts::Shortcuts};
    for (cmd, name, code, mods) in [
        (
            Command::DebugContinue,
            key::Named::F9,
            key::Code::F9,
            Modifiers::empty(),
        ),
        (
            Command::DebugNext,
            key::Named::F8,
            key::Code::F8,
            Modifiers::empty(),
        ),
        (
            Command::DebugInto,
            key::Named::F9,
            key::Code::F9,
            Modifiers::SHIFT,
        ),
        (
            Command::DebugOut,
            key::Named::F8,
            key::Code::F8,
            Modifiers::SHIFT,
        ),
    ] {
        let press = |bindings: &Shortcuts| {
            key_message(
                &KeyboardKey::Named(name),
                key::Physical::Code(code),
                mods,
                bindings,
            )
        };
        let Some(Message::Editor(editor::Event::Debugger(debugger::Event::Move(step)))) =
            press(&Shortcuts::default())
        else {
            panic!("Missing {cmd:?}")
        };
        assert!(matches!(
            (cmd, step),
            (Command::DebugContinue, Movement::Continue)
                | (Command::DebugNext, Movement::Next)
                | (Command::DebugInto, Movement::Into)
                | (Command::DebugOut, Movement::Out)
        ));
        let mut saved: Shortcuts =
            serde_json::from_value(serde_json::json!({"SaveFile":cmd.default_binding()})).unwrap();
        saved.normalize();
        assert!(saved.conflict(cmd));
        assert!(matches!(
            press(&saved),
            Some(Message::Editor(editor::Event::Save))
        ));
    }
}

#[test]
fn problem_shortcuts_preserve_saved_function_keys() {
    use crate::domain::shortcuts::Shortcuts;
    let press = |bindings: &Shortcuts, mods| {
        key_message(
            &KeyboardKey::Named(key::Named::F2),
            key::Physical::Code(key::Code::F2),
            mods,
            bindings,
        )
    };
    for (command, mods, forward) in [
        (Command::NextProblem, Modifiers::empty(), true),
        (Command::PreviousProblem, Modifiers::SHIFT, false),
    ] {
        assert!(matches!(press(&Shortcuts::default(), mods),
            Some(Message::Editor(crate::app::editor::Event::StepProblem(value))) if value == forward));
        let mut saved: Shortcuts =
            serde_json::from_value(serde_json::json!({"SaveFile":command.default_binding()}))
                .unwrap();
        saved.normalize();
        assert!(saved.conflict(command));
        assert!(matches!(
            press(&saved, mods),
            Some(Message::Editor(crate::app::editor::Event::Save))
        ));
    }
}

#[test]
fn editor_shortcuts_stay_local_and_preserve_existing_assignments() {
    use crate::domain::shortcuts::Shortcuts;
    for (command, named, code, modifiers) in [
        (
            Command::CompleteSymbol,
            key::Named::Space,
            key::Code::Space,
            Modifiers::CTRL,
        ),
        (
            Command::RenameSymbol,
            key::Named::F2,
            key::Code::F2,
            Modifiers::COMMAND,
        ),
        (
            Command::FindUsages,
            key::Named::F7,
            key::Code::F7,
            Modifiers::ALT,
        ),
    ] {
        let key = KeyboardKey::Named(named);
        let physical = key::Physical::Code(code);
        let binding = shortcuts::binding(&key, physical, modifiers).unwrap();
        assert_eq!(command.default_binding(), binding);
        assert!(key_message(&key, physical, modifiers, &Shortcuts::default()).is_none());
        let mut saved: Shortcuts =
            serde_json::from_value(serde_json::json!({"SaveFile": binding})).unwrap();
        saved.normalize();
        assert!(saved.conflict(command));
        assert_eq!(saved.owner(command, &binding), Some(Command::SaveFile));
        assert!(matches!(
            key_message(&key, physical, modifiers, &saved),
            Some(Message::Editor(crate::app::editor::Event::Save))
        ));
        assert_eq!(
            saved.assign(command, binding.clone()),
            Err(Rejection::Conflict)
        );
        saved
            .assign(Command::SaveFile, Command::SaveFile.default_binding())
            .unwrap();
        assert!(!saved.conflict(command));
        assert_eq!(saved.binding(command), binding);
    }
}

#[test]
fn recording_completion_rejects_plain_space_and_preserves_problem_shortcuts() {
    let mut app = workspace_app();
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update_shortcuts(Event::Record(Command::CompleteSymbol));
    for modifiers in [Modifiers::NONE, Modifiers::SHIFT, Modifiers::ALT] {
        let _ = app.update_shortcuts(press(id, " ", key::Code::Space, modifiers));
        assert_eq!(app.shortcuts.error, Some(Key::ShortcutInvalid));
        assert_eq!(app.shortcuts.recording, Some(Command::CompleteSymbol));
    }
    let _ = app.update_shortcuts(press(id, "F2", key::Code::F2, Modifiers::NONE));
    assert_eq!(app.shortcuts.error, Some(Key::ShortcutConflict));
    assert_eq!(app.shortcuts.owner, Some(Command::NextProblem));
    let _ = app.update_shortcuts(press(id, "F2", key::Code::F2, Modifiers::COMMAND));
    assert_eq!(app.shortcuts.owner, Some(Command::RenameSymbol));
    let _ = app.update_shortcuts(press(
        id,
        " ",
        key::Code::Space,
        Modifiers::CTRL | Modifiers::SHIFT,
    ));
    assert!(app.shortcuts.recording.is_none());
    let binding = app
        .workspace
        .preferences
        .shortcuts
        .binding(Command::CompleteSymbol);
    assert!(binding.control && binding.shift && binding.key == "Space");
}

#[test]
fn editor_actions_use_localized_settings_titles_and_require_a_supported_buffer() {
    use crate::{
        app::search_everywhere::{Event as Search, Row, Scope},
        ui::code::Document,
    };
    let commands = [
        Command::CompleteSymbol,
        Command::RenameSymbol,
        Command::FindUsages,
    ];
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = workspace_app();
        app.loaded = true;
        app.i18n = Rc::new(I18n::new(language));
        let settings = window::Id::unique();
        app.windows.settings = Some(settings);
        app.settings_tab = SettingsTab::Shortcuts;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (1080., 900.),
            app.view_window(settings),
        );
        for command in commands {
            ui.find(iced::widget::Id::from(format!("shortcut-{command:?}")))
                .unwrap();
            ui.find(app.i18n.text(title(command))).unwrap();
        }
        drop(ui);
        for (name, text, expected) in [
            ("sample.txt", "sample", [false, false, false]),
            ("empty.rs", "", [true, false, false]),
            ("sample.rs", "sample", [true, true, true]),
        ] {
            let _ = app.open_file(app.workspace.directory().unwrap().join(name));
            let _ = app.finish_preview(
                app.preview().id,
                Ok(Document::new(text.into(), name.rsplit_once('.').unwrap().1)),
            );
            let _ = app.update_search_everywhere(Search::Open(Scope::Actions));
            for (command, available) in commands.into_iter().zip(expected) {
                let _ =
                    app.update_search_everywhere(Search::Changed(app.i18n.text(title(command))));
                let dialog = app.search_everywhere.dialog.as_ref().unwrap();
                assert_eq!(
                    dialog.rows.contains(&Row::Command(command)),
                    available,
                    "{command:?} in {name}"
                );
            }
            let _ = app.update_search_everywhere(Search::Cancel);
        }
    }
}

#[test]
fn find_action_uses_physical_p_and_respects_an_existing_binding() {
    let mut shortcuts = crate::domain::shortcuts::Shortcuts::default();
    let press = |bindings: &crate::domain::shortcuts::Shortcuts| {
        key_message(
            &KeyboardKey::Character("З".into()),
            key::Physical::Code(key::Code::KeyP),
            Modifiers::COMMAND | Modifiers::SHIFT,
            bindings,
        )
    };
    assert!(matches!(
        press(&shortcuts),
        Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Actions
        )))
    ));
    shortcuts = serde_json::from_value(
        serde_json::json!({"GoToFile":Command::FindAction.default_binding()}),
    )
    .unwrap();
    shortcuts.normalize();
    assert!(shortcuts.conflict(Command::FindAction));
    assert!(matches!(
        press(&shortcuts),
        Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Files
        )))
    ));
}

#[test]
fn unavailable_panel_shortcut_preserves_pending_panel_preferences() {
    let mut app = workspace_app();
    let before = (
        app.workspace.preferences.show_pipelines,
        app.workspace.preferences.show_git,
    );
    let _ = app.update(command_message(Command::Pipelines).unwrap());
    assert_eq!(
        before,
        (
            app.workspace.preferences.show_pipelines,
            app.workspace.preferences.show_git
        )
    );
}

#[test]
fn backspace_restores_the_default_during_recording() {
    let mut app = workspace_app();
    let id = window::Id::unique();
    app.windows.settings = Some(id);
    app.settings_tab = SettingsTab::Shortcuts;
    let _ = app.update_shortcuts(Event::Record(Command::Git));
    let _ = app.update_shortcuts(press(id, "k", key::Code::KeyK, Modifiers::COMMAND));
    assert_ne!(
        app.workspace.preferences.shortcuts.binding(Command::Git),
        Command::Git.default_binding()
    );
    let _ = app.update_shortcuts(Event::Record(Command::Git));
    let mut backspace = press(id, "", key::Code::Backspace, Modifiers::NONE);
    if let Event::Key(_, keyboard::Event::KeyPressed { key, .. }, _) = &mut backspace {
        *key = KeyboardKey::Named(key::Named::Backspace);
    }
    let _ = app.update_shortcuts(backspace);
    assert!(app.shortcuts.recording.is_none());
    assert_eq!(
        app.workspace.preferences.shortcuts.binding(Command::Git),
        Command::Git.default_binding()
    );
}

#[test]
fn keyboard_match_and_replace_defaults_follow_physical_keys_on_each_platform() {
    use super::super::text_search::Event as Search;
    let defaults = crate::domain::shortcuts::Shortcuts::default();
    let (letter, code, mods) = if cfg!(target_os = "macos") {
        ("а", key::Code::KeyF, Modifiers::COMMAND | Modifiers::ALT)
    } else {
        ("р", key::Code::KeyH, Modifiers::CTRL)
    };
    assert!(matches!(
        key_message(
            &KeyboardKey::Character(letter.into()),
            key::Physical::Code(code),
            mods,
            &defaults
        ),
        Some(Message::TextSearch(Search::OpenReplace))
    ));
    let (key, code, mods) = if cfg!(target_os = "macos") {
        (
            KeyboardKey::Character("п".into()),
            key::Code::KeyG,
            Modifiers::COMMAND,
        )
    } else {
        (
            KeyboardKey::Named(key::Named::F3),
            key::Code::F3,
            Modifiers::empty(),
        )
    };
    for (shift, forward) in [(Modifiers::empty(), true), (Modifiers::SHIFT, false)] {
        assert!(
            matches!(key_message(&key,key::Physical::Code(code),mods|shift,&defaults),Some(Message::TextSearch(Search::Step(direction))) if direction==forward)
        );
    }
}

#[test]
fn notification_history_honors_existing_digit_bindings_and_blocks_background_commands() {
    let mut app = App::new(Rc::new(I18n::new(Language::Russian)));
    let id = window::Id::unique();
    app.window_id = Some(id);
    app.loaded = true;
    let _ = app.update_shortcuts(press(
        id,
        "*",
        key::Code::Digit8,
        Modifiers::COMMAND | Modifiers::SHIFT,
    ));
    assert!(app.notifications.open);
    let _ = app.update_shortcuts(press(
        id,
        "з",
        key::Code::KeyP,
        Modifiers::COMMAND | Modifiers::SHIFT,
    ));
    assert!(app.search_everywhere.dialog.is_none());
    assert!(app.notifications.open);
    let saved = serde_json::from_value::<crate::domain::shortcuts::Shortcuts>(
        serde_json::json!({"GoToFile":Command::NotificationHistory.default_binding()}),
    )
    .unwrap();
    assert!(saved.conflict(Command::NotificationHistory));
    assert!(matches!(
        key_message(
            &KeyboardKey::Character("*".into()),
            key::Physical::Code(key::Code::Digit8),
            Modifiers::COMMAND | Modifiers::SHIFT,
            &saved
        ),
        Some(Message::SearchEverywhere(_))
    ));
}

#[test]
fn commit_tools_follow_the_visible_panel_and_respect_saved_bindings() {
    use crate::{
        app::commit::{Event as Commit, Panel},
        domain::workspace::FilePanel,
    };
    let mut app = workspace_app();
    app.file_panel_visible = true;
    app.file_panel = FilePanel::Project;
    assert!(app.commit_tool(Command::CommitGroup).is_none());
    app.file_panel = FilePanel::Changes;
    assert!(app.commit_tool(Command::CommitRollback).is_none());
    app.changes.commit.selected.insert("file".into());
    assert!(matches!(
        app.commit_tool(Command::CommitRollback),
        Some(Commit::Panel(Panel::Rollback))
    ));
    for (code, letter, command) in [
        (key::Code::KeyG, "п", Command::CommitGroup),
        (key::Code::KeyK, "л", Command::CommitSettings),
        (key::Code::KeyM, "ь", Command::CommitAmend),
        (key::Code::KeyY, "н", Command::CommitHistory),
        (key::Code::KeyZ, "я", Command::CommitRollback),
    ] {
        let key = KeyboardKey::Character(letter.into());
        let modifiers = Modifiers::CTRL | Modifiers::ALT;
        let physical = key::Physical::Code(code);
        let mut shortcuts = crate::domain::shortcuts::Shortcuts::default();
        assert!(
            matches!(key_message(&key,physical,modifiers,&shortcuts),Some(Message::Shortcut(Event::Commit(action))) if action==command)
        );
        shortcuts =
            serde_json::from_value(serde_json::json!({"CloseTab":command.default_binding()}))
                .unwrap();
        shortcuts.normalize();
        assert!(shortcuts.conflict(command));
        assert!(matches!(
            key_message(&key, physical, modifiers, &shortcuts),
            Some(Message::CloseActiveTab)
        ));
    }
    app.changes.commit.pending = true;
    assert!(app.commit_tool(Command::CommitGroup).is_none());
}

#[test]
fn commit_editor_does_not_override_consumed_or_custom_keys() {
    let mut app = workspace_app();
    let id = window::Id::unique();
    app.window_id = Some(id);
    app.file_panel_visible = false;
    let open = press(id, "л", key::Code::KeyK, Modifiers::COMMAND);
    let mut captured = open.clone();
    if let Event::Key(_, _, status) = &mut captured {
        *status = Status::Captured;
    }
    let _ = app.update_shortcuts(captured);
    assert!(!app.file_panel_visible);
    let _ = app.update_shortcuts(open.clone());
    assert!(app.file_panel_visible);
    app.file_panel_visible = false;
    let shortcuts = &mut app.workspace.preferences.shortcuts;
    shortcuts
        .assign(Command::CloseTab, shortcuts.commit_editor().unwrap())
        .unwrap();
    assert!(shortcuts.commit_editor().is_none());
    let _ = app.update_shortcuts(open);
    assert!(!app.file_panel_visible);
}

#[test]
fn file_history_uses_the_physical_key_and_preserves_existing_assignments() {
    use crate::domain::shortcuts::Shortcuts;
    let resolve = |name: &str, bindings: &Shortcuts| {
        key_message(
            &KeyboardKey::Character(name.into()),
            key::Physical::Code(key::Code::KeyY),
            Modifiers::COMMAND | Modifiers::SHIFT,
            bindings,
        )
    };
    for letter in ["Y", "н", "y"] {
        assert!(matches!(
            resolve(letter, &Shortcuts::default()),
            Some(Message::Log(crate::modules::git::log::Action::History))
        ));
    }
    let mut saved: Shortcuts = serde_json::from_value(
        serde_json::json!({"CloseTab":Command::FileHistory.default_binding()}),
    )
    .unwrap();
    saved.normalize();
    assert!(saved.conflict(Command::FileHistory));
    assert!(matches!(
        resolve("н", &saved),
        Some(Message::CloseActiveTab)
    ));
}

#[test]
fn panel_navigation_yields_to_the_configured_window_close_key_only_in_its_scope() {
    use crate::domain::shortcuts::Binding;
    use crate::ui::{
        focus::{self, KeyboardButton},
        theme::iced,
    };
    use iced::keyboard::key::{Code, Named, Physical};
    for shift in [false, true] {
        let binding = Binding {
            key: "F6".into(),
            control: false,
            super_key: false,
            alt: false,
            shift,
        };
        let f6 = |reverse| keyboard::Event::KeyPressed {
            key: KeyboardKey::Named(Named::F6),
            modified_key: KeyboardKey::Named(Named::F6),
            physical_key: Physical::Code(Code::F6),
            location: keyboard::Location::Standard,
            modifiers: if reverse {
                Modifiers::SHIFT
            } else {
                Modifiers::NONE
            },
            repeat: false,
            text: None,
        };
        for command in [Command::CloseTab, Command::GoToFile] {
            let mut app = App::new(Rc::new(I18n::new(Language::English)));
            let id = window::Id::unique();
            app.windows.settings = Some(id);
            app.workspace
                .preferences
                .shortcuts
                .assign(command, binding.clone())
                .unwrap();
            let mut workspace = iced_test::Simulator::new(focus::panels(
                focus::strip(
                    iced::widget::button("button").keyboard_action("button", true),
                    true,
                ),
                &app.workspace.preferences.shortcuts,
            ));
            assert_eq!(
                workspace.simulate([
                    iced::Event::Keyboard(f6(shift)),
                    iced::Event::Keyboard(f6(!shift)),
                ]),
                [Status::Ignored, Status::Captured]
            );
            let mut settings = iced_test::Simulator::with_size(
                Default::default(),
                (1024., 680.),
                app.view_window(id),
            );
            let [status, other] = settings.simulate([
                iced::Event::Keyboard(f6(shift)),
                iced::Event::Keyboard(f6(!shift)),
            ])[..] else {
                unreachable!()
            };
            drop(settings);
            assert_eq!(other, Status::Captured);
            assert_eq!(status == Status::Ignored, command == Command::CloseTab);
            let task = app.update_shortcuts(Event::Key(id, f6(shift), status));
            assert_eq!(task.units() > 0, command == Command::CloseTab);
        }
    }
}

#[test]
fn alternate_layouts_keep_physical_navigation_bindings_and_release_old_shortcuts() {
    for (language, label) in [
        (Language::English, "["),
        (Language::Russian, "х"),
        (Language::Spanish, "`"),
    ] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let id = window::Id::unique();
        app.windows.settings = Some(id);
        app.settings_tab = SettingsTab::Shortcuts;
        let _ = app.update_shortcuts(Event::Record(Command::CloseTab));
        let _ = app.update_shortcuts(press(id, label, key::Code::BracketLeft, Modifiers::COMMAND));
        assert_eq!(app.shortcuts.owner, Some(Command::NavigateBack));
        let _ = app.update_shortcuts(press(id, label, key::Code::BracketLeft, Modifiers::ALT));
        assert!(app.shortcuts.recording.is_none());
        let mut bindings = app.workspace.preferences.shortcuts;
        bindings.normalize();
        assert!(matches!(
            key_message(
                &KeyboardKey::Character(label.into()),
                key::Physical::Code(key::Code::BracketLeft),
                Modifiers::ALT,
                &bindings,
            ),
            Some(Message::CloseActiveTab)
        ));
        assert!(
            key_message(
                &KeyboardKey::Character("w".into()),
                key::Physical::Code(key::Code::KeyW),
                Modifiers::COMMAND,
                &bindings,
            )
            .is_none()
        );
    }
}

#[test]
fn toolbar_focus_keeps_panel_navigation_and_older_custom_bindings() {
    let dispatch = |modifiers, bindings| {
        key_message(
            &KeyboardKey::Named(key::Named::F6),
            key::Physical::Code(key::Code::F6),
            modifiers,
            bindings,
        )
    };
    let defaults = crate::domain::shortcuts::Shortcuts::default();
    assert!(dispatch(Modifiers::NONE, &defaults).is_none());
    assert!(dispatch(Modifiers::SHIFT, &defaults).is_none());
    assert!(matches!(
        dispatch(Modifiers::COMMAND, &defaults),
        Some(Message::Toolbar(crate::app::toolbar::Event::Focus))
    ));
    let saved: crate::domain::shortcuts::Shortcuts = serde_json::from_value(
        serde_json::json!({"GoToFile":Command::FocusToolbar.default_binding()}),
    )
    .unwrap();
    assert!(saved.conflict(Command::FocusToolbar));
    assert!(matches!(
        dispatch(Modifiers::COMMAND, &saved),
        Some(Message::SearchEverywhere(search_everywhere::Event::Open(
            search_everywhere::Scope::Files
        )))
    ));
}
