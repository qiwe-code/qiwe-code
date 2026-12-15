use super::*;
use crate::i18n::{I18n, Language};
use iced::keyboard::{Modifiers, key::Named};
use std::rc::Rc;

fn app(language: Language) -> App {
    let mut app = App::new(Rc::new(I18n::new(language)));
    app.loaded = true;
    app.save_blocked = true;
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    app
}

fn press(named: Named, keys: Modifiers) -> iced::Event {
    let mut event = iced_test::simulator::press_key(named, None);
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. }) = &mut event {
        *modifiers = keys;
    }
    event
}

#[tokio::test]
async fn keyboard_moves_tools_and_restores_focus_after_hiding_the_current_button() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
        keyboard::key::Named::*,
        widget::Id,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app(language);
        app.workspace
            .preferences
            .hidden_toolbar_items
            .insert("changes".into());
        let project = Item::File(FilePanel::Project);
        let dependencies = Item::File(FilePanel::Dependencies);
        let mut cache = user_interface::Cache::default();
        let mut task = app.update(Message::Toolbar(Event::Focus));
        for (expected, keys) in [
            (
                project.button_id(),
                vec![press(ArrowDown, Modifiers::ALT | Modifiers::SHIFT)],
            ),
            (
                project.button_id(),
                vec![
                    press(ArrowUp, Modifiers::NONE),
                    press(F10, Modifiers::SHIFT),
                ],
            ),
            (
                dependencies.option_id(),
                vec![press(Space, Modifiers::NONE)],
            ),
            (
                dependencies.option_id(),
                vec![press(Escape, Modifiers::NONE)],
            ),
            (project.button_id(), vec![press(Enter, Modifiers::NONE)]),
        ] {
            let mut ui = UserInterface::build(
                app.view(),
                iced::Size::new(1080., 720.),
                cache,
                &mut renderer,
            );
            if let Some(mut stream) = task::into_stream(task) {
                while let Some(action) = stream.next().await {
                    if let Action::Widget(mut op) = action {
                        ui.operate(&renderer, op.as_mut());
                        while let operation::Outcome::Chain(mut next) = op.finish() {
                            ui.operate(&renderer, next.as_mut());
                            op = next;
                        }
                    }
                }
            }
            let mut focused = operation::focusable::find_focused();
            ui.operate(&renderer, &mut operation::black_box(&mut focused));
            assert!(
                matches!(focused.finish(), operation::Outcome::Some(id) if id==Id::from(expected.clone())),
                "{expected}"
            );
            let mut messages = Vec::new();
            ui.update(
                &keys,
                iced::mouse::Cursor::Unavailable,
                &mut renderer,
                &mut iced::advanced::clipboard::Null,
                &mut messages,
            );
            cache = ui.into_cache();
            let [message] = messages.as_slice() else {
                panic!("{messages:?}")
            };
            if matches!(
                keys.last(),
                Some(iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(Enter),
                    ..
                }))
            ) {
                assert!(matches!(
                    message,
                    Message::ToggleFilePanel(FilePanel::Project)
                ));
            }
            task = app.update(message.clone());
        }
        assert_eq!(
            app.workspace.preferences.file_panels[..3],
            [
                FilePanel::Dependencies,
                FilePanel::Changes,
                FilePanel::Project
            ]
        );
        assert!(!dependencies.visible(&app));
        assert!(app.toolbar_menu.is_none() && app.toolbar_origin.is_none());
    }
}

#[test]
fn keyboard_reaches_both_groups_and_respects_custom_reorder_bindings() {
    use crate::domain::shortcuts::{Binding, Command};
    use iced::{keyboard::key::Named::*, widget::Id};
    let mut app = app(Language::English);
    app.workspace
        .preferences
        .shortcuts
        .assign(
            Command::SaveFile,
            Binding {
                key: "ArrowUp".into(),
                alt: true,
                shift: true,
                control: false,
                super_key: false,
            },
        )
        .unwrap();
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 360.), app.view());
    ui.click(Id::new("file-panel-project")).unwrap();
    ui.tap_key(End);
    assert!(
        ui.find(Id::new("nav-git"))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
    ui.simulate([press(ArrowUp, Modifiers::ALT | Modifiers::SHIFT)]);
    ui.tap_key(Enter);
    ui.tap_key(Home);
    ui.tap_key(Tab);
    ui.tap_key(Space);
    ui.tap_key(ContextMenu);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [
                Message::ToggleFilePanel(FilePanel::Project),
                Message::Module(modules::Event::Toggle(ModuleId::Git)),
                Message::ToggleFilePanel(FilePanel::Changes),
                Message::Toolbar(Event::MenuFrom(Item::File(FilePanel::Changes), _)),
            ]
        ),
        "{messages:?}"
    );
}

#[test]
fn focus_offers_hidden_tools_when_the_toolbar_has_no_buttons() {
    let mut app = app(Language::English);
    app.workspace.preferences.file_panels.clear();
    app.workspace
        .preferences
        .hidden_toolbar_items
        .extend(["terminal", "docker", "git"].map(String::from));
    assert!(app.toolbar_target(None).is_none());
    let _ = app.update_toolbar(Event::Focus);
    assert!(app.toolbar_menu.is_some());
    let terminal = Item::Module(ModuleId::Terminal);
    let _ = app.update_toolbar(Event::Toggle(terminal));
    assert_eq!(app.toolbar_target(None), Some(terminal));
    let _ = app.update_toolbar(Event::Menu(None));
    assert!(app.toolbar_menu.is_none());
}

#[test]
fn bottom_toolbar_skips_hidden_buttons_and_rejects_cross_group_moves() {
    let mut app = app(Language::English);
    app.workspace
        .preferences
        .hidden_toolbar_items
        .insert("docker".into());
    let terminal = Item::Module(ModuleId::Terminal);
    let git = Item::Module(ModuleId::Git);
    let _ = app.update_toolbar(Event::Move(terminal, git));
    let order = bottom_tools(&app);
    assert_eq!(
        order[..4],
        [
            ModuleId::Git,
            ModuleId::Kubernetes,
            ModuleId::Docker,
            ModuleId::Terminal
        ]
    );
    let _ = app.update_toolbar(Event::Move(git, Item::File(FilePanel::Project)));
    assert_eq!(bottom_tools(&app), order);
}
