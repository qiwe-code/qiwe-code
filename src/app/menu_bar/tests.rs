use super::*;
use crate::{
    app::{App, Message, SettingsTab, spaces},
    i18n::{I18n, Language},
};
use iced::{
    Point,
    event::Status,
    keyboard::{self, key::Named},
    window,
};
use std::rc::Rc;

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.window_id = Some(window::Id::unique());
    app.loaded = true;
    app
}

#[test]
fn header_menus_open_exclusively_and_close_on_actions() {
    let mut app = app();
    let first = Point::new(12., 40.);
    let _ = app.update(Message::OpenMenuBar(Menu::File, first));
    assert_eq!(app.menu_bar, Some((Menu::File, first)));
    let second = Point::new(120., 40.);
    let _ = app.update(Message::OpenMenuBar(Menu::View, second));
    assert_eq!(app.menu_bar, Some((Menu::View, second)));
    let _ = app.update(Message::CloseMenuBar);
    assert_eq!(app.menu_bar, None);
    let _ = app.update(Message::OpenMenuBar(Menu::Help, first));
    let _ = app.update(Message::Refresh);
    assert_eq!(app.menu_bar, None);
    let _ = app.update(Message::OpenMenuBar(Menu::Deployment, first));
    assert_eq!(app.menu_bar, Some((Menu::Deployment, first)));
    app.workspace
        .preferences
        .disabled_modules
        .insert(ModuleId::Deployment.key().to_owned());
    let _ = app.update(Message::PanelMotionFrame(std::time::Instant::now()));
    assert!(app.menu_bar.is_none());
}

#[test]
fn opening_a_header_menu_closes_anchored_menus() {
    let mut app = app();
    app.space_menu = Some((0, crate::app::spaces::Menu::Context(Point::new(4., 4.))));
    let _ = app.update(Message::OpenMenuBar(Menu::File, Point::new(12., 40.)));
    assert!(app.space_menu.is_none());
    assert_eq!(app.menu_bar, Some((Menu::File, Point::new(12., 40.))));
}

#[test]
fn about_action_opens_the_settings_window_on_the_about_tab() {
    let mut app = app();
    let _ = app.update(Message::OpenMenuBar(Menu::Help, Point::new(1., 1.)));
    let _ = app.update(Message::MenuAbout);
    assert_eq!(app.menu_bar, None);
    assert_eq!(app.settings_tab, SettingsTab::About);
    assert!(app.windows.settings.is_some());
}

#[test]
fn menu_actions_track_dialogs_like_the_native_menu() {
    let mut app = app();
    app.workspace.create_space("Work".into(), vec![]);
    assert!(app.menu_actions_enabled());
    let _ = app.update_space(spaces::Message::New);
    assert!(!app.menu_actions_enabled());
}

#[cfg(target_os = "windows")]
#[test]
fn header_menu_titles_open_their_menus() {
    let app = app();
    let id = app.window_id.unwrap();
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (1280., 800.),
        app.view_window(id),
    );
    ui.click(iced::widget::Id::new("menu-bar-file")).unwrap();
    assert!(
        ui.into_messages()
            .any(|message| matches!(message, Message::OpenMenuBar(Menu::File, _)))
    );
}

fn key(id: window::Id, key: Named, status: Status) -> Message {
    let iced::Event::Keyboard(event) =
        iced_test::simulator::press_key(keyboard::Key::Named(key), None)
    else {
        unreachable!()
    };
    Message::Shortcut(crate::app::shortcuts::Event::Key(id, event, status))
}

#[test]
fn captured_keys_and_background_work_keep_the_menu_open_and_focus_loss_cancels_pending_requests() {
    let mut app = app();
    let id = app.window_id.unwrap();
    let point = Point::new(12., 40.);
    let _ = app.update(Message::OpenMenuBar(Menu::File, point));
    let _ = app.update(key(id, Named::ArrowDown, Status::Captured));
    let _ = app.update(Message::WindowModifiers(id, keyboard::Modifiers::SHIFT));
    let _ = app.update(Message::PanelMotionFrame(std::time::Instant::now()));
    assert_eq!(app.menu_bar, Some((Menu::File, point)));
    let _ = app.update(Message::RequestMenuBar(Menu::Help));
    let pending = app.menu_bar_request;
    let _ = app.update(Message::WindowUnfocused(id));
    let _ = app.update(Message::MenuBarAnchor(
        pending,
        Menu::Help,
        iced::Rectangle::default(),
    ));
    assert!(app.menu_bar.is_none());
}

#[test]
fn f10_respects_captured_keys_custom_bindings_and_dialogs() {
    use crate::domain::shortcuts::Command;
    let mut app = app();
    let id = app.window_id.unwrap();
    let _ = app.update(key(id, Named::F10, Status::Captured));
    assert_eq!(app.menu_bar_request, 0);
    let mut binding = Command::SaveFile.default_binding();
    binding.key = "F10".into();
    binding.control = false;
    binding.super_key = false;
    app.workspace
        .preferences
        .shortcuts
        .assign(Command::SaveFile, binding)
        .unwrap();
    let _ = app.update(key(id, Named::F10, Status::Ignored));
    assert_eq!(app.menu_bar_request, 0);
    app.workspace.preferences.shortcuts = Default::default();
    let _ = app.update_space(spaces::Message::New);
    let _ = app.update(key(id, Named::F10, Status::Ignored));
    assert_eq!(app.menu_bar_request, 0);
}

// Exercise the Windows controls on every host without changing the other native headers.
fn menu_view(app: &App) -> crate::ui::theme::iced::Element<'_, Message> {
    use crate::ui::{
        focus::{self, KeyboardButton},
        screens::menu_bar::{header_prefix, overlay},
        theme::iced::{
            Length,
            widget::{button, column, text},
        },
    };
    let base = column![
        header_prefix(app),
        focus::panel(button(text("Origin")).keyboard_action("menu-origin", Message::Refresh))
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    overlay(
        app,
        focus::panels(base.into(), &app.workspace.preferences.shortcuts),
    )
}

#[test]
fn header_titles_support_shift_f6_arrows_enter_and_clicks() {
    use Named::*;
    let app = app();
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1024., 720.), menu_view(&app));
    let mut reverse = iced_test::simulator::press_key(keyboard::Key::Named(F6), None);
    if let iced::Event::Keyboard(keyboard::Event::KeyPressed { modifiers, .. }) = &mut reverse {
        *modifiers = keyboard::Modifiers::SHIFT;
    }
    ui.simulate([reverse]);
    for key in [ArrowRight, ArrowDown, End, Enter] {
        ui.tap_key(key);
    }
    ui.click(Id::new("menu-bar-file")).unwrap();
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            events.as_slice(),
            [
                Message::RequestMenuBar(Menu::View),
                Message::OpenMenuBar(Menu::Help, _),
                Message::OpenMenuBar(Menu::File, _)
            ]
        ),
        "{events:?}"
    );
}

#[test]
fn popup_navigation_wraps_skips_disabled_modules_and_does_not_trigger_underlying_buttons() {
    use Named::*;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace
            .preferences
            .disabled_modules
            .insert(ModuleId::Deployment.key().to_owned());
        assert_eq!(Menu::View.adjacent(&app, true), Menu::Help);
        assert_eq!(Menu::Help.adjacent(&app, false), Menu::View);
        assert_eq!(Menu::Help.adjacent(&app, true), Menu::File);
        app.menu_bar = Some((Menu::File, Point::new(6., 38.)));
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (1024., 720.),
            menu_view(&app),
        );
        for key in [ArrowDown, Enter, ArrowRight, ArrowLeft, Escape, F10] {
            ui.tap_key(key);
        }
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [
                    Message::Space(spaces::Message::New),
                    Message::RequestMenuBar(Menu::View),
                    Message::RequestMenuBar(Menu::Help),
                    Message::CloseMenuBar,
                    Message::CloseMenuBar
                ]
            ),
            "{events:?}"
        );
    }
}

#[tokio::test]
async fn f10_and_switching_menus_use_the_title_bounds_and_preserve_workspace_focus() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut app = app();
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1024., 720.);
    let mut ui = UserInterface::build(
        menu_view(&app),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    ui.operate(
        &renderer,
        &mut operation::focusable::focus(Id::new("menu-origin")),
    );
    let mut cache = ui.into_cache();
    let mut first = None;
    for (event, menu, expected) in [
        (
            key(app.window_id.unwrap(), Named::F10, Status::Ignored),
            Some(Menu::File),
            "menu-item-new-space-action",
        ),
        (
            Message::RequestMenuBar(Menu::Help),
            Some(Menu::Help),
            "menu-item-about-action",
        ),
        (Message::CloseMenuBar, None, "menu-origin"),
    ] {
        let mut pending = vec![event];
        while let Some(event) = pending.pop() {
            let task = app.update(event);
            let mut ui = UserInterface::build(menu_view(&app), size, cache, &mut renderer);
            if let Some(mut stream) = task::into_stream(task) {
                while let Some(action) = stream.next().await {
                    match action {
                        Action::Widget(mut op) => {
                            ui.operate(&renderer, op.as_mut());
                            while let operation::Outcome::Chain(mut next) = op.finish() {
                                ui.operate(&renderer, next.as_mut());
                                op = next;
                            }
                        }
                        Action::Output(message) => pending.push(message),
                        _ => {}
                    }
                }
            }
            cache = ui.into_cache();
        }
        assert_eq!(app.menu_bar.map(|(menu, _)| menu), menu);
        let mut ui = UserInterface::build(menu_view(&app), size, cache, &mut renderer);
        if let Some((menu, point)) = app.menu_bar {
            if menu == Menu::File {
                first = Some(point.x);
            } else {
                assert!(point.x > first.unwrap());
            }
            let mut current = operation::scope(POPUP.into(), operation::focusable::find_focused());
            ui.operate(&renderer, &mut operation::black_box(&mut current));
            assert!(
                matches!(current.finish(),operation::Outcome::Some(id) if id == Id::new(expected)),
                "{expected}"
            );
        } else {
            let mut current = operation::focusable::find_focused();
            ui.operate(&renderer, &mut operation::black_box(&mut current));
            assert!(
                matches!(current.finish(),operation::Outcome::Some(id) if id == Id::new(expected)),
                "{expected}"
            );
        }
        cache = ui.into_cache();
    }
}

#[test]
fn file_menu_adds_projects_only_to_an_unambiguous_space() {
    use crate::app::project_add::Message::Open;
    let mut app = app();
    assert!(app.add_project_action().is_none());
    app.workspace.create_space("One".into(), vec![]);
    app.workspace.selected_space = None;
    assert!(matches!(
        app.add_project_action(),
        Some(Message::ProjectAdd(Open(Some(0))))
    ));
    app.workspace
        .create_space("Two".into(), vec!["/tmp/second".into()]);
    app.workspace.selected_space = None;
    assert!(app.add_project_action().is_none());
    app.workspace.select_project(1, 0);
    app.menu_bar = Some((Menu::File, Point::new(6., 38.)));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1024., 720.), menu_view(&app));
    for key in [Named::Home, Named::ArrowDown, Named::Enter] {
        ui.tap_key(key);
    }
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(events.as_slice(), [Message::ProjectAdd(Open(Some(1)))]),
        "{events:?}"
    );
    let _ = app.update(events.into_iter().next().unwrap());
    assert_eq!(app.project_add.as_ref().unwrap().space, Some(1));
    assert!(app.menu_bar.is_none());
}
