use super::*;
use crate::i18n::{I18n, Language};
use std::rc::Rc;

fn catalog() -> Catalog {
    let make = |kind: &str, id: &str, ext: &str| {
        serde_json::json!({
            "id":id,"kind":kind,"name":{"en":format!("{id} sample")},"description":{"en":"Package"},
            "author":"Editor","version":"1.0.0","source":"https://github.com/org/store",
            "license":"MIT","minAppVersion":"1.0.0","platforms":["all"],"dependencies":{},
            "url":format!("https://github.com/org/store/releases/download/v1/{id}.{ext}"),"sha256":"0".repeat(64)
        })
    };
    Catalog::parse(&serde_json::to_vec(&serde_json::json!({"schemaVersion":1,"packages":[make("theme","tide","json"),make("language","vue","iwe-language")]})).unwrap()).unwrap()
}

#[test]
fn keyboard_store_filters_and_packages_keep_installation_separate_from_navigation() {
    use crate::app::SettingsTab;
    use iced::keyboard::key::Named::*;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.store.catalog = Some(catalog());
        app.settings_tab = SettingsTab::Store;
        let settings = iced::window::Id::unique();
        app.windows.settings = Some(settings);
        let render = || {
            iced_test::Simulator::with_size(
                Default::default(),
                (1000., 660.),
                app.view_window(settings),
            )
        };
        let mut ui = render();
        for key in [F6, F6, ArrowDown, Enter, End, ArrowRight, Home, Space] {
            ui.tap_key(key);
        }
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [
            Message::Store(Event::Details(first)),
            Message::Store(Event::Details(last)),
            Message::Store(Event::Details(start))
        ] if first == "tide" && last == "vue" && start == first),
            "{messages:?}"
        );
        let mut ui = render();
        for key in [F6, F6, Tab, Tab, ArrowRight, Enter, End, Space] {
            ui.tap_key(key);
        }
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                messages.as_slice(),
                [
                    Message::Store(Event::Category(Some(Kind::Module))),
                    Message::Store(Event::Category(Some(Kind::Language)))
                ]
            ),
            "{messages:?}"
        );
    }
}

#[test]
fn native_close_cancels_the_visible_review_or_removal_without_installing_anything() {
    use crate::app::{SettingsTab, windows::Event as WindowEvent};
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let settings = iced::window::Id::unique();
    app.windows.settings = Some(settings);
    app.settings_tab = SettingsTab::Store;
    let file = Download {
        path: std::sync::Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
        manifest: None,
    };
    let _ = app.update_store(Event::Downloaded(Box::new(Ok(catalog()
        .packages
        .into_iter()
        .map(|p| (p, file.clone()))
        .collect()))));
    assert!(!app.store.pending.is_empty());
    assert!(!app.can_select_settings_tab(SettingsTab::General));
    let _ = app.update(Message::SelectSettingsTab(SettingsTab::General));
    assert_eq!(app.settings_tab, SettingsTab::Store);
    let _ = app.update(Message::Window(WindowEvent::Close(settings)));
    assert!(app.store.pending.is_empty());
    assert!(app.can_select_settings_tab(SettingsTab::General));
    assert!(app.store.registry.packages.is_empty());
    let _ = app.update_store(Event::Details("tide".into()));
    let _ = app.update_store(Event::AskRemove("tide".into()));
    assert!(app.store.confirm_remove);
    let _ = app.update(Message::WindowShortcut(
        settings,
        Box::new(Message::CloseActiveTab),
    ));
    assert!(!app.store.confirm_remove);
    assert_eq!(app.store.expanded.as_deref(), Some("tide"));
    assert_eq!(app.windows.settings, Some(settings));
}

#[test]
fn browsing_filters_packages_in_three_languages() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.store.catalog = Some(catalog());
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_ok());
        ui.click(app.i18n.text(Key::StoreLanguages)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("vue sample").is_ok() && ui.find("tide sample").is_err());
        drop(ui);
        let _ = app.update(Message::Store(Event::Query("unknown".into())));
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (650., 700.),
            crate::ui::store::view(&app),
        );
        assert!(ui.find("vue sample").is_err());
    }
}

#[test]
fn removing_a_store_theme_clears_only_its_selection() {
    let tide = catalog().packages.remove(0);
    for selected in ["tide", "local-theme"] {
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.workspace.preferences.theme = Some(selected.to_owned());
        app.store.registry = serde_json::from_value(serde_json::json!({
            "packages":{"tide":{"package":tide,"enabled":true}}
        }))
        .unwrap();
        let _ = app.update_store(Event::Changed(Box::new(Ok(InstalledChange {
            registry: Registry::default(),
            kind: Kind::Theme,
            activate: None,
        }))));
        assert_eq!(
            app.workspace.preferences.theme.as_deref(),
            (selected == "local-theme").then_some(selected)
        );
    }
}

#[test]
fn narrow_store_filters_and_reviews_installed_packages_in_each_language() {
    use iced::widget::Id;
    fn render(app: &App) -> iced_test::Simulator<'_, Message, crate::ui::theme::Theme> {
        iced_test::Simulator::with_size(
            Default::default(),
            (320., 490.),
            crate::ui::store::view(app),
        )
    }
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let catalog = catalog();
        app.store.registry = serde_json::from_value(serde_json::json!({
            "packages":{"tide":{"package":catalog.packages[0],"enabled":true}}
        }))
        .unwrap();
        app.store.catalog = Some(catalog);
        let mut ui = render(&app);
        ui.click(Id::new("store-installed-filter")).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_err());
        ui.click(Id::new("store-details-tide")).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find(app.i18n.text(Key::StoreDisable)).is_ok());
        ui.click(app.i18n.text(Key::StoreRemove)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        assert!(app.store.registry.packages.contains_key("tide"));
        let mut ui = render(&app);
        ui.click(app.i18n.text(Key::Cancel)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        assert!(!app.store.confirm_remove);
        assert!(app.store.registry.packages.contains_key("tide"));
        let _ = app.update_store(Event::Query("unknown".into()));
        let mut ui = render(&app);
        assert!(ui.find(app.i18n.text(Key::StoreNoMatches)).is_ok());
        ui.click(app.i18n.text(Key::StoreResetFilters)).unwrap();
        for m in ui.into_messages() {
            let _ = app.update(m);
        }
        let mut ui = render(&app);
        assert!(ui.find("vue sample").is_ok());
    }
}

#[test]
fn verified_downloads_are_reviewed_together_before_installation() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        let file = Download {
            path: std::sync::Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
            manifest: None,
        };
        let _ = app.update_store(Event::Downloaded(Box::new(Ok(catalog()
            .packages
            .into_iter()
            .map(|p| (p, file.clone()))
            .collect()))));
        let mut ui = iced_test::Simulator::with_size(
            Default::default(),
            (320., 320.),
            crate::ui::store::review(&app, crate::ui::store::view(&app)),
        );
        assert!(ui.find("tide sample").is_ok() && ui.find("vue sample").is_ok());
        assert!(ui.find(app.i18n.text(Key::StoreReview)).is_ok());
        assert!(ui.find(app.i18n.text(Key::StoreInstall)).is_ok());
        ui.click(app.i18n.text(Key::Cancel)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.store.pending.is_empty());
        assert!(app.store.registry.packages.is_empty());
    }
}

#[tokio::test]
async fn reviewing_and_installing_a_package_keeps_the_store_scrolled() {
    use crate::ui::theme::{self, iced};
    use iced::{Rectangle, Size, Vector, widget::Id};
    use iced_test::{
        core::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        runtime::{UserInterface, user_interface},
    };

    #[derive(Default)]
    struct Scroll(Option<f32>);
    impl Operation for Scroll {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self);
        }

        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _: Rectangle,
            _: Rectangle,
            offset: Vector,
            _: &mut dyn operation::Scrollable,
        ) {
            if id == Some(&Id::new("store-results")) {
                self.0 = Some(offset.y);
            }
        }
    }

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.settings_tab = crate::app::SettingsTab::Store;
    app.workspace.preferences.interface_animations = false;
    let window = iced::window::Id::unique();
    app.windows.settings = Some(window);
    let mut catalog = catalog();
    let package = catalog.packages[1].clone();
    catalog.packages.extend((0..40).map(|index| Package {
        id: format!("package-{index}"),
        ..package.clone()
    }));
    app.store.catalog = Some(catalog);
    let size = Size::new(800., 540.);
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let download = Download {
        path: std::sync::Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
        manifest: None,
    };
    for (step, event) in [
        None,
        Some(Event::Install(package.id.clone())),
        Some(Event::Downloaded(Box::new(Ok(vec![(package, download)])))),
        Some(Event::Confirm),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(event) = event {
            let _ = app.update(Message::Store(event));
        }
        assert_eq!(!app.store.pending.is_empty(), step == 2);
        let mut ui = UserInterface::build(app.view_window(window), size, cache, &mut renderer);
        if step == 0 {
            ui.operate(
                &renderer,
                &mut operation::scrollable::scroll_to(
                    Id::new("store-results"),
                    iced::widget::scrollable::AbsoluteOffset {
                        x: None,
                        y: Some(700.),
                    },
                ),
            );
        }
        let mut scroll = Scroll::default();
        ui.operate(&renderer, &mut scroll);
        assert_eq!(scroll.0, Some(700.), "Store step {step}");
        cache = ui.into_cache();
    }
}

#[test]
fn keyboard_package_review_requires_focus_before_installation() {
    use crate::ui::theme::iced;
    use iced::keyboard::key::Named::*;
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let file = Download {
        path: std::sync::Arc::new(tempfile::NamedTempFile::new().unwrap().into_temp_path()),
        manifest: None,
    };
    let _ = app.update_store(Event::Downloaded(Box::new(Ok(catalog()
        .packages
        .into_iter()
        .map(|p| (p, file.clone()))
        .collect()))));
    for (keys, confirm) in [
        (vec![Enter, Space, Tab, Enter], false),
        (vec![Tab, Tab, Space], true),
    ] {
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (450., 380.),
            crate::ui::store::review(&app, crate::ui::store::view(&app)),
        );
        for key in keys {
            ui.tap_key(key);
        }
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(matches!(
            (messages.as_slice(), confirm),
            ([Message::Store(Event::Confirm)], true) | ([Message::Store(Event::Cancel)], false)
        ));
    }
    assert!(app.store.registry.packages.is_empty());
}
