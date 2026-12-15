//! Verify zone activation and enable state for external modules.

use super::*;
use crate::{
    app::App,
    i18n::{I18n, Language},
};
use std::rc::Rc;

fn app() -> App {
    App::new(Rc::new(I18n::new(Language::English)))
}

fn installed(id: &str, placement: Placement) -> InstalledModule {
    use std::collections::{BTreeMap, BTreeSet};
    let mut entry = BTreeMap::new();
    entry.insert(
        crate::domain::modules::current_target().to_owned(),
        "module-bin".to_owned(),
    );
    InstalledModule {
        manifest: Manifest {
            id: id.to_owned(),
            name: crate::domain::modules::LocalizedText {
                en: format!("{id} module"),
                ru: None,
                es: None,
            },
            description: crate::domain::modules::LocalizedText {
                en: "Test module".to_owned(),
                ru: None,
                es: None,
            },
            version: semver::Version::new(1, 0, 0),
            api: 1,
            min_app_version: semver::Version::new(1, 0, 0),
            entry,
            permissions: BTreeSet::new(),
            placement,
            digests: BTreeMap::new(),
        },
        installed_at: 0,
    }
}

#[test]
fn zone_activation_follows_enabled_modules() {
    let mut app = app();
    app.modules
        .external
        .registry
        .modules
        .push(installed("alpha", Placement::Bottom));
    app.modules
        .external
        .registry
        .modules
        .push(installed("beta", Placement::Bottom));
    app.modules
        .external
        .registry
        .modules
        .push(installed("side", Placement::Left));
    app.external_sync_zones();
    assert_eq!(
        app.modules.external.active.get(&Placement::Bottom),
        Some(&"alpha".to_owned())
    );
    assert_eq!(
        app.modules.external.active.get(&Placement::Left),
        Some(&"side".to_owned())
    );

    app.workspace
        .preferences
        .disabled_modules
        .insert("alpha".to_owned());
    app.external_sync_zones();
    assert_eq!(
        app.modules.external.active.get(&Placement::Bottom),
        Some(&"beta".to_owned())
    );

    app.workspace
        .preferences
        .disabled_modules
        .insert("beta".to_owned());
    app.external_sync_zones();
    assert!(!app.modules.external.active.contains_key(&Placement::Bottom));
    assert_eq!(
        app.modules.external.active.get(&Placement::Left),
        Some(&"side".to_owned())
    );
}

#[test]
fn zone_selection_prefers_user_choice() {
    let mut app = app();
    app.modules
        .external
        .registry
        .modules
        .push(installed("alpha", Placement::Top));
    app.modules
        .external
        .registry
        .modules
        .push(installed("beta", Placement::Top));
    app.external_sync_zones();
    let _ = app.update_external(Event::SelectZone(Placement::Top, "beta".to_owned()));
    assert_eq!(
        app.modules.external.active.get(&Placement::Top),
        Some(&"beta".to_owned())
    );
    // Sync keeps an explicit choice that is still enabled.
    app.external_sync_zones();
    assert_eq!(
        app.modules.external.active.get(&Placement::Top),
        Some(&"beta".to_owned())
    );
}

#[test]
fn set_enabled_updates_preferences() {
    let mut app = app();
    app.modules
        .external
        .registry
        .modules
        .push(installed("alpha", Placement::Right));
    assert!(app.external_enabled("alpha"));
    let _ = app.update_external(Event::SetEnabled("alpha".to_owned(), false));
    assert!(!app.external_enabled("alpha"));
    assert!(app.modules.external.sessions.is_empty());
    let _ = app.update_external(Event::SetEnabled("alpha".to_owned(), true));
    assert!(app.external_enabled("alpha"));
}

#[test]
fn zone_modules_filter_by_placement_and_state() {
    let mut app = app();
    app.modules
        .external
        .registry
        .modules
        .push(installed("alpha", Placement::Bottom));
    app.modules
        .external
        .registry
        .modules
        .push(installed("hidden", Placement::Bottom));
    app.modules
        .external
        .registry
        .modules
        .push(installed("side", Placement::Left));
    app.workspace
        .preferences
        .disabled_modules
        .insert("hidden".to_owned());
    let bottom = app.external_zone_modules(Placement::Bottom);
    assert_eq!(bottom.len(), 1);
    assert_eq!(bottom[0].manifest.id, "alpha");
    let left = app.external_zone_modules(Placement::Left);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].manifest.id, "side");
}

#[cfg(unix)]
#[test]
fn disabled_modules_release_the_process_and_ignore_late_exit_after_replacement() {
    let mut app = app();
    let start = || {
        runtime::Session::start(
            std::path::Path::new("/bin/cat"),
            &protocol::HostMessage::initialize("en", "/tmp"),
        )
        .unwrap()
    };
    let id = "sample".to_owned();
    for request in 1..=2 {
        app.modules.external.sessions.insert(
            id.clone(),
            SessionState {
                request,
                session: start(),
                panel: None,
            },
        );
        if request == 1 {
            let _ = app.update_external(Event::SetEnabled(id.clone(), false));
            assert!(!app.modules.external.sessions.contains_key(&id));
        }
    }
    let _ = app.update_external(Event::Output(
        id.clone(),
        1,
        protocol::ModuleMessage::Exited,
    ));
    assert_eq!(app.modules.external.sessions[&id].request, 2);
}

#[test]
fn keyboard_switches_zone_tabs_with_arrows_and_reveals_offscreen_titles() {
    use crate::{
        app::{Message, modules},
        ui::{external_module_panel, focus, theme::iced},
    };
    use iced::keyboard::key::Named::*;
    for placement in [
        Placement::Left,
        Placement::Right,
        Placement::Top,
        Placement::Bottom,
    ] {
        let mut app = app();
        app.modules.external.registry.modules = (0..12)
            .map(|n| installed(&format!("tab-{n}"), placement))
            .collect();
        app.external_sync_zones();
        let view = focus::panels(
            external_module_panel::zone_panel(&app, placement),
            &app.workspace.preferences.shortcuts,
        );
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (280., 240.), view);
        for key in [F6, ArrowRight, Enter, End, Space] {
            ui.tap_key(key);
        }
        assert!(ui.find("tab-11 module").unwrap().visible_bounds().is_some());
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(messages.as_slice(),[
            Message::Module(modules::Event::External(Event::SelectZone(a,first))),
            Message::Module(modules::Event::External(Event::SelectZone(b,last))),
        ] if *a==placement && *b==placement && first=="tab-1" && last=="tab-11"),
            "{messages:?}"
        );
    }
}

#[test]
fn module_forms_skip_disabled_widgets_and_keep_editing_keys_in_the_input() {
    use crate::{
        app::{Message, modules},
        domain::modules::WidgetNode,
        ui::{external_module_panel, focus, theme::iced},
    };
    use iced::keyboard::key::Named::*;
    let app = app();
    let panel: WidgetNode = serde_json::from_value(serde_json::json!({
        "type":"column","children":[
            {"type":"button","label":"Disabled","id":"skip","disabled":true},
            {"type":"button","label":"Send","id":"send"},
            {"type":"toggle","id":"skip-toggle","checked":false,"disabled":true},
            {"type":"checkbox","id":"check","checked":true,"label":"Check"},
            {"type":"toggle","id":"switch","checked":false},
            {"type":"text-input","id":"locked","disabled":true},
            {"type":"text-input","id":"name"}
        ]
    }))
    .unwrap();
    for header in [true, false] {
        let controls = external_module_panel::render("sample", &panel);
        let form = if header {
            focus::header_form(controls)
        } else {
            focus::toolbar(controls)
        };
        let mut ui =
            iced_test::simulator(focus::panels(form, &app.workspace.preferences.shortcuts));
        for key in [F6, Enter, Tab, Space, Tab, Enter, Tab] {
            ui.tap_key(key);
        }
        ui.typewrite("ab");
        ui.tap_key(ArrowLeft);
        ui.typewrite("x");
        let messages: Vec<_> = ui
            .into_messages()
            .map(|event| {
                let Message::Module(modules::Event::External(Event::Widget(module, id, action))) =
                    event
                else {
                    panic!("unexpected action {event:?}")
                };
                assert_eq!(module, "sample");
                (id, action)
            })
            .collect();
        assert_eq!(
            messages,
            [
                ("send".into(), WidgetAction::Click),
                ("check".into(), WidgetAction::Toggle { value: false }),
                ("switch".into(), WidgetAction::Toggle { value: true }),
                ("name".into(), WidgetAction::Change { value: "a".into() }),
                ("name".into(), WidgetAction::Change { value: "ab".into() }),
                (
                    "name".into(),
                    WidgetAction::Change {
                        value: "axb".into()
                    }
                ),
            ]
        );
    }
}

#[test]
fn module_settings_navigate_the_list_and_guard_removal_and_installation() {
    use crate::{
        app::{Message, SettingsTab, modules},
        ui::{screens::settings, theme::iced},
    };
    use iced::keyboard::key::Named::*;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.settings_tab = SettingsTab::Modules;
        app.modules
            .external
            .registry
            .modules
            .push(installed("alpha", Placement::Bottom));
        fn render(app: &App) -> iced_test::Simulator<'_, Message, crate::ui::theme::Theme> {
            iced_test::Simulator::with_size(
                iced::Settings::default(),
                (780., 610.),
                settings::view(app),
            )
        }
        let mut ui = render(&app);
        for key in [F6, F6, Space, End, ArrowRight, Enter, ArrowLeft, Space] {
            ui.tap_key(key);
        }
        let events: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(events.as_slice(),[
            Message::Module(modules::Event::SetEnabled(_,false)),
            Message::Module(modules::Event::External(Event::SetEnabled(id,false))),
            Message::Module(modules::Event::External(Event::RequestRemoval(target)))
        ] if id=="alpha" && target=="alpha"),
            "{events:?}"
        );
        let _ = app.update_external(Event::RequestRemoval("alpha".into()));
        assert!(
            iced_test::runtime::task::into_stream(
                app.update_external(Event::Remove("other".into()))
            )
            .is_none()
        );
        let mut ui = render(&app);
        ui.tap_key(Escape);
        let events: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Module(modules::Event::External(Event::Cancel))]
            ),
            "{events:?}"
        );
        let _ = app.update_external(Event::Cancel);
        assert!(
            iced_test::runtime::task::into_stream(
                app.update_external(Event::Remove("alpha".into()))
            )
            .is_none()
        );
        assert!(app.modules.external.registry.get("alpha").is_some());
        let manifest = installed("beta", Placement::Right).manifest;
        let _ = app.update_external(Event::ManifestRead(Box::new(Ok((
            "beta.qiwe-module".into(),
            manifest,
        )))));
        let mut ui = render(&app);
        for key in [Tab, Space] {
            ui.tap_key(key);
        }
        let events: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Module(modules::Event::External(Event::Cancel))]
            ),
            "{events:?}"
        );
    }
}

#[cfg(unix)]
#[test]
fn live_header_and_zone_forms_reveal_each_focused_control() {
    use crate::{
        app::{Message, modules},
        domain::modules::WidgetNode,
        ui::{external_module_panel, focus, theme::iced},
    };
    use iced::keyboard::key::Named::*;
    fn render(
        app: &App,
        placement: Placement,
    ) -> iced_test::Simulator<'_, Message, crate::ui::theme::Theme> {
        let view = if placement == Placement::Header {
            external_module_panel::header_panel(app)
        } else {
            external_module_panel::zone_panel(app, placement)
        };
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (320., 212.),
            focus::panels(view, &app.workspace.preferences.shortcuts),
        );
        ui.tap_key(F6);
        if placement != Placement::Header {
            ui.tap_key(Tab);
        }
        ui
    }
    let mut app = app();
    for placement in [Placement::Header, Placement::Bottom] {
        let name = if placement == Placement::Header {
            "header"
        } else {
            "bottom"
        };
        app.modules
            .external
            .registry
            .modules
            .push(installed(name, placement));
        let children = (0..18)
            .map(|n| WidgetNode::Button {
                id: format!("command-{n}"),
                label: format!("Command {n}"),
                style: Default::default(),
                disabled: false,
            })
            .collect();
        let panel = if placement == Placement::Header {
            WidgetNode::Row {
                children,
                spacing: 4,
            }
        } else {
            WidgetNode::Column {
                children,
                spacing: 4,
            }
        };
        app.modules.external.sessions.insert(
            name.into(),
            SessionState {
                request: 1,
                session: runtime::Session::start(
                    std::path::Path::new("/bin/cat"),
                    &protocol::HostMessage::initialize("en", "/tmp"),
                )
                .unwrap(),
                panel: Some(panel),
            },
        );
        app.external_sync_zones();
        let mut ui = render(&app, placement);
        for _ in 1..18 {
            ui.tap_key(Tab);
        }
        ui.tap_key(Enter);
        let item = ui.find("Command 17").unwrap().visible_bounds().unwrap();
        assert!(
            item.width > 48. && item.height > 8.,
            "{placement:?} {item:?}"
        );
        let events: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(events.as_slice(),[Message::Module(modules::Event::External(Event::Widget(id,widget,WidgetAction::Click)))] if id==name && widget=="command-17"),
            "{events:?}"
        );

        app.modules.external.sessions.get_mut(name).unwrap().panel = Some(read_only_panel());
        verify_scroll(render(&app, placement));
    }
}

fn read_only_panel() -> crate::domain::modules::WidgetNode {
    use crate::domain::modules::WidgetNode;
    let mut children = vec![WidgetNode::Button {
        id: "disabled".into(),
        label: "Disabled".into(),
        style: Default::default(),
        disabled: true,
    }];
    children.extend((0..40).map(|n| WidgetNode::Text {
        content: format!("Line {n}"),
        style: Default::default(),
    }));
    WidgetNode::Column {
        children,
        spacing: 2,
    }
}

fn verify_scroll(mut ui: iced_test::Simulator<'_, crate::app::Message, crate::ui::theme::Theme>) {
    use iced::keyboard::key::Named::*;
    assert!(ui.find("Line 39").unwrap().visible_bounds().is_none());
    ui.tap_key(PageDown);
    ui.tap_key(End);
    assert!(ui.find("Line 39").unwrap().visible_bounds().is_some());
    ui.tap_key(Home);
    assert!(ui.find("Disabled").unwrap().visible_bounds().is_some());
    assert!(ui.into_messages().next().is_none());
}

#[test]
fn module_scroll_with_disabled_actions_remains_keyboard_readable() {
    use crate::{
        domain::modules::WidgetNode,
        ui::{external_module_panel, focus, theme::iced},
    };
    let app = app();
    let panel = WidgetNode::Scroll {
        child: Box::new(read_only_panel()),
    };
    let view = focus::toolbar(external_module_panel::render("sample", &panel));
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (320., 212.),
        focus::panels(view, &app.workspace.preferences.shortcuts),
    );
    ui.tap_key(iced::keyboard::key::Named::F6);
    verify_scroll(ui);
}
