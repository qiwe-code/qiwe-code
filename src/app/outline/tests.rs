use super::*;
use crate::{
    domain::workspace::Workspace,
    i18n::{I18n, Language},
    ui::code::Document,
};
use std::rc::Rc;

#[tokio::test]
async fn bookmarks_and_outline_follow_project_and_active_line() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    let root = PathBuf::from("/tmp/outline");
    app.workspace
        .create_space("Work".into(), vec![root.clone(), "/tmp/other".into()]);
    app.workspace.select_project(0, 0);
    app.tree.insert(
        root.clone(),
        ["page.tsx", "layout.tsx", "README.md"]
            .into_iter()
            .map(|name| crate::domain::workspace::FileEntry {
                path: root.join(name),
                name: name.into(),
                directory: false,
            })
            .collect(),
    );
    let path = root.join("page.tsx");
    let _ = app.open_file(path.clone());
    let source = "export const metadata = {\n  title: 'Home',\n  robots: true\n};\nexport function LoginPage(){\n  return <Login/>\n}";
    let _ = app.finish_preview(app.preview().id, Ok(Document::new(source.into(), "tsx")));
    let _ = app.update(Message::SelectFilePanel(FilePanel::Structure));
    let request = app.outline.request;
    let _ = app.update(Message::Outline(Event::Loaded(
        request,
        outline::parse(&path, source),
    )));
    let _ = app.update(Message::Outline(Event::Loaded(request + 1, Vec::new())));
    assert_eq!(app.outline.items.len(), 5);
    assert_eq!(app.lower_file_panel(), Some(FilePanel::Structure));
    render(&app, "structure");
    use iced::keyboard::key::Named;
    let actions = from_filter(&app, &[Named::ArrowDown, Named::ArrowRight, Named::Enter]);
    assert!(matches!(actions.as_slice(), [Event::Go(1)]), "{actions:?}");
    let actions = from_filter(&app, &[Named::ArrowDown, Named::ArrowLeft]);
    assert!(
        matches!(actions.as_slice(), [Event::Fold(0)]),
        "{actions:?}"
    );
    let _ = app.update(Message::Outline(Event::Go(3)));
    assert_eq!(app.bookmark_target().unwrap().1, 4);
    let _ = app.update(Message::Outline(Event::Toggle));
    let _ = app.update(Message::SelectFilePanel(FilePanel::Bookmarks));
    for event in [
        Event::Rename(0),
        Event::Label("Login page".into()),
        Event::Apply,
    ] {
        let _ = app.update(Message::Outline(event));
    }
    assert_eq!(app.lower_file_panel(), Some(FilePanel::Bookmarks));
    render(&app, "bookmarks");
    let actions = from_filter(&app, &[Named::ArrowDown, Named::ArrowRight, Named::Space]);
    assert!(
        matches!(actions.as_slice(), [Event::Rename(0)]),
        "{actions:?}"
    );
    let _ = app.update(Message::Outline(Event::Rename(0)));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1140., 720.), app.view());
    ui.click(iced::widget::Id::new("bookmark-label")).unwrap();
    ui.tap_key(Named::Escape);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(app.outline.editing.is_none());
    let stored = serde_json::to_vec(&app.workspace).unwrap();
    app.workspace = serde_json::from_slice::<Workspace>(&stored).unwrap();
    assert_eq!(app.bookmarks()[0].label, "Login page");
    assert_eq!(app.bookmarks()[0].line, 4);
    let _ = app.jump_to_symbol(
        path,
        Position {
            line: 0,
            character: 0,
        },
    );
    assert_eq!(app.bookmark_target().unwrap().1, 0);
    let _ = app.update(Message::Outline(Event::Go(0)));
    assert_eq!(app.bookmark_target().unwrap().1, 4);
    app.workspace.select_project(0, 1);
    assert!(app.bookmarks().is_empty());
    app.workspace.select_project(0, 0);
    let _ = app.update(Message::Outline(Event::Toggle));
    assert!(app.bookmarks().is_empty());
}

#[tokio::test]
async fn keyboard_outline_and_markdown_bookmarks_focus_the_editor_at_the_requested_line() {
    use crate::{app::tabs::tests::WorkspaceKeyboard, domain::workspace::MarkdownViewMode};
    use iced::keyboard::{Modifiers, key::Named::*};

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.save_blocked = true;
    app.workspace
        .preferences
        .disabled_modules
        .insert("git".into());
    app.workspace.preferences.markdown_view_mode = MarkdownViewMode::Preview;
    let root = PathBuf::from("project");
    let source = root.join("lib.rs");
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    let _ = app.open_file(source.clone());
    let id = app.preview().id;
    let text = "fn alpha() {}\n\nfn beta() {}";
    let _ = app.finish_preview(id, Ok(Document::new(text.into(), "rs")));
    let _ = app.update(Message::SelectFilePanel(FilePanel::Structure));
    let _ = app.update(Message::Outline(Event::Loaded(
        app.outline.request,
        outline::parse(&source, text),
    )));
    let mut ui = WorkspaceKeyboard::new().await;
    let key = |key| WorkspaceKeyboard::key(key, Modifiers::NONE);
    let filter = || iced::widget::operation::focus("outline-filter");
    ui.expect_focus(&app, filter(), "outline-filter").await;
    let events = ui.keys(&app, &[key(ArrowDown), key(End), key(Enter)]);
    assert!(
        matches!(events.as_slice(), [Message::Outline(Event::Go(1))]),
        "{events:?}"
    );
    let task = app.update(events.into_iter().next().unwrap());
    ui.expect_focus(&app, task, format!("text-editor-{id}"))
        .await;
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position.line,
        2
    );

    app.workspace.bookmarks.insert(
        root.clone(),
        vec![Bookmark {
            path: "readme.md".into(),
            line: 3,
            label: "Details".into(),
        }],
    );
    let _ = app.update(Message::SelectFilePanel(FilePanel::Bookmarks));
    ui.expect_focus(&app, filter(), "outline-filter").await;
    let events = ui.keys(&app, &[key(ArrowDown), key(ArrowRight), key(Enter)]);
    assert!(
        matches!(events.as_slice(), [Message::Outline(Event::Go(0))]),
        "{events:?}"
    );
    let _ = app.update(events.into_iter().next().unwrap());
    let target = app.preview().id;
    assert_ne!(target, id);
    assert_eq!(
        app.workspace.preferences.markdown_view_mode,
        MarkdownViewMode::Preview
    );
    let task = app.update(Message::FileLoaded(
        app.generation,
        target,
        Ok(Document::new(
            "# Intro\n\n## More\nDetails".into(),
            "markdown",
        )),
    ));
    ui.expect_focus(&app, task, format!("text-editor-{target}"))
        .await;
    assert_eq!(app.markdown_view_mode(), Some(MarkdownViewMode::Split));
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor().position.line,
        3
    );
}

fn from_filter(app: &App, keys: &[iced::keyboard::key::Named]) -> Vec<Event> {
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1140., 720.), app.view());
    ui.click(iced::widget::Id::new("outline-filter")).unwrap();
    for key in keys {
        ui.tap_key(*key);
    }
    ui.into_messages()
        .filter_map(|message| match message {
            Message::Outline(e) => Some(e),
            _ => None,
        })
        .collect()
}

fn render(app: &App, name: &str) {
    let settings = iced::Settings {
        default_font: crate::ui::theme::font(),
        ..Default::default()
    };
    let mut ui = iced_test::Simulator::with_size(settings, (1140., 720.), app.view());
    assert!(
        ui.find(iced::widget::Id::new("file-panel-title"))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
    assert_eq!(app.file_panel, FilePanel::Project);
    let mut bounds = |id| {
        ui.find(iced::widget::Id::new(id))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let tree = bounds("project-files-browser");
    let header = bounds("outline-header");
    let lower = bounds("outline-browser");
    assert!(tree.height > 0. && lower.height > 0.);
    assert!(tree.y + tree.height <= header.y && header.y < lower.y);
    assert_eq!(tree.x, lower.x);
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        ui.snapshot(&crate::ui::theme::iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join(name))
            .unwrap();
    }
}

#[test]
fn switching_and_closing_lower_tools_preserves_tree_and_divider() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec![PathBuf::from("project")]);
    app.file_panel_visible = false;
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Bookmarks));
    assert!(app.file_panel_visible);
    assert_eq!(app.file_panel, FilePanel::Project);
    let pane_grid::Node::Split { id, .. } = app.outline.dock.panes.layout() else {
        panic!("Missing divider")
    };
    let _ = app.update(Message::Outline(Event::Resize(pane_grid::ResizeEvent {
        split: *id,
        ratio: 0.68,
    })));
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Structure));
    assert_eq!(app.lower_file_panel(), Some(FilePanel::Structure));
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Structure));
    assert!(app.file_panel_visible);
    assert_eq!(app.file_panel, FilePanel::Project);
    assert!(app.lower_file_panel().is_none());
    assert_eq!(app.outline.dock.panes.len(), 1);
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Bookmarks));
    assert!(
        matches!(app.outline.dock.panes.layout(),pane_grid::Node::Split{ratio,..} if *ratio==0.68)
    );
}
