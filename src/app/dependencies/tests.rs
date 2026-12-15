use super::*;
use crate::i18n::{I18n, Language};
use iced::{futures::StreamExt, widget::Id};
use std::{fs, rc::Rc};

async fn finish(app: &mut App, task: Task<Message>) {
    if let Some(mut stream) = iced_test::runtime::task::into_stream(task) {
        while let Some(action) = stream.next().await {
            if let iced_test::runtime::Action::Output(message @ Message::Dependencies(_)) = action {
                let _ = app.update(message);
            }
        }
    }
}

#[tokio::test]
async fn the_toolbar_loads_local_dependencies_and_follows_project_switches() {
    let fixture = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(fixture.path()).unwrap();
    let python = root.join("python");
    let javascript = root.join("javascript");
    for directory in [&python, &javascript] {
        fs::create_dir(directory).unwrap();
    }
    fs::write(python.join("requirements.txt"), "django==5.2.1\n").unwrap();
    fs::write(
        javascript.join("package.json"),
        r#"{"name":"javascript","dependencies":{"svelte":"^5"}}"#,
    )
    .unwrap();
    fs::write(
        javascript.join("package-lock.json"),
        r#"{"packages":{"node_modules/svelte":{"version":"5.41.0"}}}"#,
    )
    .unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.save_blocked = true;
    app.workspace
        .create_space("Projects".into(), vec![python, javascript]);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 820.), app.view());
    ui.click(Id::new("file-panel-dependencies")).unwrap();
    let click = ui
        .into_messages()
        .find(|message| matches!(message, Message::ToggleFilePanel(FilePanel::Dependencies)))
        .unwrap();
    let task = app.update(click);
    finish(&mut app, task).await;
    let graph = app.dependencies.graph.as_ref().unwrap();
    assert!(
        graph
            .packages
            .values()
            .any(|package| package.name == "django" && package.version == "5.2.1")
    );

    let _ = app.update(Message::SelectProject(0, 1));
    assert_eq!(app.file_panel, FilePanel::Dependencies);
    assert!(app.file_panel_visible);
    assert!(app.dependencies.graph.is_none());
    let task = app.update(Message::Dependencies(Event::Refresh));
    finish(&mut app, task).await;
    let graph = app.dependencies.graph.as_ref().unwrap();
    assert!(
        graph
            .packages
            .values()
            .any(|package| package.name == "svelte")
    );
    assert!(
        graph
            .packages
            .values()
            .all(|package| package.name != "django")
    );
    let _ = app.update(Message::Dependencies(Event::Search("svel".into())));
    app.workspace.preferences.file_panel_width =
        crate::domain::workspace::Preferences::MIN_FILE_PANEL_WIDTH;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        app.i18n = Rc::new(I18n::new(language));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 820.), app.view());
        let panel = ui
            .find(Id::new("project-files-panel"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let name = ui.find("svelte").unwrap().visible_bounds().unwrap();
        let version = ui.find("5.41.0").unwrap().visible_bounds().unwrap();
        assert!(name.x >= panel.x && name.x < version.x);
        assert!(version.x + version.width <= panel.x + panel.width);
    }
    {
        use iced::keyboard::key::Named;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 820.), app.view());
        ui.click(Id::new("dependency-search")).unwrap();
        ui.tap_key(Named::ArrowDown);
        ui.tap_key(Named::Enter);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(messages.iter().any(|m|matches!(m,Message::Dependencies(Event::Select(id)) if app.dependencies.graph.as_ref().unwrap().packages[id].name=="svelte")), "{messages:?}");
        assert!(!messages.iter().any(|m| matches!(
            m,
            Message::Dependencies(Event::Manage(_) | Event::FirstResult)
        )));
    }
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 820.), app.view());
    ui.click(Id::new("dependency-search-clear")).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.dependencies.query.is_empty());
}
