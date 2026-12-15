use super::*;
use crate::i18n::{I18n, Language};
use crate::ui::theme::iced;
use std::rc::Rc;

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app
}

#[test]
fn defaults_follow_the_target_space_and_fall_back_to_iwe_code() {
    let mut app = app();
    let root = tempfile::tempdir().unwrap();
    let work = root.path().join("work");
    app.workspace.create_space(
        "Work".into(),
        vec![
            work.join("api"),
            work.join("web"),
            root.path().join("other/one"),
        ],
    );
    app.workspace.create_space("Empty".into(), vec![]);
    let _ = app.update_project_add(Message::Open(Some(0)));
    let _ = app.update_project_add(Message::Remote);
    assert_eq!(
        app.project_add.as_ref().unwrap().destination,
        work.to_string_lossy()
    );
    let _ = app.update_project_add(Message::Url("git@example.com:team/mobile.git".into()));
    assert_eq!(
        app.project_add.as_ref().unwrap().destination,
        work.join("mobile").to_string_lossy()
    );
    let _ = app.update_project_add(Message::Url(String::new()));
    assert_eq!(
        app.project_add.as_ref().unwrap().destination,
        work.to_string_lossy()
    );
    let _ = app.update_project_add(Message::PickParent);
    let _ = app.update_project_add(Message::ParentPicked(
        app.space_request,
        Some(root.path().to_owned()),
    ));
    assert_eq!(
        app.project_add.as_ref().unwrap().destination,
        root.path().to_string_lossy()
    );
    let _ = app.update_project_add(Message::Cancel);
    let _ = app.update_project_add(Message::Open(Some(1)));
    assert_eq!(
        app.project_add.as_ref().unwrap().parent,
        project_clone::default_parent()
    );
    assert_eq!(
        app.project_add.as_ref().unwrap().destination,
        project_clone::default_parent().to_string_lossy()
    );
}

#[test]
fn custom_paths_survive_url_edits_and_failures_and_stale_results_are_ignored() {
    let mut app = app();
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("location");
    app.workspace.create_space("Work".into(), vec![]);
    let _ = app.update_project_add(Message::Open(Some(0)));
    let _ = app.update_project_add(Message::Remote);
    let _ = app.update_project_add(Message::Destination(
        destination.to_string_lossy().into_owned(),
    ));
    let _ = app.update_project_add(Message::Url("https://example.com/a.git".into()));
    let _ = app.update_project_add(Message::Clone);
    let request = app.space_request;
    let _ = app.update_project_add(Message::Cancel);
    assert!(app.project_add.as_ref().unwrap().pending);
    let _ = app.update_project_add(Message::Finished(request - 1, Ok("/stale".into())));
    assert!(app.workspace.spaces[0].projects.is_empty());
    let _ = app.update_project_add(Message::Finished(request, Err(Error::Failed)));
    let draft = app.project_add.as_ref().unwrap();
    assert_eq!(draft.destination, destination.to_string_lossy());
    assert_eq!(draft.error, Some(Error::Failed));
    let _ = app.update_project_add(Message::Clone);
    let _ = app.update_project_add(Message::Finished(request, Ok("/obsolete".into())));
    assert!(app.workspace.spaces[0].projects.is_empty());
    let _ = app.update_project_add(Message::Finished(
        app.space_request,
        Ok(destination.clone()),
    ));
    assert!(app.project_add.is_none());
    assert_eq!(app.workspace.directory(), Some(&destination));
}

#[test]
fn adding_to_a_space_form_only_updates_its_draft() {
    let mut app = app();
    let root = tempfile::tempdir().unwrap();
    let _ = app.update_space(spaces::Message::New);
    app.space_draft
        .as_mut()
        .unwrap()
        .directories
        .push(root.path().join("existing"));
    let _ = app.update_project_add(Message::Open(None));
    assert_eq!(app.project_add.as_ref().unwrap().parent, root.path());
    let _ = app.update_project_add(Message::Remote);
    let _ = app.update_project_add(Message::Url("https://example.com/a.git".into()));
    let _ = app.update_project_add(Message::Clone);
    let _ = app.update_project_add(Message::Finished(app.space_request, Ok("/cloned/a".into())));
    assert!(app.workspace.spaces.is_empty());
    assert_eq!(
        app.space_draft.as_ref().unwrap().directories,
        [root.path().join("existing"), PathBuf::from("/cloned/a")]
    );
    let _ = app.update_space(spaces::Message::Cancel);
    assert!(app.workspace.spaces.is_empty());
}

#[test]
fn translated_dialogs_fit_and_block_background_actions() {
    use iced::widget::Id;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.create_space("Work".into(), vec![]);
        let _ = app.update_project_add(Message::Open(Some(0)));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let local = ui
            .click(Id::new("add-project-directories"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let remote = ui
            .click(Id::new("add-project-remote"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert_eq!(local.y, remote.y);
        assert_eq!(local.height, remote.height);
        assert!((local.width - remote.width).abs() < 1.);
        assert!(local.x + local.width < remote.x);
        ui.click(Id::new("nav-settings")).unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [
                AppMessage::ProjectAdd(Message::Directories),
                AppMessage::ProjectAdd(Message::Remote)
            ]
        ));
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("project-source-{language:?}")))
                .unwrap();
        }
        let _ = app.update_project_add(Message::Remote);
        let _ = app.update_project_add(Message::Url(
            "https://example.com/team/repository.git".into(),
        ));
        app.project_add.as_mut().unwrap().error = Some(Error::Failed);
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            for (theme, appearance) in [(iced::Theme::Dark, "dark"), (iced::Theme::Light, "light")]
            {
                let mut ui = iced_test::Simulator::with_size(
                    iced::Settings::default(),
                    (1080., 720.),
                    app.view(),
                );
                ui.snapshot(&theme)
                    .unwrap()
                    .matches_image(output.join(format!("clone-{language:?}-{appearance}")))
                    .unwrap();
            }
        }
        for id in [
            "clone-url",
            "clone-destination",
            "clone-submit",
            "clone-pick-parent",
            "add-project-cancel",
        ] {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1080., 720.),
                app.view(),
            );
            let bounds = ui.find(Id::new(id)).unwrap().visible_bounds().unwrap();
            assert!(
                bounds.x >= 0.
                    && bounds.y >= 0.
                    && bounds.x + bounds.width <= 1080.
                    && bounds.y + bounds.height <= 720.
            );
        }
    }
}

#[test]
fn ambiguous_parents_use_the_fallback_and_canceled_pickers_cannot_change_new_dialogs() {
    let mut app = app();
    let root = tempfile::tempdir().unwrap();
    app.workspace.create_space(
        "Work".into(),
        vec![root.path().join("one/api"), root.path().join("two/web")],
    );
    let _ = app.update_project_add(Message::Open(Some(0)));
    assert_eq!(
        app.project_add.as_ref().unwrap().parent,
        project_clone::default_parent()
    );
    let request = app.space_request;
    let _ = app.update_project_add(Message::PickParent);
    let _ = app.update_project_add(Message::Cancel);
    let _ = app.update_project_add(Message::Open(Some(0)));
    let _ = app.update_project_add(Message::ParentPicked(request, Some(root.path().to_owned())));
    assert_eq!(
        app.project_add.as_ref().unwrap().parent,
        project_clone::default_parent()
    );
}

#[tokio::test]
async fn project_sources_and_clone_errors_focus_the_matching_control() {
    use crate::app::tabs::tests::WorkspaceKeyboard;
    use iced::keyboard::{Modifiers, key::Named};
    let mut app = app();
    app.save_blocked = true;
    app.workspace.create_space("Team".into(), vec![]);
    let mut ui = WorkspaceKeyboard::new().await;
    let open = app.update_project_add(Message::Open(Some(0)));
    ui.expect_focus(&app, open, SOURCE).await;
    let keys = [Named::Tab, Named::Enter].map(|key| WorkspaceKeyboard::key(key, Modifiers::NONE));
    let events = ui.keys(&app, &keys);
    assert!(
        matches!(events.as_slice(), [AppMessage::ProjectAdd(Message::Remote)]),
        "{events:?}"
    );
    let task = app.update_project_add(Message::Remote);
    ui.expect_focus(&app, task, "clone-url").await;
    let _ = app.update_project_add(Message::PickParent);
    let task = app.update_project_add(Message::ParentPicked(app.space_request, None));
    ui.expect_focus(&app, task, "project_add-parent").await;
    let task = app.update_project_add(Message::Clone);
    assert_eq!(
        app.project_add.as_ref().unwrap().error,
        Some(Error::InvalidRemote)
    );
    ui.expect_focus(&app, task, "clone-url").await;
    let _ = app.update_project_add(Message::Url("https://example.org/test.git".into()));
    let _ = app.update_project_add(Message::Destination("relative".into()));
    let task = app.update_project_add(Message::Clone);
    ui.expect_focus(&app, task, "clone-destination").await;
    let destination = tempfile::tempdir().unwrap();
    let _ = app.update_project_add(Message::Destination(
        destination.path().to_string_lossy().into_owned(),
    ));
    let _ = app.update_project_add(Message::Clone);
    let task = app.update_project_add(Message::Finished(app.space_request, Err(Error::Exists)));
    assert_eq!(app.project_add.as_ref().unwrap().error, Some(Error::Exists));
    ui.expect_focus(&app, task, "clone-destination").await;
    let _ = app.update_project_add(Message::Cancel);
    let task = app.update(AppMessage::AddProjectFromMenu(0, true));
    ui.expect_focus(&app, task, "clone-url").await;
}

#[test]
fn compact_clone_form_reveals_the_folder_picker_and_keeps_actions_visible_after_errors() {
    use iced::{keyboard::key::Named, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.create_space("Work".into(), vec![]);
        let _ = app.update_project_add(Message::Open(Some(0)));
        let _ = app.update_project_add(Message::Remote);
        let _ = app.update_project_add(Message::Url("https://example.org/repo.git".into()));
        app.project_add.as_mut().unwrap().error = Some(Error::Failed);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (540., 360.), app.view());
        ui.click(Id::new("clone-url")).unwrap();
        for id in [
            "clone-destination",
            "clone-pick-parent",
            "add-project-cancel",
            "clone-submit",
        ] {
            ui.tap_key(Named::Tab);
            let field = ui.find(Id::new(id)).unwrap();
            let bounds = field
                .visible_bounds()
                .unwrap_or_else(|| panic!("{id} in {language:?}"));
            assert!(
                bounds.height >= 22. && bounds.y + bounds.height <= 360.,
                "{id} {language:?} {bounds:?}"
            );
        }
        ui.tap_key(Named::Escape);
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [AppMessage::ProjectAdd(Message::Cancel)]
        ));
    }
}
