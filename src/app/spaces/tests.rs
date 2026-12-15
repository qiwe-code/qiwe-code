use super::*;
use crate::ui::theme::iced;
use crate::{
    domain::workspace::Workspace,
    i18n::{I18n, Language},
    ui::theme,
};
use std::rc::Rc;

fn state(language: Language) -> App {
    let mut app = App::new(Rc::new(I18n::new(language)));
    app.loaded = true;
    app
}

#[test]
fn startup_restores_each_spaces_project_visibility() {
    use iced::widget::Id;

    let mut app = state(Language::English);
    app.workspace
        .create_space("Work".into(), vec!["api".into()]);
    app.workspace
        .create_space("Home".into(), vec!["notes".into()]);
    let _ = app.update(AppMessage::ToggleSpace(0));
    assert!(app.saving);
    let _ = app.update(AppMessage::SetAllSpacesCollapsed(true));
    assert!(app.save_pending);
    let _ = app.update(AppMessage::ToggleSpace(1));

    let saved = serde_json::to_vec(&app.workspace).unwrap();
    let mut restarted = App::new(Rc::new(I18n::new(Language::English)));
    let _ = restarted.update(AppMessage::Loaded(Ok((
        serde_json::from_slice(&saved).unwrap(),
        None,
    ))));

    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), restarted.view());
    assert!(ui.find(Id::new("space-group-0")).is_ok());
    assert!(ui.find(Id::new("space-project-0-0")).is_err());
    assert!(ui.find(Id::new("space-project-1-0")).is_ok());
}

#[tokio::test]
async fn space_headings_have_a_distinct_background_in_both_appearances() {
    use crate::domain::workspace::Appearance;
    use iced::{Color, Point, Size, mouse, widget::Id};
    use iced_test::{core::renderer::Headless, runtime::UserInterface};

    let mut app = state(Language::English);
    app.workspace
        .create_space("Work".into(), vec!["api".into()]);
    app.workspace
        .create_space("Home".into(), vec!["notes".into()]);
    app.workspace.spaces[1].collapsed = true;
    let size = Size::new(1080., 720.);
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    for appearance in [Appearance::Dark, Appearance::Light] {
        app.workspace.preferences.appearance = appearance;
        let mut sim = iced_test::Simulator::with_size(settings(), size, app.view());
        let first = sim.find(Id::new("space-group-0")).unwrap().bounds();
        let second = sim.find(Id::new("space-group-1")).unwrap().bounds();
        let mut ui = UserInterface::build(app.view(), size, Default::default(), &mut renderer);
        ui.draw(
            &mut renderer,
            &app.theme(),
            &Default::default(),
            mouse::Cursor::Unavailable,
        );
        let screenshot = renderer.screenshot(Size::new(1080, 720), 1., Color::BLACK);
        let pixel = |point: Point| {
            let index = (point.y.round() as usize * 1080 + point.x.round() as usize) * 4;
            &screenshot[index..index + 4]
        };
        assert_ne!(
            pixel(first.center()),
            pixel(Point::new(first.x - 2., first.center_y()))
        );
        assert_eq!(pixel(first.center()), pixel(second.center()));
    }
}

#[test]
fn dragging_tools_inserts_them_without_switching_panels_and_restores_order() {
    use crate::{
        app::toolbar::{Event as ToolbarEvent, Item},
        domain::workspace::FilePanel,
        modules::ModuleId,
    };
    use iced::{Event, mouse, widget::Id};

    let mut app = state(Language::English);
    app.workspace
        .create_space("Work".into(), vec![PathBuf::from("code")]);
    app.workspace
        .preferences
        .hidden_toolbar_items
        .insert("changes".into());
    app.file_panel = FilePanel::Dependencies;
    app.file_panel_visible = true;

    let drag = |app: &App, source: &'static str, target: &'static str| {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let first = ui.find(Id::new(source)).unwrap().visible_bounds().unwrap();
        let last = ui.find(Id::new(target)).unwrap().visible_bounds().unwrap();
        ui.point_at(first.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        let end = iced::Point::new(last.center_x(), last.y + last.height - 2.);
        ui.point_at(end);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: end }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        ui.into_messages().collect::<Vec<_>>()
    };

    let messages = drag(&app, "file-panel-project", "file-panel-problems");
    assert!(matches!(
        messages.as_slice(),
        [AppMessage::Toolbar(ToolbarEvent::Move(
            Item::File(FilePanel::Project),
            Item::File(FilePanel::Problems)
        ))]
    ));
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.file_panel, FilePanel::Dependencies);
    assert!(app.file_panel_visible);

    let messages = drag(&app, "nav-terminal", "nav-git");
    assert!(matches!(
        messages.as_slice(),
        [AppMessage::Toolbar(ToolbarEvent::Move(
            Item::Module(ModuleId::Terminal),
            Item::Module(ModuleId::Git)
        ))]
    ));
    for message in messages {
        let _ = app.update(message);
    }

    let saved = serde_json::to_vec(&app.workspace).unwrap();
    let mut restored: Workspace = serde_json::from_slice(&saved).unwrap();
    restored.normalize();
    assert_eq!(
        restored.preferences.file_panels,
        [
            FilePanel::Dependencies,
            FilePanel::Changes,
            FilePanel::Problems,
            FilePanel::Project,
            FilePanel::Structure,
            FilePanel::Bookmarks,
        ]
    );
    app.workspace = restored;
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let mut y = |name| ui.find(Id::new(name)).unwrap().visible_bounds().unwrap().y;
    assert!(y("file-panel-dependencies") < y("file-panel-project"));
    assert!(y("nav-docker") < y("nav-git"));
    assert!(y("nav-git") < y("nav-terminal"));
}

#[test]
fn sidebar_indents_projects_under_a_full_width_add_project_button() {
    use iced::widget::Id;

    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".into(), vec![PathBuf::from("dashboard")]);
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let mut bounds = |id: Id| ui.find(id).unwrap().visible_bounds().unwrap();
    let space = bounds(Id::new("space-group-0"));
    let project = bounds(Id::new("space-project-0-0"));
    let branch = bounds(Id::new("space-project-branch-0-0"));
    let add = bounds(add_project_id(0, false));
    let name = bounds(Id::new("space-project-name-0-0"));

    assert!((project.x - space.x - 14.).abs() < 0.1);
    assert_eq!(branch.x, space.x);
    assert_eq!(branch.x + branch.width, project.x);
    assert_eq!(branch.y, project.y);
    assert_eq!(branch.height, project.height);
    assert_eq!(space.x, add.x);
    assert_eq!(space.x + space.width, add.x + add.width);
    assert!((name.x - project.x - 9.).abs() < 0.1);
}

#[test]
fn project_context_menu_pins_above_spaces_and_persists_without_duplicates() {
    use iced::{Event, mouse, widget::Id};
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let mut app = state(language);
        app.workspace.create_space(
            "Team".into(),
            vec![PathBuf::from("api"), PathBuf::from("web")],
        );
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::new("space-project-0-1"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(bounds.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.project_menu.is_some());
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(Id::new("toggle-project-pin")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.workspace.spaces[0].projects[1].pinned);
        assert_eq!(app.workspace.directory(), Some(&PathBuf::from("api")));
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let pinned = ui
            .find(Id::new("space-project-0-1"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let group = ui
            .find(Id::new("space-group-0"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(pinned.y < group.y);
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("pinned-projects-{suffix}")))
                .unwrap();
        }
        drop(ui);
        let restored: Workspace =
            serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
        assert!(restored.spaces[0].projects[1].pinned);
        let _ = app.update(AppMessage::ProjectMenu(
            0,
            PathBuf::from("web"),
            iced::Point::ORIGIN,
        ));
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(Id::new("toggle-project-pin")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(!app.workspace.spaces[0].projects[1].pinned);
    }
}

#[test]
fn the_trailing_pin_unpins_a_project_in_either_sidebar_view() {
    use iced::widget::Id;

    for language in [Language::English, Language::Russian, Language::Spanish] {
        for all_projects in [false, true] {
            let mut app = state(language);
            app.workspace
                .create_space("Studio".into(), vec!["design".into(), "web".into()]);
            app.workspace
                .create_space("Current".into(), vec!["web".into()]);
            app.workspace.spaces[0].projects[1].pinned = true;
            app.workspace.spaces[1].projects[0].pinned = true;
            app.show_all_projects = all_projects;
            let row = if all_projects {
                "all-project-0-1"
            } else {
                "space-project-0-1"
            };
            let pin = Id::new("unpin-project-0-1");
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            let row_bounds = ui.find(Id::new(row)).unwrap().visible_bounds().unwrap();
            let name = ui.find(Id::new("space-project-name-0-1")).unwrap().bounds();
            let space = ui.find("Studio").unwrap().bounds();
            let pin_bounds = ui.find(pin.clone()).unwrap().visible_bounds().unwrap();
            assert!(
                (row_bounds.x + row_bounds.width - pin_bounds.x - pin_bounds.width).abs() < 0.1
            );
            assert!((name.center_y() - pin_bounds.center_y()).abs() < 0.5);
            assert!((name.center_y() - space.center_y()).abs() < 2.);
            assert!(name.x + name.width < space.x && space.x < pin_bounds.x);
            ui.click(pin.clone()).unwrap();
            let messages: Vec<_> = ui.into_messages().collect();
            assert!(
                matches!(messages.as_slice(), [AppMessage::SetProjectPinned(0, path, false)] if path == &PathBuf::from("web")),
                "{messages:?}"
            );
            for message in messages {
                let _ = app.update(message);
            }
            assert!(app.saving);
            assert_eq!(app.workspace.selected_space, Some(1));
            assert!(app.workspace.spaces[1].projects[0].pinned);
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            assert!(ui.find(pin).is_err());
            let row_after = ui.find(Id::new(row)).unwrap().visible_bounds().unwrap();
            assert!(row_after.y > row_bounds.y);
        }
    }
}

#[test]
fn multiple_folder_selections_append_unique_directories_in_order() {
    let mut app = state(Language::English);
    let _ = app.update_space(Message::New);
    for directories in [vec!["api", "web", "api"], vec!["web", "mobile"], Vec::new()] {
        let _ = app.update_space(Message::PickProject(None));
        let _ = app.update_space(Message::ProjectsPicked(
            app.space_request,
            None,
            directories.into_iter().map(PathBuf::from).collect(),
        ));
        assert!(!app.picking);
    }
    assert_eq!(
        app.space_draft.as_ref().unwrap().directories,
        [
            PathBuf::from("api"),
            PathBuf::from("web"),
            PathBuf::from("mobile")
        ]
    );
    assert!(app.workspace.spaces.is_empty());
    let _ = app.update_space(Message::NameChanged("Team".to_owned()));
    let _ = app.update_space(Message::Create);
    let _ = app.update_space(Message::PickProject(Some(0)));
    let _ = app.update_space(Message::ProjectsPicked(
        app.space_request,
        Some(0),
        vec![
            PathBuf::from("web"),
            PathBuf::from("docs"),
            PathBuf::from("tools"),
        ],
    ));
    assert_eq!(
        app.workspace.spaces[0]
            .projects
            .iter()
            .map(|project| project.name.as_str())
            .collect::<Vec<_>>(),
        ["api", "web", "mobile", "docs", "tools"]
    );
}

#[test]
fn draft_order_saves_only_on_confirmation_and_preserves_the_open_project() {
    let mut app = state(Language::English);
    app.workspace.create_space(
        "Team".to_owned(),
        ["api", "web", "docs"].map(PathBuf::from).to_vec(),
    );
    app.workspace.select_project(0, 1);
    let before = serde_json::to_value(&app.workspace).unwrap();
    let generation = app.generation;
    let _ = app.update_space(Message::Edit(0));
    let _ = app.update_space(Message::MoveProject(None, 1, 0));
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    let _ = app.update_space(Message::Cancel);
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    let _ = app.update_space(Message::Edit(0));
    let _ = app.update_space(Message::MoveProject(None, 1, 0));
    let _ = app.update_space(Message::Create);
    assert_eq!(app.workspace.spaces[0].projects[0].name, "web");
    assert_eq!(app.workspace.selected_project, Some(0));
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("web")));
    assert_eq!(app.generation, generation);
    assert!(app.saving);
}

#[test]
fn sidebar_order_saves_without_reloading_or_switching_projects() {
    let mut app = state(Language::English);
    app.workspace.create_space(
        "Team".to_owned(),
        ["api", "web", "docs"].map(PathBuf::from).to_vec(),
    );
    app.workspace.select_project(0, 1);
    let generation = app.generation;
    let _ = app.update_space(Message::MoveProject(Some(0), 2, 0));
    assert_eq!(app.workspace.spaces[0].projects[0].name, "docs");
    assert_eq!(app.workspace.selected_project, Some(2));
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("web")));
    assert_eq!(app.generation, generation);
    assert!(app.saving);
    let before = serde_json::to_value(&app.workspace).unwrap();
    let _ = app.update_space(Message::Edit(0));
    let _ = app.update_space(Message::MoveProject(Some(0), 0, 2));
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    let _ = app.update_space(Message::PickProject(None));
    let draft = app.space_draft.as_ref().unwrap().directories.clone();
    let _ = app.update_space(Message::MoveProject(None, 0, 2));
    assert_eq!(app.space_draft.as_ref().unwrap().directories, draft);
}

#[test]
fn dragging_in_the_form_and_sidebar_emits_the_correct_move() {
    use iced::{Event, Point, mouse, widget::Id};
    for editing in [false, true] {
        let mut app = state(Language::English);
        app.workspace.create_space(
            "Team".to_owned(),
            ["api", "web", "docs"].map(PathBuf::from).to_vec(),
        );
        if editing {
            let _ = app.update_space(Message::Edit(0));
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let prefix = if editing {
            "space-draft-project-"
        } else {
            "space-project-0-"
        };
        let first = ui
            .find(Id::from(format!("{prefix}0")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let third = ui
            .find(Id::from(format!("{prefix}2")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(first.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        let collapsed_height = if editing { 0. } else { first.height };
        let end = Point::new(
            third.center_x(),
            third.y + third.height - collapsed_height - 4.,
        );
        ui.point_at(end);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: end }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [AppMessage::Space(Message::MoveProject(space, 0, 2))] if *space == if editing { None } else { Some(0) }),
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        if editing {
            assert_eq!(
                app.space_draft.as_ref().unwrap().directories[2],
                PathBuf::from("api")
            );
            assert_eq!(app.workspace.spaces[0].projects[0].name, "api");
        } else {
            assert_eq!(app.workspace.spaces[0].projects[2].name, "api");
            assert_eq!(app.workspace.directory(), Some(&PathBuf::from("api")));
        }
    }
}

#[test]
fn removing_a_project_remains_available_beside_draggable_rows() {
    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".to_owned(), vec![PathBuf::from("api")]);
    let _ = app.update_space(Message::Edit(0));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::new("space-remove-project-0"))
        .unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [AppMessage::Space(Message::RemoveProject(0))]
    ));
}

fn settings() -> iced::Settings {
    iced::Settings {
        default_font: theme::font(),
        ..Default::default()
    }
}

#[test]
fn spaces_collapse_independently_without_changing_the_open_project() {
    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".to_owned(), vec![PathBuf::from("frontend")]);
    app.workspace
        .create_space("Personal".to_owned(), vec![PathBuf::from("notes")]);
    app.workspace.select_project(0, 0);
    let _ = app.update(AppMessage::ToggleSpace(0));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    assert!(ui.find(iced::widget::Id::new("space-project-0-0")).is_err());
    assert!(ui.find(iced::widget::Id::new("space-project-1-0")).is_ok());
    assert!(ui.find(iced::widget::Id::new("edit-space-0")).is_ok());
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("frontend")));
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join("spaces-collapsed"))
            .unwrap();
    }
    drop(ui);
    let _ = app.update(AppMessage::ToggleSpace(0));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    assert!(ui.find(iced::widget::Id::new("space-project-0-0")).is_ok());
}

#[test]
fn editing_a_space_preserves_the_active_project_and_applies_changes_on_save() {
    let mut app = state(Language::English);
    app.workspace.create_space(
        "Team".to_owned(),
        vec![PathBuf::from("frontend"), PathBuf::from("backend")],
    );
    app.workspace.select_project(0, 1);
    app.workspace.spaces[0].projects[1].name = "API".to_owned();
    app.navigation = Navigation::Files;
    let before = serde_json::to_value(&app.workspace).unwrap();
    let generation = app.generation;
    let _ = app.update_space(Message::Edit(0));
    assert_eq!(app.space_draft.as_ref().unwrap().name, "Team");
    let _ = app.update_space(Message::NameChanged(" Platform ".to_owned()));
    let _ = app.update_space(Message::RemoveProject(0));
    let _ = app.update_space(Message::PickProject(None));
    let _ = app.update_space(Message::ProjectsPicked(
        app.space_request,
        None,
        vec![PathBuf::from("mobile")],
    ));
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    let _ = app.update_space(Message::Create);
    assert_eq!(app.workspace.spaces.len(), 1);
    assert_eq!(app.workspace.spaces[0].name, "Platform");
    assert_eq!(app.workspace.spaces[0].projects.len(), 2);
    assert_eq!(app.workspace.spaces[0].projects[0].name, "API");
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("backend")));
    assert_eq!(app.workspace.selected_project, Some(0));
    assert_eq!(app.generation, generation);
    assert_eq!(app.navigation, Navigation::Files);
    assert!(app.saving);
}

#[test]
fn cancel_editing_discards_changes_and_empty_names_do_not_save() {
    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".to_owned(), vec![PathBuf::from("code")]);
    let before = serde_json::to_value(&app.workspace).unwrap();
    let _ = app.update_space(Message::Edit(0));
    let _ = app.update_space(Message::NameChanged("  ".to_owned()));
    let _ = app.update_space(Message::RemoveProject(0));
    let _ = app.update_space(Message::Create);
    assert!(app.space_draft.is_some());
    let _ = app.update_space(Message::Cancel);
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    assert!(!app.saving);
}

#[test]
fn edit_space_controls_and_translations_fit() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let mut app = state(language);
        app.workspace.create_space(
            "Team".to_owned(),
            (0..12)
                .map(|index| PathBuf::from(format!("/projects/project-{index}")))
                .collect(),
        );
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        reveal_space_settings(&mut ui);
        ui.click(iced::widget::Id::new("edit-space-0")).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            messages.as_slice(),
            [AppMessage::Space(Message::Edit(0))]
        ));
        let _ = app.update(messages.into_iter().next().unwrap());
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let label = app.i18n.text(crate::i18n::Key::SaveChanges);
        let bounds = ui.find(label.as_str()).unwrap().visible_bounds().unwrap();
        assert!(
            bounds.x >= 0. && bounds.x + bounds.width <= 1080. && bounds.y + bounds.height <= 720.
        );
        for index in 0..5 {
            let row = ui
                .find(iced::widget::Id::from(format!(
                    "space-draft-project-{index}"
                )))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(
                (row.height - theme::SPACE_PROJECT_HEIGHT).abs() < 0.1,
                "row {index}: {row:?}"
            );
        }
        let sixth = ui
            .find(iced::widget::Id::new("space-draft-project-5"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(
            (sixth.height - theme::SPACE_PROJECT_HEIGHT / 2.).abs() < 0.1,
            "{sixth:?}"
        );
        assert!(
            ui.find(iced::widget::Id::new("space-draft-project-6"))
                .unwrap()
                .visible_bounds()
                .is_none()
        );
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("edit-space-{suffix}")))
                .unwrap();
        }
    }
}

#[test]
fn creating_a_space_names_the_group_and_attaches_only_chosen_projects() {
    let mut app = state(Language::English);
    let _ = app.update_space(Message::New);
    let _ = app.update_space(Message::Create);
    assert!(app.workspace.spaces.is_empty());
    let _ = app.update_space(Message::NameChanged(" Team ".to_owned()));
    for path in ["frontend", "frontend", "backend"] {
        let _ = app.update_space(Message::PickProject(None));
        let request = app.space_request;
        let _ = app.update_space(Message::ProjectsPicked(
            request,
            None,
            vec![PathBuf::from(path)],
        ));
    }
    assert_eq!(app.space_draft.as_ref().unwrap().directories.len(), 2);
    assert!(app.workspace.spaces.is_empty());
    let _ = app.update_space(Message::RemoveProject(0));
    let _ = app.update_space(Message::Create);
    assert!(app.space_draft.is_none());
    assert_eq!(app.workspace.spaces[0].name, "Team");
    assert_eq!(app.workspace.spaces[0].projects.len(), 1);
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("backend")));
    let _ = app.update_space(Message::PickProject(Some(0)));
    let request = app.space_request;
    let _ = app.update_space(Message::ProjectsPicked(
        request,
        Some(0),
        vec![PathBuf::from("frontend")],
    ));
    assert_eq!(app.workspace.spaces[0].projects.len(), 2);
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("frontend")));
}

#[test]
fn cancelling_a_draft_ignores_old_folder_pickers_and_preserves_the_workspace() {
    let mut app = state(Language::English);
    app.workspace
        .create_space("Existing".to_owned(), vec![PathBuf::from("code")]);
    let before = serde_json::to_value(&app.workspace).unwrap();
    let _ = app.update_space(Message::New);
    let _ = app.update_space(Message::NameChanged("Discarded".to_owned()));
    let _ = app.update_space(Message::PickProject(None));
    let request = app.space_request;
    let _ = app.update(AppMessage::DismissDialog);
    assert!(!app.picking && app.space_draft.is_none());
    let _ = app.update_space(Message::New);
    let _ = app.update_space(Message::ProjectsPicked(
        request,
        None,
        vec![PathBuf::from("stale"), PathBuf::from("also-stale")],
    ));
    assert!(app.space_draft.as_ref().unwrap().directories.is_empty());
    let _ = app.update(AppMessage::Navigate(Navigation::Settings));
    assert_eq!(app.navigation, Navigation::Projects);
    let generation = app.generation;
    let _ = app.update(AppMessage::Refresh);
    assert_eq!(app.generation, generation);
    let _ = app.update_space(Message::Cancel);
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
    assert!(!app.saving);
}

#[test]
fn an_unassigned_startup_folder_opens_a_draft_instead_of_creating_a_space() {
    let mut app = state(Language::English);
    let _ = app.update(AppMessage::Loaded(Ok((
        Workspace::default(),
        Some(PathBuf::from("code")),
    ))));
    assert!(app.workspace.spaces.is_empty());
    let draft = app.space_draft.as_ref().unwrap();
    assert!(draft.name.is_empty());
    assert_eq!(draft.directories, [PathBuf::from("code")]);
}

#[test]
fn space_headings_do_not_open_projects() {
    let mut app = state(Language::English);
    app.workspace.create_space(
        "Team".to_owned(),
        vec![PathBuf::from("frontend"), PathBuf::from("backend")],
    );
    app.workspace
        .create_space("Personal".to_owned(), Vec::new());
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::new("space-group-0")).unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [AppMessage::ToggleSpace(0)]
    ));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::new("space-project-0-1"))
        .unwrap();
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [AppMessage::SelectProject(0, 1)]
    ));
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join("spaces-sidebar"))
            .unwrap();
    }
}

#[test]
fn translated_space_forms_fit_and_block_the_background() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let mut app = state(language);
        let _ = app.update_space(Message::New);
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::new("space-create")).unwrap();
        ui.click(iced::widget::Id::new("nav-settings")).unwrap();
        assert!(ui.into_messages().next().is_none());
        let _ = app.update_space(Message::NameChanged("Product team".to_owned()));
        app.space_draft.as_mut().unwrap().directories = (0..12)
            .map(|index| PathBuf::from(format!("/projects/team/project-{index}")))
            .collect();
        for id in [
            "space-name",
            "space-add-project",
            "space-create",
            "space-cancel",
        ] {
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            let bounds = ui
                .find(iced::widget::Id::new(id))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(
                bounds.x >= 0.
                    && bounds.y >= 0.
                    && bounds.x + bounds.width <= 1080.
                    && bounds.y + bounds.height <= 720.
            );
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(iced::widget::Id::new("space-create")).unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [AppMessage::Space(Message::Create)]
        ));
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("space-form-{suffix}")))
                .unwrap();
        }
    }
}

#[test]
fn sidebar_and_space_menu_open_project_choices_beside_the_selected_row() {
    use iced::widget::Id;

    for from_context in [false, true] {
        for clone in [false, true] {
            let mut app = state(Language::English);
            app.workspace.create_space("Target".into(), Vec::new());
            app.workspace.create_space("Current".into(), Vec::new());
            let parent = from_context.then_some(iced::Point::new(80., 110.));
            if let Some(point) = parent {
                let _ = app.update(AppMessage::SpaceMenu(0, point));
            }
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            let anchor = ui
                .find(add_project_id(0, from_context))
                .unwrap()
                .visible_bounds()
                .unwrap();
            let position = anchor.center();
            ui.point_at(position);
            ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
                position,
            })]);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(
                app.space_menu,
                Some((
                    0,
                    Menu::AddProject {
                        parent,
                        anchor: None
                    }
                ))
            );
            let _ = app.update(AppMessage::SpaceAddAnchor(0, parent, Some(anchor)));
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            let local = ui
                .find(Id::new("space-add-local"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(local.x >= anchor.x + anchor.width);
            assert!((local.y - anchor.y).abs() < local.height);
            assert_eq!(ui.find(Id::new("space-menu-edit")).is_ok(), from_context);
            ui.click(Id::new(if clone {
                "space-add-clone"
            } else {
                "space-add-local"
            }))
            .unwrap();
            for message in ui.into_messages() {
                assert!(
                    matches!(message, AppMessage::AddProjectFromMenu(0, value) if value == clone)
                );
                let _ = app.update(message);
            }
            assert!(app.space_menu.is_none());
            if clone {
                let draft = app.project_add.as_ref().unwrap();
                assert!(draft.cloning);
                assert_eq!(draft.space, Some(0));
            } else {
                assert!(app.picking);
            }
        }
    }
}

#[test]
fn clicking_add_project_opens_the_source_dialog_from_either_menu() {
    for from_context in [false, true] {
        let mut app = state(Language::English);
        app.workspace.create_space("Target".into(), Vec::new());
        if from_context {
            let _ = app.update(AppMessage::SpaceMenu(0, iced::Point::new(40., 60.)));
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(add_project_id(0, from_context)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let dialog = app.project_add.as_ref().unwrap();
        assert_eq!(dialog.space, Some(0));
        assert!(!dialog.cloning);
        assert!(app.space_menu.is_none());
    }
}

#[test]
fn escape_and_outside_click_dismiss_project_choices() {
    for from_context in [false, true] {
        for escape in [false, true] {
            let mut app = state(Language::English);
            app.workspace.create_space("Target".into(), Vec::new());
            let parent = from_context.then_some(iced::Point::new(40., 60.));
            let anchor =
                iced::Rectangle::new(iced::Point::new(46., 66.), iced::Size::new(220., 28.));
            app.space_menu = Some((
                0,
                Menu::AddProject {
                    parent,
                    anchor: Some(anchor),
                },
            ));
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            if escape {
                ui.tap_key(iced::keyboard::key::Named::Escape);
            } else {
                ui.point_at(iced::Point::new(1040., 680.));
                ui.simulate(iced_test::simulator::click());
            }
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            let expected = parent
                .filter(|_| escape)
                .map(|point| (0, Menu::Context(point)));
            assert_eq!(app.space_menu, expected);
            let _ = app.update(AppMessage::SpaceAddAnchor(0, parent, Some(anchor)));
            assert_eq!(app.space_menu, expected);
        }
    }
}

#[test]
fn space_context_menu_and_edit_form_delete_only_workspace_metadata() {
    use iced::{Event, mouse, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        for from_form in [false, true] {
            let directory = tempfile::tempdir().unwrap();
            let keep = directory.path().join("keep");
            let remove = directory.path().join("remove");
            std::fs::create_dir_all(&keep).unwrap();
            std::fs::create_dir_all(&remove).unwrap();
            std::fs::write(remove.join("source.rs"), "fn main() {}\n").unwrap();
            let mut app = state(language);
            app.workspace
                .create_space("Keep".into(), vec![keep.clone()]);
            app.workspace
                .create_space("Remove".into(), vec![remove.clone()]);
            app.workspace.spaces[0].collapsed = true;
            app.workspace.spaces[1].collapsed = true;
            let mut ui = iced_test::Simulator::with_size(settings(), (1280., 900.), app.view());
            let heading = ui
                .find(Id::new("space-group-1"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            ui.point_at(heading.center());
            ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Right,
            ))]);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.space_menu.map(|(index, _)| index), Some(1));
            assert!(app.workspace.spaces[1].collapsed);
            let mut ui = iced_test::Simulator::with_size(settings(), (1280., 900.), app.view());
            assert!(ui.find(Id::new("space-menu-delete")).is_ok());
            assert!(ui.find(Id::new("space-menu-edit")).is_ok());
            ui.click(Id::new(if from_form {
                "space-menu-edit"
            } else {
                "space-menu-delete"
            }))
            .unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            if from_form {
                assert!(app.space_menu.is_none());
                assert_eq!(app.space_draft.as_ref().unwrap().editing, Some(1));
                let mut ui = iced_test::Simulator::with_size(settings(), (1280., 900.), app.view());
                let delete = ui
                    .find(Id::new("space-delete"))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                let cancel = ui
                    .find(Id::new("space-cancel"))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!(delete.x + delete.width < cancel.x);
                let add = ui.find(Id::new("space-add-project")).unwrap().bounds();
                assert!((delete.x - add.x).abs() < 1.);
                ui.click(Id::new("space-delete")).unwrap();
                for message in ui.into_messages() {
                    let _ = app.update(message);
                }
            }
            assert_eq!(app.space_delete_confirmation, Some(1));
            assert_eq!(app.workspace.spaces.len(), 2);
            let mut ui = iced_test::Simulator::with_size(settings(), (1280., 900.), app.view());
            ui.tap_key(iced::keyboard::key::Named::Escape);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert!(app.space_delete_confirmation.is_none());
            assert_eq!(app.space_draft.is_some(), from_form);
            assert_eq!(app.workspace.spaces.len(), 2);
            let _ = app.update(AppMessage::Space(Message::RequestDelete(1)));
            let mut ui = iced_test::Simulator::with_size(settings(), (1280., 900.), app.view());
            ui.click(Id::new("space-confirm-delete")).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.workspace.spaces.len(), 1);
            assert_eq!(app.workspace.spaces[0].name, "Keep");
            assert_eq!(app.workspace.directory(), Some(&keep));
            assert!(app.space_draft.is_none());
            assert!(app.space_menu.is_none());
            assert!(app.workspace.spaces[0].collapsed);
            assert_eq!(
                std::fs::read_to_string(remove.join("source.rs")).unwrap(),
                "fn main() {}\n"
            );
            let restored: Workspace =
                serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
            assert_eq!(restored.spaces.len(), 1);
            assert_eq!(restored.directory(), Some(&keep));
        }
    }
}

#[test]
fn space_deletion_rejects_pending_actions_and_preserves_another_active_project() {
    let mut app = state(Language::English);
    app.workspace.create_space("Remove".into(), Vec::new());
    app.workspace
        .create_space("Keep".into(), vec![PathBuf::from("keep")]);
    app.workspace.spaces[1].collapsed = true;
    app.modules.git.git_actions.pending = true;
    let _ = app.update_space(Message::RequestDelete(0));
    let _ = app.update_space(Message::ConfirmDelete);
    assert_eq!(app.workspace.spaces.len(), 2);
    app.modules.git.git_actions.pending = false;
    let _ = app.update_space(Message::RequestDelete(0));
    let _ = app.update_space(Message::ConfirmDelete);
    assert_eq!(app.workspace.selected_space, Some(0));
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("keep")));
    assert!(app.workspace.spaces[0].collapsed);
    let _ = app.update_space(Message::RequestDelete(0));
    let _ = app.update_space(Message::ConfirmDelete);
    assert!(app.workspace.spaces.is_empty());
    assert!(app.workspace.directory().is_none());
}

#[test]
fn overflowing_space_list_keeps_its_scrollbar_at_the_sidebar_edge() {
    use iced::{Event, Point, mouse, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        for index in 0..12 {
            app.workspace.create_space(
                format!("Space {index}"),
                vec![PathBuf::from(format!("project-{index}"))],
            );
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        reveal_space_settings(&mut ui);
        let edit = ui
            .find(Id::new("edit-space-0"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let browser = ui.find(Id::new("project-browser")).unwrap().bounds();
        let sidebar_edge = browser.x + browser.width;
        assert!((sidebar_edge - theme::SIDEBAR_WIDTH).abs() < 0.5);
        let scrollbar_left = sidebar_edge - 10.;
        assert!(
            edit.x + edit.width <= scrollbar_left - theme::SIDEBAR_SCROLL_GAP - 12.,
            "{edit:?} overlaps the scrollbar lane at {scrollbar_left}",
        );
        ui.click(Id::new("edit-space-0")).unwrap();
        ui.point_at(Point::new(
            sidebar_edge - 1.,
            browser.y + browser.height - 2.,
        ));
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        assert!(
            ui.find(Id::new("space-group-0"))
                .unwrap()
                .visible_bounds()
                .is_none()
        );
        assert!(
            ui.into_messages()
                .any(|message| matches!(message, AppMessage::Space(Message::Edit(0))))
        );
    }
}

#[test]
fn dragging_spaces_preserves_selection_collapsed_state_and_saved_order() {
    use iced::{Event, Point, mouse, widget::Id};
    let mut app = state(Language::English);
    app.workspace
        .create_space("First".into(), vec!["first".into()]);
    app.workspace
        .create_space("Second".into(), vec!["second".into()]);
    app.workspace
        .create_space("Third".into(), vec!["third".into()]);
    app.workspace.select_project(0, 0);
    app.workspace.spaces[0].collapsed = true;
    let generation = app.generation;
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 920.), app.view());
    let first = ui
        .find(Id::new("space-group-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    ui.point_at(first.center());
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    let start = Point::new(first.center_x(), first.center_y() + 10.);
    ui.point_at(start);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: start })]);
    for index in 0..3 {
        assert!(
            ui.find(Id::from(format!("space-project-{index}-0")))
                .is_err()
        );
    }
    let third = ui
        .find(Id::new("space-group-2"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let end = Point::new(third.center_x(), third.y + third.height + 12.);
    ui.point_at(end);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: end }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    assert!(ui.find(Id::new("space-project-0-0")).is_err());
    assert!(ui.find(Id::new("space-project-1-0")).is_ok());
    assert!(ui.find(Id::new("space-project-2-0")).is_ok());
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [AppMessage::Space(Message::MoveSpace(0, 2))]
        ),
        "{messages:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.workspace.selected_space, Some(2));
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("first")));
    assert!(app.workspace.spaces[2].collapsed);
    assert_eq!(app.generation, generation);
    assert!(app.saving);
    let restored: Workspace =
        serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
    assert_eq!(
        restored
            .spaces
            .iter()
            .map(|space| space.name.as_str())
            .collect::<Vec<_>>(),
        ["Second", "Third", "First"]
    );
    assert_eq!(restored.directory(), Some(&PathBuf::from("first")));
    assert!(!restored.spaces[0].collapsed);
    assert!(!restored.spaces[1].collapsed);
    assert!(restored.spaces[2].collapsed);
    let before = serde_json::to_value(&app.workspace).unwrap();
    let _ = app.update_space(Message::MoveSpace(99, 0));
    assert_eq!(serde_json::to_value(&app.workspace).unwrap(), before);
}

#[test]
fn canceling_a_space_drag_restores_the_layout_and_leaves_pinned_projects_visible() {
    use iced::{Event, Point, keyboard::key::Named, mouse, widget::Id, window};

    let mut app = state(Language::English);
    app.workspace
        .create_space("First".into(), vec!["pinned".into(), "project".into()]);
    app.workspace.spaces[0].projects[0].pinned = true;
    app.workspace
        .create_space("Second".into(), vec!["hidden".into()]);
    app.workspace.spaces[1].collapsed = true;
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let heading = Id::new("space-group-0");
    let pinned = Id::new("space-project-0-0");
    let project = Id::new("space-project-0-1");
    let hidden = Id::new("space-project-1-0");
    let original = ui.find(project.clone()).unwrap().visible_bounds();

    for cancel in [
        None,
        Some(Event::Window(window::Event::Unfocused)),
        Some(Event::Mouse(mouse::Event::CursorLeft)),
    ] {
        let start = ui
            .find(heading.clone())
            .unwrap()
            .visible_bounds()
            .unwrap()
            .center();
        ui.point_at(start);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        assert_eq!(ui.find(project.clone()).unwrap().visible_bounds(), original);
        let end = Point::new(start.x, start.y + 10.);
        ui.point_at(end);
        ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: end })]);
        assert!(ui.find(project.clone()).is_err());
        assert!(ui.find(pinned.clone()).unwrap().visible_bounds().is_some());

        if let Some(event) = cancel {
            ui.simulate([event]);
        } else {
            ui.tap_key(Named::Escape);
        }
        ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        assert_eq!(ui.find(project.clone()).unwrap().visible_bounds(), original);
        assert!(ui.find(hidden.clone()).is_err());
    }
    assert!(ui.into_messages().next().is_none());
}

#[test]
fn command_click_project_group_can_move_and_remove_memberships() {
    use crate::i18n::Key;
    use iced::{Point, keyboard::Modifiers, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        app.workspace
            .preferences
            .disabled_modules
            .insert("git".into());
        let root = tempfile::tempdir().unwrap();
        let api = root.path().join("api");
        let web = root.path().join("web");
        std::fs::create_dir(&api).unwrap();
        std::fs::create_dir(&web).unwrap();
        app.workspace
            .create_space("Team".into(), vec![api.clone(), web.clone()]);
        app.workspace.create_space("Archive".into(), Vec::new());
        app.workspace.spaces[0].projects[1].pinned = true;
        app.workspace.select_project(0, 0);
        let id = iced::window::Id::unique();
        app.window_id = Some(id);
        let click = |app: &mut App, target: Id| {
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            ui.click(target).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
        };
        let click_label = |app: &mut App, label: String| {
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            ui.click(label).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
        };
        let _ = app.update(AppMessage::WindowModifiers(id, Modifiers::COMMAND));
        click(&mut app, Id::new("space-project-0-1"));
        assert_eq!(app.project_selection.as_ref().unwrap().len(), 2);
        assert_eq!(app.workspace.directory(), Some(&api));
        click(&mut app, Id::new("space-project-0-1"));
        assert_eq!(app.project_selection.as_ref().unwrap().len(), 1);
        click(&mut app, Id::new("space-project-0-1"));
        let _ = app.update(AppMessage::WindowModifiers(id, Modifiers::empty()));
        let _ = app.update(AppMessage::ProjectMenu(
            0,
            web.clone(),
            Point::new(80., 180.),
        ));
        let label = app.i18n.text(Key::ProjectMoveToSpace);
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let anchor = ui
            .find(Id::new("project-move-spaces"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        drop(ui);
        click_label(&mut app, label);
        let _ = app.update(AppMessage::ProjectDestinationsAnchor(
            0,
            web.clone(),
            Point::new(80., 180.),
            Some(anchor),
        ));
        click(&mut app, Id::new("project-destination-1"));
        assert_eq!(app.workspace.selected_space, Some(1));
        assert_eq!(app.workspace.directory(), Some(&api));
        assert!(app.workspace.spaces[0].projects.is_empty());
        assert!(app.workspace.spaces[1].projects[1].pinned);

        let _ = app.update(AppMessage::WindowModifiers(id, Modifiers::COMMAND));
        click(&mut app, Id::new("space-project-1-1"));
        let _ = app.update(AppMessage::WindowUnfocused(id));
        assert!(!app.project_modifiers.command());
        let _ = app.update(AppMessage::ProjectMenu(
            1,
            api.clone(),
            Point::new(80., 180.),
        ));
        click(&mut app, Id::new("remove-selected-projects"));
        assert_eq!(app.project_menu_page, ProjectMenuPage::ConfirmRemoval);
        let cancel = app.i18n.text(Key::Cancel);
        click_label(&mut app, cancel);
        assert_eq!(app.project_menu_page, ProjectMenuPage::Actions);
        assert_eq!(app.workspace.spaces[1].projects.len(), 2);
        click(&mut app, Id::new("remove-selected-projects"));
        click(&mut app, Id::new("remove-selected-projects"));
        assert!(app.workspace.spaces[1].projects.is_empty());
        assert!(app.workspace.directory().is_none());
        assert!(api.is_dir() && web.is_dir());
    }
}

#[test]
fn context_click_on_an_unselected_project_does_not_remove_the_group() {
    let mut app = state(Language::English);
    let api = PathBuf::from("api");
    let web = PathBuf::from("web");
    app.workspace
        .create_space("Main".into(), vec![api.clone(), web.clone()]);
    app.workspace
        .create_space("Other".into(), vec![web.clone()]);
    app.workspace.select_project(0, 0);
    let _ = app.update(AppMessage::ToggleProjectSelection(0, web.clone()));
    let _ = app.update(AppMessage::ProjectMenu(1, web, iced::Point::ORIGIN));
    assert_eq!(app.project_menu_selection().unwrap().len(), 1);
    let _ = app.update(AppMessage::RemoveProjectFromSpace);
    assert!(app.workspace.spaces[1].projects.is_empty());
    assert_eq!(app.workspace.spaces[0].projects.len(), 2);
    assert_eq!(app.workspace.directory(), Some(&api));
}

#[test]
fn sidebar_switches_views_collapses_spaces_and_shares_project_pins() {
    use crate::i18n::Key;
    use iced::{Event, Point, mouse, widget::Id};

    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        app.workspace
            .create_space("Work".into(), vec!["alpha".into(), "gamma".into()]);
        app.workspace
            .create_space("Home".into(), vec!["beta".into()]);
        app.workspace.preferences.spaces_sidebar_width =
            crate::domain::workspace::Preferences::MIN_SPACES_SIDEBAR_WIDTH;
        let click = |app: &mut App, id| {
            let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
            ui.click(Id::new(id)).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
        };
        click(&mut app, "collapse-all-spaces");
        assert!(app.workspace.spaces.iter().all(|space| space.collapsed));
        assert_eq!(app.workspace.directory(), Some(&PathBuf::from("beta")));
        click(&mut app, "toggle-all-projects");
        assert!(app.show_all_projects);
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        assert!(ui.find(Id::new("space-group-0")).is_err());
        let first = ui.find(Id::new("all-project-0-0")).unwrap().bounds();
        let last = ui.find(Id::new("all-project-0-1")).unwrap().bounds();
        let drop = Point::new(last.center_x(), last.y + last.height - 1.);
        ui.point_at(first.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        ui.point_at(drop);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: drop }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(
                messages.as_slice(),
                [AppMessage::Space(Message::MoveInAllProjects(0, 2))]
            ),
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.workspace.all_projects(), [(1, 0), (0, 1), (0, 0)]);

        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let row = ui.find(Id::new("all-project-0-0")).unwrap().bounds();
        ui.point_at(row.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(app.i18n.text(Key::PinProject)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert_eq!(app.workspace.all_projects()[0], (0, 0));

        click(&mut app, "expand-all-spaces");
        assert!(!app.show_all_projects);
        assert!(app.workspace.spaces.iter().all(|space| !space.collapsed));
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let pinned = ui.find(Id::new("space-project-0-0")).unwrap().bounds();
        let group = ui.find(Id::new("space-group-0")).unwrap().bounds();
        assert!(pinned.y < group.y);
        assert_eq!(app.workspace.spaces[0].projects[0].name, "alpha");
    }
}

#[test]
fn header_opens_the_space_project_list_and_both_sidebar_menus() {
    use crate::i18n::Key;
    use iced::{Event, keyboard::key::Named, mouse, widget::Id};

    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        app.workspace
            .create_space("Work".into(), vec!["api".into(), "web".into()]);
        app.workspace
            .create_space("Home".into(), vec!["docs".into()]);
        app.workspace.select_project(0, 0);
        app.workspace.spaces[0].projects[1].pinned = true;
        let size = (1080., 720.);
        let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
        let control = Id::new("workspace-heading-space");
        let anchor = ui.find(control.clone()).unwrap().visible_bounds().unwrap();
        ui.click(control.clone()).unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            matches!(messages.as_slice(), [AppMessage::OpenHeaderProjects]),
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        let _ = app.update(AppMessage::HeaderProjectsAnchor(0, Some(anchor)));
        let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
        let pinned = ui.find(Id::new("header-project-1")).unwrap().bounds();
        assert!(pinned.y >= anchor.y + anchor.height);
        assert!(ui.find(Id::new("header-project-2")).is_err());
        ui.tap_key(Named::Escape);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.header_projects.is_none());

        let _ = app.update(AppMessage::HeaderProjectsAnchor(0, Some(anchor)));
        let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
        ui.click(Id::new("header-project-1")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.header_projects.is_none());
        assert_eq!(app.workspace.directory(), Some(&PathBuf::from("web")));

        for (id, key) in [
            (control, Key::EditSpace),
            (Id::new("workspace-heading-project"), Key::UnpinProject),
        ] {
            let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
            let bounds = ui.find(id).unwrap().visible_bounds().unwrap();
            ui.point_at(bounds.center());
            ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Right,
            ))]);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
            assert!(ui.find(app.i18n.text(key)).is_ok());
            drop(ui);
            let _ = app.update(AppMessage::DismissDialog);
        }
    }
}

#[test]
fn right_clicking_a_scrolled_header_project_opens_its_context_menu() {
    use iced::{Event, keyboard::key::Named, mouse, widget::Id};

    let mut app = state(Language::English);
    app.workspace.create_space(
        "Work".into(),
        (0..20)
            .map(|index| format!("project-{index:02}").into())
            .collect(),
    );
    let size = (1080., 720.);
    let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
    let anchor = ui
        .find(Id::new("workspace-heading-space"))
        .unwrap()
        .visible_bounds();
    drop(ui);
    let _ = app.update(AppMessage::HeaderProjectsAnchor(0, anchor));

    let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
    let first = ui
        .find(Id::new("header-project-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let last = Id::new("header-project-19");
    assert!(ui.find(last.clone()).unwrap().visible_bounds().is_none());
    ui.point_at(first.center());
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels { x: 0., y: -1000. },
    })]);
    let point = ui.find(last).unwrap().visible_bounds().unwrap().center();
    ui.point_at(point);
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Right,
    ))]);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(), [AppMessage::ProjectMenu(0, path, anchor)]
        if path == &PathBuf::from("project-19") && *anchor == point),
        "{messages:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert!(app.header_projects.is_some());

    let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
    assert!(ui.find(Id::new("header-project-0")).is_ok());
    assert!(ui.find(Id::new("toggle-project-pin")).is_ok());
    ui.tap_key(Named::Escape);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.project_menu.is_none());
    assert!(app.header_projects.is_some());

    let _ = app.update(AppMessage::ProjectMenu(0, "project-19".into(), point));
    let mut ui = iced_test::Simulator::with_size(settings(), size, app.view());
    ui.click(Id::new("toggle-project-pin")).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.workspace.spaces[0].projects[19].pinned);
    assert!(app.header_projects.is_some());
    assert_eq!(
        app.workspace.directory(),
        Some(&PathBuf::from("project-00"))
    );
}

fn reveal_space_settings(ui: &mut iced_test::Simulator<AppMessage, iced::Theme>) {
    use iced::{Event, mouse, widget::Id, window};
    let heading = ui
        .find(Id::new("space-group-0"))
        .unwrap()
        .visible_bounds()
        .unwrap()
        .center();
    ui.point_at(heading);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: heading,
    })]);
    ui.simulate([Event::Window(window::Event::RedrawRequested(
        std::time::Instant::now() + theme::SPACE_ACTION_TRANSITION,
    ))]);
}

#[test]
fn space_actions_slide_in_and_leave_no_gap_when_hidden() {
    use iced::{Event, Point, mouse, widget::Id, window};
    use std::time::Instant;

    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".into(), vec!["web".into()]);
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let heading = ui
        .find(Id::new("space-group-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let count = |ui: &mut iced_test::Simulator<AppMessage, iced::Theme>| {
        ui.find(Id::new("space-project-count-0"))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let gear = |ui: &mut iced_test::Simulator<AppMessage, iced::Theme>| {
        ui.find(Id::new("edit-space-0"))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let arrow = |ui: &mut iced_test::Simulator<AppMessage, iced::Theme>| {
        ui.find(Id::new("space-chevron-0"))
            .unwrap()
            .visible_bounds()
    };
    assert!(arrow(&mut ui).is_none());
    let plus = ui
        .find(Id::new("new-space"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let idle_name = ui
        .find(Id::new("space-name-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let idle_count = count(&mut ui);
    assert!((heading.x + heading.width - idle_count.x - idle_count.width - 8.).abs() < 1.);

    let hover = heading.center();
    ui.point_at(hover);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: hover })]);
    let now = Instant::now();
    let half = Event::Window(window::Event::RedrawRequested(
        now + theme::SPACE_ACTION_TRANSITION / 2,
    ));
    ui.simulate([half]);
    let middle_count = count(&mut ui);
    let middle_gear = gear(&mut ui);
    ui.simulate([Event::Window(window::Event::RedrawRequested(
        now + theme::SPACE_ACTION_TRANSITION,
    ))]);
    let open_count = count(&mut ui);
    let open_gear = gear(&mut ui);
    assert!((plus.center_x() - open_gear.center_x()).abs() < 0.1);
    let open_arrow = arrow(&mut ui).unwrap();
    let open_name = ui
        .find(Id::new("space-name-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert!(open_arrow.x >= heading.x);
    assert!(open_name.x > idle_name.x);
    assert!(open_count.x < idle_count.x);
    if !crate::app::windows::reduce_motion() {
        assert!(open_count.x < middle_count.x && middle_count.x < idle_count.x);
        assert!(open_gear.x < middle_gear.x);
    }

    let outside = Point::new(-1., -1.);
    ui.point_at(outside);
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: outside,
    })]);
    ui.simulate([Event::Window(window::Event::RedrawRequested(
        Instant::now() + theme::SPACE_ACTION_TRANSITION,
    ))]);
    assert_eq!(count(&mut ui), idle_count);
    assert!(arrow(&mut ui).is_none());

    reveal_space_settings(&mut ui);
    ui.click(Id::new("space-chevron-0")).unwrap();
    assert!(
        ui.into_messages()
            .any(|message| matches!(message, AppMessage::ToggleSpace(0)))
    );
}

#[test]
fn dragging_a_pinned_project_moves_it_to_a_collapsed_space_and_preserves_the_open_project() {
    use iced::{Event, mouse, widget::Id};
    let mut app = state(Language::English);
    app.workspace
        .create_space("Source".into(), vec!["web".into(), "api".into()]);
    app.workspace.create_space("Destination".into(), Vec::new());
    app.workspace.spaces[0].projects[0].pinned = true;
    app.workspace.select_project(0, 0);
    app.workspace.spaces[1].collapsed = true;
    let generation = app.generation;
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let source = ui
        .find(Id::new("space-project-0-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let target = ui
        .find(Id::new("space-group-1"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    ui.point_at(source.center());
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    let target = target.center() - iced::Vector::new(0., source.height);
    ui.point_at(target);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: target }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(), [AppMessage::Space(Message::DropProject { source: 0, target: 1, path, before: None })] if path == &PathBuf::from("web"))
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.generation, generation);
    assert!(app.saving);
    assert!(!app.workspace.spaces[1].collapsed);
    let restored: Workspace =
        serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
    assert_eq!(restored.selected_space, Some(1));
    assert_eq!(restored.directory(), Some(&PathBuf::from("web")));
    assert!(restored.spaces[1].projects[0].pinned);
    assert_eq!(restored.spaces[0].projects.len(), 1);
}

#[test]
fn dragging_between_project_rows_inserts_at_the_chosen_position() {
    use iced::{Event, Point, mouse, widget::Id};

    let mut app = state(Language::English);
    app.workspace
        .create_space("Source".into(), vec!["web".into()]);
    app.workspace
        .create_space("Destination".into(), vec!["first".into(), "last".into()]);
    app.workspace.select_project(0, 0);
    for (source_id, target_id, after) in [
        ("space-project-0-0", "space-project-1-1", false),
        ("space-project-1-1", "space-project-1-2", true),
    ] {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let start = ui
            .find(Id::new(source_id))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let last = ui
            .find(Id::new(target_id))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let compacted_center = last.center_y() - start.height;
        let end = Point::new(
            last.center_x() + 10.,
            compacted_center + if after { 3. } else { -3. },
        );
        ui.point_at(start.center());
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        ui.point_at(end);
        ui.simulate([Event::Mouse(mouse::Event::CursorMoved { position: end })]);
        // A release without a move event must keep the position shown during the drag.
        ui.point_at(Point::new(
            end.x,
            compacted_center + if after { -3. } else { 3. },
        ));
        ui.simulate([Event::Mouse(mouse::Event::ButtonReleased(
            mouse::Button::Left,
        ))]);
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(
            if after {
                matches!(
                    messages.as_slice(),
                    [AppMessage::Space(Message::MoveProject(Some(1), 1, 2))]
                )
            } else {
                matches!(
                    messages.as_slice(),
                    [AppMessage::Space(Message::DropProject {
                        source: 0,
                        target: 1,
                        ..
                    })]
                )
            },
            "{messages:?}"
        );
        for message in messages {
            let _ = app.update(message);
        }
        let order: Vec<_> = app.workspace.spaces[1]
            .projects
            .iter()
            .map(|project| project.name.as_str())
            .collect();
        if after {
            assert_eq!(order, ["first", "last", "web"]);
        } else {
            assert_eq!(order, ["first", "web", "last"]);
            assert!(app.workspace.spaces[0].projects.is_empty());
        }
        assert_eq!(app.workspace.directory(), Some(&PathBuf::from("web")));
    }
}

#[test]
fn dragging_a_project_to_a_space_with_the_same_folder_cancels_the_move() {
    use iced::{Event, mouse, widget::Id};
    let mut app = state(Language::English);
    app.workspace
        .create_space("Source".into(), vec!["web".into()]);
    app.workspace
        .create_space("Destination".into(), vec!["web".into()]);
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let source = ui
        .find(Id::new("space-project-0-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let target = ui
        .find(Id::new("space-group-1"))
        .unwrap()
        .visible_bounds()
        .unwrap()
        .center();
    let target = target - iced::Vector::new(0., source.height);
    ui.point_at(source.center());
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    ui.point_at(target);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: target }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
    assert!(ui.into_messages().next().is_none());
}

#[test]
fn dragging_a_project_keeps_hover_actions_hidden() {
    use iced::{Event, Point, mouse, widget::Id, window};
    use std::time::Instant;

    let mut app = state(Language::English);
    app.workspace
        .create_space("Source".into(), vec!["web".into()]);
    app.workspace
        .create_space("Destination".into(), vec!["api".into()]);
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let source = ui
        .find(Id::new("space-project-0-0"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let target = ui
        .find(Id::new("space-group-1"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let add = ui
        .find(add_project_id(1, false))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let count_id = Id::new("space-project-count-1");
    let before = ui.find(count_id.clone()).unwrap().visible_bounds().unwrap();

    ui.point_at(source.center());
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    let now = Instant::now();
    for (index, bounds) in [target, add].into_iter().enumerate() {
        let now = now + index as u32 * 3 * theme::SPACE_ACTION_TRANSITION;
        let position = Point::new(bounds.center_x(), bounds.center_y());
        ui.point_at(position);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position }),
            Event::Window(window::Event::RedrawRequested(now)),
            Event::Window(window::Event::RedrawRequested(
                now + 2 * theme::SPACE_ACTION_TRANSITION,
            )),
        ]);
        assert_eq!(
            ui.find(count_id.clone()).unwrap().visible_bounds().unwrap(),
            before
        );
    }
    assert!(ui.into_messages().next().is_none());
}

#[test]
fn archive_actions_restore_projects_and_spaces_from_settings() {
    use iced::{Event, mouse, widget::Id};
    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".into(), vec!["api".into(), "web".into()]);

    for (target, action) in [
        ("space-project-0-0", "project-menu-archive"),
        ("space-group-0", "space-menu-archive"),
    ] {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let point = ui
            .find(Id::new(target))
            .unwrap()
            .visible_bounds()
            .unwrap()
            .center();
        ui.point_at(point);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.spaces_sidebar_menu.is_none());
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.click(Id::new(action)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
    }
    assert!(app.workspace.all_projects().is_empty());
    assert_eq!(
        app.workspace.archived_spaces[0].archived_projects[0].name,
        "api"
    );

    for (action, all_projects) in [
        ("spaces-menu-switch", true),
        ("spaces-menu-switch", false),
        ("spaces-menu-archive", false),
    ] {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::new(if app.show_all_projects {
                "all-projects-browser"
            } else {
                "project-browser"
            }))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(iced::Point::new(
            bounds.center_x(),
            bounds.y + bounds.height - 40.,
        ));
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Right,
        ))]);
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.spaces_sidebar_menu.is_some());
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        assert!(ui.find(Id::new("spaces-menu-new")).is_ok());
        ui.click(Id::new(action)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert_eq!(app.show_all_projects, all_projects);
        assert!(app.spaces_sidebar_menu.is_none());
    }
    assert_eq!(app.settings_tab, super::super::SettingsTab::Archive);
    assert!(app.windows.settings.is_some());

    for action in ["restore-space-0", "restore-project-0-0"] {
        let mut ui = iced_test::Simulator::with_size(
            settings(),
            (920., 720.),
            crate::ui::screens::settings::view(&app),
        );
        ui.click(Id::new(action)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
    }
    assert!(app.workspace.archived_spaces.is_empty());
    assert!(app.workspace.spaces[0].archived_projects.is_empty());
    assert_eq!(app.workspace.all_projects().len(), 2);
    assert_eq!(
        app.workspace.directory().map(PathBuf::as_path),
        Some(std::path::Path::new("web"))
    );
}

#[test]
fn the_empty_space_form_has_a_full_width_add_project_button() {
    use iced::widget::Id;
    let mut app = state(Language::English);
    app.workspace.create_space("Empty".into(), Vec::new());
    let _ = app.update_space(Message::Edit(0));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    let name = ui.find(Id::new("space-name")).unwrap().bounds();
    let add = ui.find(Id::new("space-add-project")).unwrap().bounds();
    assert_eq!(add.x, name.x);
    assert_eq!(add.width, name.width);
}

fn press(
    ui: &mut iced_test::Simulator<AppMessage, iced::Theme>,
    key: iced::keyboard::key::Named,
    mods: iced::keyboard::Modifiers,
) {
    let mut event = iced_test::simulator::press_key(iced::keyboard::Key::Named(key), None);
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. }) = &mut event {
        *modifiers = mods;
    }
    ui.simulate([event]);
}

#[test]
fn header_and_sidebar_expose_project_and_space_menus_from_the_keyboard() {
    use iced::{
        keyboard::{Modifiers, key::Named::*},
        widget::Id,
    };
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        app.workspace.create_space(
            "Team".into(),
            (0..22).map(|i| format!("api{i:02}").into()).collect(),
        );
        app.workspace.preferences.show_spaces_sidebar = true;
        fn view(app: &App) -> iced_test::Simulator<'_, AppMessage, iced::Theme> {
            iced_test::Simulator::with_size(settings(), (1080., 720.), app.view())
        }
        let mut ui = view(&app);
        press(&mut ui, F6, Modifiers::SHIFT);
        ui.tap_key(Enter);
        let anchor = ui
            .find(Id::new("workspace-heading-space"))
            .unwrap()
            .visible_bounds();
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [AppMessage::OpenHeaderProjects]),
            "{messages:?}"
        );
        let _ = app.update(AppMessage::HeaderProjectsAnchor(0, anchor));
        let mut ui = view(&app);
        ui.tap_key(End);
        assert!(
            ui.find(Id::new("header-project-21"))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        press(&mut ui, F10, Modifiers::SHIFT);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(),[AppMessage::ProjectMenu(0,path,point)] if path==&PathBuf::from("api21") && point.y < 720.),
            "{messages:?}"
        );
        let _ = app.update(AppMessage::CloseHeaderProjects);
        let mut ui = view(&app);
        press(&mut ui, F6, Modifiers::SHIFT);
        ui.tap_key(ArrowRight);
        press(&mut ui, F10, Modifiers::SHIFT);
        assert!(
            ui.into_messages()
                .any(|e| matches!(e, AppMessage::ProjectMenu(0, _, _)))
        );
        let mut ui = view(&app);
        ui.tap_key(F6);
        press(&mut ui, Tab, Modifiers::SHIFT);
        press(&mut ui, F10, Modifiers::SHIFT);
        assert!(
            ui.into_messages()
                .any(|e| matches!(e, AppMessage::Space(Message::SidebarMenu(Some(_)))))
        );
    }
}

#[test]
fn sidebar_keyboard_selection_and_reordering_respect_pins_and_custom_shortcuts() {
    use crate::domain::shortcuts::{Binding, Command};
    use iced::keyboard::{Modifiers, key::Named::*};
    let mut app = state(Language::English);
    app.workspace
        .create_space("Team".into(), vec!["api".into(), "web".into(), "z".into()]);
    app.workspace
        .create_space("Home".into(), vec!["docs".into()]);
    app.workspace.select_project(0, 0);
    app.workspace.preferences.show_spaces_sidebar = true;
    let combo = Modifiers::SHIFT | Modifiers::ALT;
    let keys = |app: &App, steps: usize, key, mods| {
        let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
        ui.tap_key(F6);
        for _ in 0..steps {
            ui.tap_key(ArrowDown);
        }
        press(&mut ui, key, mods);
        ui.into_messages().collect::<Vec<_>>()
    };
    let messages = keys(&app, 2, Space, Modifiers::NONE);
    assert!(
        matches!(messages.as_slice(),[AppMessage::ToggleProjectSelection(0,path)] if path==&PathBuf::from("web")),
        "{messages:?}"
    );
    for event in messages {
        let _ = app.update(event);
    }
    assert_eq!(app.project_selection.take().unwrap().len(), 2);
    app.workspace.spaces[0].projects[1].pinned = true;
    let messages = keys(&app, 2, ArrowDown, combo);
    assert!(
        matches!(
            messages.as_slice(),
            [AppMessage::Space(Message::ReorderRow(0, Some(0), true))]
        ),
        "{messages:?}"
    );
    for event in messages {
        let _ = app.update(event);
    }
    assert_eq!(app.workspace.selected_project, Some(2));
    assert_eq!(app.workspace.directory(), Some(&PathBuf::from("api")));
    assert_eq!(app.workspace.spaces[0].projects[1].name, "z");
    let messages = keys(&app, 1, ArrowDown, combo);
    for event in messages {
        let _ = app.update(event);
    }
    assert_eq!(app.workspace.selected_space, Some(1));
    let _ = app.update(AppMessage::ToggleAllProjects);
    let original = app.workspace.all_projects();
    for event in keys(&app, 0, ArrowDown, combo) {
        let _ = app.update(event);
    }
    assert_eq!(app.workspace.all_projects(), original);
    for event in keys(&app, 1, ArrowDown, combo) {
        let _ = app.update(event);
    }
    assert_eq!(app.workspace.all_projects()[2], original[1]);
    app.workspace
        .preferences
        .shortcuts
        .assign(
            Command::GoToFile,
            Binding {
                key: "ArrowUp".into(),
                alt: true,
                shift: true,
                control: false,
                super_key: false,
            },
        )
        .unwrap();
    assert!(
        !keys(&app, 2, ArrowUp, combo)
            .iter()
            .any(|event| matches!(event, AppMessage::Space(Message::ReorderRow(..))))
    );
}

#[tokio::test]
async fn keyboard_pinned_projects_keep_focus_order_and_membership_across_sidebar_views() {
    use crate::app::tabs::tests::WorkspaceKeyboard;
    use iced::keyboard::{Modifiers, key::Named::*};
    let mut app = state(Language::English);
    app.save_blocked = true;
    app.workspace.preferences.show_spaces_sidebar = true;
    app.workspace
        .create_space("Team".into(), vec!["api".into(), "docs".into()]);
    app.workspace
        .create_space("Web".into(), vec!["blog".into(), "client".into()]);
    for (space, project) in [(0, 0), (1, 0), (1, 1)] {
        app.workspace.spaces[space].projects[project].pinned = true;
        app.workspace.spaces[space].collapsed = true;
    }
    app.workspace.select_project(1, 0);
    let mut ui = WorkspaceKeyboard::new().await;
    let combo = Modifiers::ALT | Modifiers::SHIFT;
    let key = WorkspaceKeyboard::key;
    let _ = ui.keys(&app, &[key(F6, Modifiers::NONE)]);
    for (down, expected) in [
        (true, [(1, 0), (0, 0), (1, 1), (0, 1)]),
        (true, [(1, 0), (1, 1), (0, 0), (0, 1)]),
        (true, [(1, 0), (1, 1), (0, 0), (0, 1)]),
        (false, [(1, 0), (0, 0), (1, 1), (0, 1)]),
    ] {
        let events = ui.keys(&app, &[key(if down { ArrowDown } else { ArrowUp }, combo)]);
        assert!(
            matches!(
                events.as_slice(),
                [AppMessage::Space(Message::ReorderRow(0, Some(0), _))]
            ),
            "{events:?}"
        );
        let task = app.update(events.into_iter().next().unwrap());
        ui.expect_focus(&app, task, "space:0:project:0").await;
        assert_eq!(app.workspace.all_projects(), expected);
        assert_eq!(app.workspace.directory(), Some(&PathBuf::from("blog")));
    }
    let before = app.workspace.all_projects();
    let _ = app.update(AppMessage::ToggleAllProjects);
    assert_eq!(app.workspace.all_projects(), before);
    let mut ui = WorkspaceKeyboard::new().await;
    let events = ui.keys(
        &app,
        &[
            key(F6, Modifiers::NONE),
            key(ArrowDown, Modifiers::NONE),
            key(ArrowUp, combo),
        ],
    );
    assert!(
        matches!(
            events.as_slice(),
            [AppMessage::Space(Message::ReorderRow(0, Some(0), false))]
        ),
        "{events:?}"
    );
    let task = app.update(events.into_iter().next().unwrap());
    ui.expect_focus(&app, task, "space:0:project:0").await;
    assert_eq!(
        app.workspace.all_projects(),
        [(0, 0), (1, 0), (1, 1), (0, 1)]
    );
}

#[test]
fn keyboard_compact_space_form_reveals_each_project_and_keeps_actions_visible() {
    use iced::{keyboard::key::Named::*, widget::Id};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = state(language);
        app.workspace.create_space(
            "Team".into(),
            (0..12)
                .map(|index| format!("project-{index}").into())
                .collect(),
        );
        let _ = app.update_space(Message::Edit(0));
        let mut ui = iced_test::Simulator::with_size(settings(), (540., 360.), app.view());
        for (key, id) in [
            (Tab, "space-name"),
            (Tab, "space-remove-project-0"),
            (End, "space-remove-project-11"),
            (Home, "space-remove-project-0"),
            (End, "space-remove-project-11"),
            (Tab, "space-add-project"),
            (Tab, "space-delete"),
            (Tab, "space-archive"),
            (Tab, "space-cancel"),
            (Tab, "space-create"),
        ] {
            ui.tap_key(key);
            for target in [id, "space-create"] {
                let field = ui.find(Id::new(target)).unwrap();
                let bounds = field.bounds();
                let visible = field
                    .visible_bounds()
                    .unwrap_or_else(|| panic!("{language:?} {target} after {key:?}"));
                assert!(
                    visible.width >= 32.
                        && visible.height >= bounds.height - 0.1
                        && visible.y + visible.height <= 360.,
                    "{language:?} {target} after {key:?}: {visible:?} of {bounds:?}"
                );
            }
        }
        ui.tap_key(Enter);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [AppMessage::Space(Message::Create)]),
            "{messages:?}"
        );
    }
}

#[test]
fn keyboard_moves_draft_folders_without_touching_the_saved_space() {
    use iced::{
        keyboard::{Modifiers, key::Named::*},
        widget::Id,
    };
    let mut app = state(Language::Russian);
    app.workspace
        .create_space("Team".into(), vec!["api".into(), "web".into()]);
    let _ = app.update_space(Message::Edit(0));
    let mut ui = iced_test::Simulator::with_size(settings(), (1080., 720.), app.view());
    ui.click(Id::new("space-name")).unwrap();
    ui.tap_key(Tab);
    press(&mut ui, ArrowDown, Modifiers::SHIFT | Modifiers::ALT);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, AppMessage::Space(Message::MoveProject(None, 0, 1)))),
        "{messages:?}"
    );
    for event in messages {
        let _ = app.update(event);
    }
    assert_eq!(
        app.space_draft.as_ref().unwrap().directories[0],
        PathBuf::from("web")
    );
    let _ = app.update_space(Message::Cancel);
    assert_eq!(app.workspace.spaces[0].projects[0].name, "api");
}
