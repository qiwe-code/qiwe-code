use super::*;
use crate::ui::theme::iced;
use crate::{
    domain::{repository::GraphRow, workspace::MarkdownViewMode},
    i18n::{I18n, Language},
};
use std::rc::Rc;

/// Preserve widget state between keyboard events and the resulting application updates.
pub(in crate::app) struct WorkspaceKeyboard {
    renderer: iced_test::renderer::Renderer,
    cache: iced_test::runtime::user_interface::Cache,
}

impl WorkspaceKeyboard {
    pub(in crate::app) async fn new() -> Self {
        use iced::advanced::renderer::Headless;
        Self {
            renderer: iced_test::renderer::Renderer::new(
                theme::font(),
                16.into(),
                Some("tiny-skia"),
            )
            .await
            .unwrap(),
            cache: Default::default(),
        }
    }

    pub(in crate::app) fn key(
        named: iced::keyboard::key::Named,
        modifiers: iced::keyboard::Modifiers,
    ) -> iced::Event {
        let mut key = iced_test::simulator::press_key(named, None);
        if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            modifiers: active, ..
        }) = &mut key
        {
            *active = modifiers;
        }
        key
    }

    pub(in crate::app) fn keys(&mut self, app: &App, events: &[iced::Event]) -> Vec<Message> {
        let mut ui = iced_test::runtime::UserInterface::build(
            app.view(),
            iced::Size::new(1080., 720.),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            events,
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        self.cache = ui.into_cache();
        messages
    }

    pub(in crate::app) async fn expect_focus(
        &mut self,
        app: &App,
        task: Task<Message>,
        expected: impl Into<iced::widget::Id>,
    ) {
        use iced::{
            advanced::widget::{Operation, operation},
            futures::StreamExt,
        };
        use iced_test::runtime::{Action, UserInterface, task};
        let expected = expected.into();
        let mut ui = UserInterface::build(
            app.view(),
            iced::Size::new(1080., 720.),
            std::mem::take(&mut self.cache),
            &mut self.renderer,
        );
        if let Some(mut stream) = task::into_stream(task) {
            while let Some(action) = stream.next().await {
                if let Action::Widget(mut op) = action {
                    ui.operate(&self.renderer, op.as_mut());
                    while let operation::Outcome::Chain(mut next) = op.finish() {
                        ui.operate(&self.renderer, next.as_mut());
                        op = next;
                    }
                }
            }
        }
        let mut focused = operation::focusable::find_focused();
        ui.operate(&self.renderer, &mut operation::black_box(&mut focused));
        let operation::Outcome::Some(actual) = focused.finish() else {
            panic!("Expected focus on {expected:?}");
        };
        assert_eq!(actual, expected);
        self.cache = ui.into_cache();
    }
}

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".to_owned(), vec![PathBuf::from("project")]);
    app.loaded = true;
    app
}

#[test]
fn closing_the_workspace_remembers_open_files_for_each_project() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    let closed = open(&mut app, "closed.rs");
    let _ = app.close_tab(closed);
    open_change(&mut app, "first.rs");
    let _ = app.select_tab(first);
    app.workspace.add_project(0, PathBuf::from("other-project"));
    let _ = app.load_directory();
    let _ = app.open_file(PathBuf::from("other-project/other.rs"));

    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    let _ = app.update(Message::Window(super::super::windows::Event::Close(window)));
    assert!(app.exit_pending);
    assert!(app.saving);

    let json = serde_json::to_string(&app.workspace).unwrap();
    let mut restored = App::new(Rc::new(I18n::new(Language::English)));
    restored.workspace = serde_json::from_str(&json).unwrap();
    restored.workspace.normalize();
    let _ = restored.load_directory();
    assert_eq!(restored.preview().title, "other.rs");

    restored.workspace.select_project(0, 0);
    let _ = restored.load_directory();
    assert_eq!(restored.tabs.files.len(), 2);
    assert_eq!(restored.preview().title, "first.rs");
    assert!(!restored.preview().working_comparison());
    assert!(restored.tabs.files[1].working_comparison());
    assert!(restored.tabs.closed.is_empty());

    let _ = restored.update(Message::SetRestoreProjectTabs(false));
    let json = serde_json::to_string(&restored.workspace).unwrap();
    let mut disabled = App::new(Rc::new(I18n::new(Language::English)));
    disabled.workspace = serde_json::from_str(&json).unwrap();
    assert!(!disabled.workspace.preferences.restore_project_tabs);
    assert!(disabled.workspace.project_tabs.is_empty());
    let _ = disabled.load_directory();
    assert!(!disabled.preview().is_open());
}

#[test]
fn collapse_mode_applies_to_all_tabs_new_files_and_restored_preferences() {
    use crate::domain::changes::Source;
    let document = || {
        Document::from_source(
            Source {
                text: "same\nnew\nsame\n".into(),
                previous: Some("same\nold\nsame\n".into()),
                ..Source::default()
            },
            "rs",
        )
    };
    let mut app = app();
    let first = open_change(&mut app, "first.rs");
    let _ = app.finish_preview(first, Ok(document()));
    let second = open_change(&mut app, "second.rs");
    let _ = app.finish_preview(second, Ok(document()));
    let _ = app.update(Message::ToggleUnchanged(second));
    assert!(app.workspace.preferences.collapse_unchanged);
    assert!(
        app.tabs
            .files
            .iter()
            .all(|preview| preview.folding.collapsed)
    );
    let third = open_change(&mut app, "third.rs");
    let _ = app.finish_preview(third, Ok(document()));
    assert!(app.preview().folding.collapsed);
    let serialized = serde_json::to_value(&app.workspace).unwrap();
    let mut restored = App::new(Rc::new(I18n::new(Language::English)));
    restored.workspace = serde_json::from_value(serialized).unwrap();
    restored.workspace.normalize();
    let id = open_change(&mut restored, "restored.rs");
    let _ = restored.finish_preview(id, Ok(document()));
    assert!(restored.preview().folding.collapsed);
    let _ = app.update(Message::ToggleUnchanged(third));
    assert!(!app.workspace.preferences.collapse_unchanged);
    assert!(
        app.tabs
            .files
            .iter()
            .all(|preview| !preview.folding.collapsed)
    );
}

#[test]
fn opening_and_reopening_tabs_evicts_the_earliest_opened_file() {
    let mut app = app();
    for index in 0..20 {
        open(&mut app, &format!("file-{index}.rs"));
    }

    let first = open(&mut app, "file-0.rs");
    assert_eq!(app.tabs.files[0].id, first);
    assert!(app.tabs.closed.is_empty());

    let latest = open(&mut app, "file-20.rs");
    assert_eq!(app.tabs.files.len(), 20);
    assert_eq!(app.preview().id, latest);
    assert_eq!(app.tabs.files[0].title, "file-1.rs");
    assert_eq!(app.tabs.closed.last().unwrap().id, first);

    let _ = app.reopen_closed_tab();
    assert_eq!(app.tabs.files.len(), 20);
    assert_eq!(app.preview().title, "file-0.rs");
    assert_eq!(app.tabs.files[0].title, "file-2.rs");
}

#[test]
fn automatic_tab_closure_preserves_unsaved_edits() {
    let mut app = app();
    for index in 0..20 {
        let id = open(&mut app, &format!("file-{index}.rs"));
        let _ = app.finish_preview(id, Ok(Document::new("saved".into(), "rs")));
        app.preview_mut().editor.as_mut().unwrap().document.text = Arc::new("draft".into());
    }

    open(&mut app, "extra.rs");
    assert_eq!(app.preview().title, "file-19.rs");
    assert_eq!(app.tabs.files.len(), 20);
    assert!(app.tabs.closed.is_empty());

    let saved = app.tabs.files[1].editor.as_mut().unwrap();
    saved.document.text = saved.document.saved.clone();
    open(&mut app, "extra.rs");
    assert_eq!(app.preview().title, "extra.rs");
    assert_eq!(app.tabs.files[0].title, "file-0.rs");
    assert_eq!(app.tabs.closed.last().unwrap().title, "file-1.rs");
}

#[test]
fn editable_file_opens_as_soon_as_plain_text_arrives() {
    let mut app = app();
    let id = open(&mut app, "file.rs");
    let _ = app.continue_preview(id, Preparation::Text, Ok(Document::plain("first".into())));
    assert!(!app.preview().loading);
    assert_eq!(app.editor_buffer().unwrap().content.text(), "first");
    assert!(!app.preview().document.as_ref().unwrap().has_syntax());
    let _ = app.continue_preview(id, Preparation::Syntax, Ok(Document::plain("late".into())));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "first");
}

#[tokio::test]
async fn file_open_and_tab_selection_focus_the_editor_without_a_click() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
        widget::Id,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};

    let mut app = app();
    let first = open(&mut app, "first.txt");
    let second = open(&mut app, "second.txt");
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let size = iced::Size::new(1080., 720.);

    let path = PathBuf::from("project").join("first.txt");
    let row_id = Id::from(format!("project:{}", path.display()));
    app.tree.insert(
        "project".into(),
        vec![crate::domain::workspace::FileEntry {
            name: "first.txt".into(),
            path,
            directory: false,
        }],
    );
    for (id, select, tree_focus) in [
        (second, false, false),
        (first, true, false),
        (first, false, true),
    ] {
        let completion = if tree_focus {
            app.focus_active_editor()
        } else if select {
            let _ = app.finish_preview(first, Ok(Document::plain("first".into())));
            app.select_tab(first)
        } else {
            app.finish_preview(second, Ok(Document::plain("second".into())))
        };
        let editor_id = Id::from(format!("text-editor-{id}"));
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        if tree_focus {
            ui.operate(&renderer, &mut operation::focusable::focus(row_id.clone()));
        }
        let mut stream = task::into_stream(completion).unwrap();
        while let Some(action) = stream.next().await {
            if let Action::Widget(mut operation) = action {
                ui.operate(&renderer, operation.as_mut());
                // Complete focus queries before polling the next task, as the window runtime does.
                while let operation::Outcome::Chain(mut next) = operation.finish() {
                    ui.operate(&renderer, next.as_mut());
                    operation = next;
                }
            }
        }
        let mut focused = operation::focusable::is_focused(if tree_focus {
            row_id.clone()
        } else {
            editor_id
        });
        ui.operate(&renderer, &mut operation::black_box(&mut focused));
        assert!(matches!(focused.finish(), operation::Outcome::Some(true)));
        cache = ui.into_cache();
    }
}

#[test]
fn reopening_an_editor_restores_its_cursor_and_scroll_offsets() {
    let text = format!("{}\n", "source ".repeat(60)).repeat(120);
    let mut app = app();
    let first = open(&mut app, "first.txt");
    let _ = app.finish_preview(first, Ok(Document::plain(text.clone())));
    let saved = EditorPosition {
        caret: (28, 2),
        anchor: Some((28, 1)),
        top_line: 24,
        scroll_x: 60.,
        scroll_y: 3.5,
    };
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .restore_view_position(saved);
    let position = |app: &App| {
        let editor = app.editor_buffer().unwrap();
        let _ui = iced_test::Simulator::with_size(
            diff_settings(),
            (1080., 720.),
            crate::ui::editor::view(app, editor, false),
        );
        editor.view_position()
    };
    assert_eq!(position(&app), saved);

    let other = open(&mut app, "other.txt");
    let _ = app.finish_preview(other, Ok(Document::plain(text.clone())));
    assert_eq!(position(&app).caret, (0, 0));
    let _ = app.select_tab(first);
    assert_eq!(position(&app), saved);

    let edited_on_disk = text.replace("source ", "changed");
    let _ = app.finish_preview(first, Ok(Document::plain(edited_on_disk.clone())));
    assert_eq!(position(&app), saved);

    let _ = app.close_tab(first);
    app.tabs.trim_closed_documents(0);
    let reopened = open(&mut app, "first.txt");
    let _ = app.finish_preview(reopened, Ok(Document::plain(text.clone())));
    assert_eq!(position(&app), saved);

    app.remember_project_tabs();
    let mut restored = self::app();
    restored.workspace =
        serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
    let _ = restored.load_directory();
    assert_eq!(restored.preview().title, "first.txt");
    let id = restored.preview().id;
    let _ = restored.finish_preview(id, Ok(Document::plain(edited_on_disk)));
    assert_eq!(position(&restored), saved);
}

#[tokio::test]
async fn a_file_can_finish_opening_while_another_tab_is_active() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("base.css");
    let text = ".item { color: blue; }\n".repeat(1180);
    std::fs::write(&path, &text).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec![directory.path().to_owned()]);
    let pending = app.open_file(path);
    let first = app.preview().id;
    let _ = app.open_file(directory.path().join("other.css"));
    let second = app.preview().id;
    let mut events = task::into_stream(pending).unwrap();
    while let Some(action) = events.next().await {
        if let Action::Output(message @ Message::EditorFileRead(..)) = action {
            let _ = app.update(message);
            break;
        }
    }
    assert_eq!(app.preview().id, second);
    let _ = app.select_tab(first);
    assert_eq!(app.editor_buffer().unwrap().content.text(), text);
}

fn open(app: &mut App, path: &str) -> u64 {
    let _ = app.open_file(PathBuf::from("project").join(path));
    app.preview().id
}

fn open_change(app: &mut App, path: &str) -> u64 {
    app.file_panel = crate::domain::workspace::FilePanel::Changes;
    let _ = app.open_working_change(PathBuf::from("project").join(path));
    app.preview().id
}

fn loaded(app: &mut App, id: u64, text: &str) {
    let _ = app.update(Message::FileLoaded(
        app.generation,
        id,
        Ok(Document::new(text.to_owned(), "rs")),
    ));
    app.preview_mut().editor = None;
}

fn diff_settings() -> iced::Settings {
    iced::Settings {
        default_font: theme::font(),
        ..Default::default()
    }
}

fn comparison_app() -> App {
    comparison_fixture(false)
}

fn comparison_fixture(editable: bool) -> App {
    let mut app = app();
    app.panes = iced::widget::pane_grid::State::new(super::super::Panel::Workspace).0;
    if editable {
        open_change(&mut app, "balance.py");
    } else {
        let _ = app.open_source(Source::Commit {
            root: PathBuf::from("project"),
            commit: Box::new(Commit {
                id: "f".repeat(40),
                parents: vec!["a".repeat(40)],
                subject: "Update balance".into(),
                author: String::new(),
                signature: String::new(),
                committed: String::new(),
                is_current_author: false,
                date: String::new(),
                timestamp: 0,
                refs: String::new(),
                graph: GraphRow::default(),
            }),
            file: ChangedFile {
                original: None,
                path: "balance.py".into(),
                status: 'M',
            },
        });
    }
    let id = app.preview().id;
    let before = "from decimal import Decimal\n\ndef get_balance(account):\n    balance = account.balance\n    fee = Decimal('10.00')\n    return balance - fee\n\ndef serialize_account(account):\n    return {\n        'name': account.name,\n        'balance': get_balance(account),\n        'currency': 'USD',\n    }\n\n# End of account helpers\n";
    let after = "from decimal import Decimal\n\ndef get_balance(account):\n    balance = account.balance\n    fee = Decimal('5.00')\n    discount = account.discount\n    return balance - fee + discount\n\ndef serialize_account(account):\n    return {\n        'name': account.name,\n        'balance': get_balance(account),\n    }\n\n# End of account helpers\n\ndef is_active(account):\n    return account.enabled\n";
    let _ = app.finish_preview(
        id,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: after.into(),
                previous: Some(before.into()),
                ..Default::default()
            },
            "py",
        )),
    );
    assert_eq!(app.preview().editor.is_some(), editable);
    app
}

#[tokio::test]
async fn working_comparison_edits_and_saves_the_file_while_keeping_its_git_baseline() {
    use iced::futures::StreamExt;
    use iced::widget::{Id, text_editor};
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(directory.path()).unwrap();
    let path = root.join("changes.rs");
    let before = "fn before() {}\n";
    let working = "fn working() {}\n";
    std::fs::write(&path, working).unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    app.workspace.create_space("Work".into(), vec![root]);
    let _ = app.open_working_change(path.clone());
    let tab = app.preview().id;
    let _ = app.finish_preview(
        tab,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: working.into(),
                previous: Some(before.into()),
                ..Default::default()
            },
            "rs",
        )),
    );
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(ui.find(Id::new("edit-working-comparison")).is_err());
    assert!(ui.find(Id::from(format!("text-editor-{tab}"))).is_ok());
    assert!(ui.find(Id::new("diff-line-0-1")).is_ok());
    drop(ui);

    let _ = app.update(Message::Editor(super::super::editor::Event::Action(
        tab,
        text_editor::Action::Edit(text_editor::Edit::Insert(' ')),
    )));
    let save = app.update(Message::Editor(super::super::editor::Event::Save));
    let mut stream = task::into_stream(save).unwrap();
    let result = loop {
        let event = stream.next().await.expect("save action");
        if let Action::Output(message @ Message::Editor(super::super::editor::Event::Saved(..))) =
            event
        {
            break message;
        }
    };
    let _ = app.update(result);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        format!(" {working}")
    );
    assert!(app.editor_buffer().is_some());
    assert_eq!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .as_ref()
            .unwrap()
            .before_text
            .as_str(),
        before
    );
}

#[test]
fn working_comparison_scrolls_both_versions_without_moving_the_editor_caret() {
    use iced::{Event, mouse, widget::Id};
    let mut app = comparison_fixture(true);
    app.workspace.preferences.interface_animations = false;
    let tab = app.preview().id;
    let before = (0..180)
        .map(|line| format!("line {line}\n"))
        .collect::<String>();
    let after = before.replace("line 1\nline 2\n", "");
    let _ = app.finish_preview(
        tab,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: after,
                previous: Some(before),
                ..Default::default()
            },
            "txt",
        )),
    );
    let row_height = app.diff_row_height();
    let caret = app.editor_buffer().unwrap().content.cursor();
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    let editor = ui.find(Id::from(format!("text-editor-{tab}"))).unwrap();
    ui.point_at(editor.visible_bounds().unwrap().center());
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Pixels {
            x: 0.,
            y: -20. * row_height,
        },
    })]);
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!((app.preview().diff_scroll_y / row_height - 22.).abs() < 0.1);

    let _ = app.update(Message::DiffScrolled {
        id: tab,
        side: Side::Before,
        x: 0.,
        y: 42. * row_height,
    });
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.content.cursor(), caret);
    let position = buffer.view_position();
    assert!((position.top_line as f32 + position.scroll_y / row_height - 40.).abs() < 0.1);
}

#[test]
fn commit_comparison_accepts_navigation_shortcuts_from_each_read_only_side() {
    use crate::ui::code::selection::{Action, Lane, Position};
    use iced::keyboard::{
        Event, Location, Modifiers,
        key::{Code, Physical},
    };
    let mut app = app();
    let root = PathBuf::from("project");
    let commit = Commit {
        id: "f".repeat(40),
        parents: vec!["a".repeat(40)],
        subject: "Change source".to_owned(),
        author: String::new(),
        signature: String::new(),
        committed: String::new(),
        is_current_author: false,
        date: String::new(),
        timestamp: 0,
        refs: String::new(),
        graph: GraphRow::default(),
    };
    let _ = app.open_source(Source::Commit {
        root,
        commit: Box::new(commit),
        file: ChangedFile {
            original: None,
            path: "main.rs".into(),
            status: 'M',
        },
    });
    let tab = app.preview().id;
    let _ = app.finish_preview(
        tab,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: "fn updated() {}".into(),
                previous: Some("fn original() {}".into()),
                ..Default::default()
            },
            "rs",
        )),
    );
    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    app.navigation = super::super::Navigation::Files;
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(
        ui.find(iced::widget::Id::new("edit-working-comparison"))
            .is_err()
    );
    drop(ui);
    for lane in [Lane::Before, Lane::After, Lane::Unified] {
        let _ = app.update(Message::CodeSelection(
            tab,
            Action::Start(lane, Position { row: 0, byte: 5 }),
        ));
        let _ = app.update(Message::CodeSelection(tab, Action::End));
        let key = iced::keyboard::Key::Character("b".into());
        let _ = app.update(Message::Shortcut(super::super::shortcuts::Event::Key(
            window,
            Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key: Physical::Code(Code::KeyB),
                location: Location::Standard,
                modifiers: Modifiers::COMMAND,
                repeat: false,
                text: None,
            },
            iced::event::Status::Ignored,
        )));
        assert!(app.editor.location_search.is_some(), "{lane:?}");
        assert!(app.editor_buffer().is_none());
        let _ = app.update(Message::Editor(
            super::super::editor::Event::DismissDefinitions,
        ));
    }
}

#[tokio::test]
async fn dragging_past_visible_diff_rows_scrolls_and_extends_the_selection() {
    use iced::{Event as Input, Point, Size, mouse, time::Instant, widget::Id, window};
    use iced_test::{
        core::{clipboard, renderer::Headless},
        runtime::{UserInterface, user_interface},
    };
    let mut app = comparison_app();
    let tab = app.preview().id;
    let body = (1..=180)
        .map(|row| format!("line {row}\n"))
        .collect::<String>();
    let _ = app.finish_preview(
        tab,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: format!("new\n{body}"),
                previous: Some(format!("old\n{body}")),
                ..Default::default()
            },
            "txt",
        )),
    );
    let size = Size::new(1080., 720.);
    let mut ui = iced_test::Simulator::with_size(diff_settings(), size, app.view());
    let bounds = ui
        .find(Id::new("source-after"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let start = Point::new(bounds.x + 85., bounds.y + 7.);
    let edge = Point::new(start.x, bounds.y + bounds.height - 3.);
    drop(ui);
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let now = Instant::now();
    let frames = std::iter::once((
        start,
        Input::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
    ))
    .chain(std::iter::once((
        edge,
        Input::Mouse(mouse::Event::CursorMoved { position: edge }),
    )))
    .chain((0..14).map(|frame| {
        (
            edge,
            Input::Window(window::Event::RedrawRequested(
                now + std::time::Duration::from_millis(frame * 16),
            )),
        )
    }))
    .chain(std::iter::once((
        edge,
        Input::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    )))
    .chain(std::iter::once((
        edge,
        Input::Window(window::Event::RedrawRequested(
            now + std::time::Duration::from_millis(280),
        )),
    )));
    let mut previous = 0.;
    for (step, (point, input)) in frames.enumerate() {
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        let mut messages = Vec::new();
        ui.update(
            &[input],
            mouse::Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        cache = ui.into_cache();
        for message in messages {
            let _ = app.update(message);
        }
        let offset = app.preview().diff_scroll_y;
        if (2..16).contains(&step) {
            assert!(
                offset > previous && offset - previous < 20.,
                "step {step}, {previous} → {offset}"
            );
        } else if step >= 16 {
            assert_eq!(offset, previous);
        }
        previous = offset;
    }
    let document = app.preview().document.as_ref().unwrap();
    let text = app.preview().selection.copy(document).unwrap();
    let row_height = f32::from(app.workspace.preferences.code_size)
        * f32::from(app.workspace.preferences.code_line_height)
        / 100.;
    let initially_visible = (bounds.height / row_height).ceil() as usize;
    assert!(text.lines().count() > initially_visible, "{text}");
}

#[tokio::test]
async fn f4_carries_the_selection_from_the_previous_version_into_the_working_file() {
    use crate::ui::code::selection::{Action as Select, Lane, Position};
    use iced::{futures::StreamExt, widget::text_editor};
    use iced_test::runtime::{Action, task};
    let mut app = app();
    let diff = open_change(&mut app, "main.rs");
    let before = "start\nselect me\n";
    let after = "inserted\nstart\nselect me\n";
    let _ = app.finish_preview(
        diff,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: after.into(),
                previous: Some(before.into()),
                ..Default::default()
            },
            "rs",
        )),
    );
    for message in [
        Select::Start(Lane::Before, Position { row: 1, byte: 0 }),
        Select::Extend(Lane::Before, Position { row: 1, byte: 6 }),
        Select::End,
    ] {
        let _ = app.update(Message::CodeSelection(diff, message));
    }
    let _ = app.update(Message::OpenWorkingSource);
    let working = app.preview().id;
    assert_ne!(working, diff);
    let completion = app.finish_preview(working, Ok(Document::plain(after.into())));
    let mut events = task::into_stream(completion).unwrap();
    while let Some(action) = events.next().await {
        if let Action::Output(message @ Message::WorkingPosition(_)) = action {
            let _ = app.update(message);
            break;
        }
    }
    assert_eq!(
        app.editor_buffer().unwrap().content.cursor(),
        text_editor::Cursor {
            position: text_editor::Position { line: 2, column: 6 },
            selection: Some(text_editor::Position { line: 2, column: 0 }),
        }
    );
    let _ = app.select_tab(diff);
    let _ = app.update(Message::Editor(super::super::editor::Event::Action(
        diff,
        text_editor::Action::Move(text_editor::Motion::DocumentEnd),
    )));
    let preview = app.preview();
    assert!(
        preview
            .selection
            .file_cursor(preview.document.as_ref().unwrap())
            .is_none()
    );
}

#[tokio::test]
async fn following_a_definition_uses_the_blob_from_the_selected_commit() {
    use crate::app::editor::{self, definition::HistoricalTarget};
    let repository = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(repository.path()).unwrap();
    let git = |arguments: &[&str]| {
        let output = std::process::Command::new("git")
            .current_dir(&root)
            .args(arguments)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "test@example.invalid"]);
    git(&["config", "user.name", "Test"]);
    git(&["config", "commit.gpgSign", "false"]);
    let relative = "target.rs";
    let historical = "fn definition() {}\n";
    std::fs::write(root.join(relative), historical).unwrap();
    git(&["add", "--", relative]);
    git(&["commit", "-qm", "Add historical definition"]);
    let revision = git(&["rev-parse", "HEAD"]);
    std::fs::write(root.join(relative), "fn different() {}\n").unwrap();

    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.clone()]);
    app.loaded = true;
    let _ = app.open_git_revision(root.clone(), "source.rs".into(), revision.clone());
    let origin = app.preview().id;
    let _ = app.finish_preview(origin, Ok(Document::plain("definition()".into())));
    let _ = app.update(Message::Editor(editor::Event::HistoricalDefinition(
        HistoricalTarget {
            tab: origin,
            root,
            path: relative.into(),
            revision: revision.clone(),
            position: crate::domain::language::Position {
                line: 0,
                character: 3,
            },
        },
    )));
    let destination = app.preview().id;
    assert!(
        matches!(&app.preview().source, Some(Source::Revision { path, id, .. }) if path == relative && *id == revision)
    );
    let document = app.preview().source.clone().unwrap().read().await.unwrap();
    assert_eq!(document.text, historical);
    let _ = app.finish_preview(destination, Ok(document));
    let _ = app.reveal_definition();
    let document = app.preview().document.as_ref().unwrap();
    assert_eq!(
        app.preview()
            .selection
            .source_caret(document)
            .unwrap()
            .character,
        3
    );
    assert!(app.editor_buffer().is_none());
}

#[tokio::test]
async fn navigating_to_a_change_and_restoring_it_updates_the_diff_and_supports_undo() {
    use crate::app::{editor, tabs::comparison::Event};
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let mut app = comparison_fixture(true);
    let id = app.preview().id;
    let original = app.preview().document.as_ref().unwrap().text.clone();
    let _ = app.update(Message::Comparison(Event::Step(true)));
    assert_eq!(app.preview().selected_hunk, Some(0));
    let document = app.preview().document.as_ref().unwrap();
    let first = document.comparison.as_ref().unwrap().hunks[0].clone();
    let count = document.comparison.as_ref().unwrap().hunks.len();
    let before = document.comparison.as_ref().unwrap().before_text.clone();
    let _ = app.update(Message::Comparison(Event::Restore(
        id,
        document.fingerprint,
        0,
    )));
    let buffer = app.editor_buffer().unwrap();
    let restored = buffer.document.text.clone();
    let old = crate::domain::editor::hunks::line_bytes(&before, first.source_lines(Side::Before))
        .unwrap();
    let new = crate::domain::editor::hunks::line_bytes(&original, first.source_lines(Side::After))
        .unwrap();
    let mut expected = original.clone();
    expected.replace_range(new, &before[old]);
    assert_eq!(*restored, expected);
    let cursor = buffer.content.cursor();
    let recompute = app.update(Message::Comparison(Event::Recompute(id, buffer.autosave)));
    let mut results = task::into_stream(recompute).unwrap();
    let Some(Action::Output(message)) = results.next().await else {
        panic!("comparison result missing");
    };
    let _ = app.update(message);
    assert_eq!(app.preview().document.as_ref().unwrap().text, expected);
    assert!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .as_ref()
            .unwrap()
            .hunks
            .len()
            < count
    );
    assert_eq!(app.editor_buffer().unwrap().content.cursor(), cursor);
    let _ = app.update(Message::Editor(editor::Event::Undo(id, false)));
    assert_eq!(*app.editor_buffer().unwrap().document.text, original);
}

#[test]
fn appearance_switch_preserves_prepared_files_and_diff_positions() {
    use crate::domain::workspace::Appearance;
    for view in [
        crate::domain::workspace::DiffView::SideBySide,
        crate::domain::workspace::DiffView::Unified,
    ] {
        let mut app = comparison_app();
        app.workspace.preferences.diff_view = view;
        let id = app.preview().id;
        let _ = app.update(Message::ToggleUnchanged(id));
        app.preview_mut().scroll_y = 32.;
        app.preview_mut().diff_scroll_y = 42.;
        let document = Arc::clone(app.preview().document.as_ref().unwrap());
        let revision = app.preview().folding.revision;
        let request = app.file_request;
        for appearance in [Appearance::Light, Appearance::Dark] {
            let _ = app.update(Message::SetAppearance(appearance));
            assert!(Arc::ptr_eq(
                &document,
                app.preview().document.as_ref().unwrap()
            ));
            assert_eq!(app.preview().id, id);
            assert_eq!(app.file_request, request);
            assert_eq!(app.preview().folding.revision, revision);
            assert_eq!(app.preview().scroll_y, 32.);
            assert_eq!(app.preview().diff_scroll_y, 42.);
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
            if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
                ui.snapshot(&app.theme())
                    .unwrap()
                    .matches_image(output.join(format!("appearance-{view:?}-{appearance:?}")))
                    .unwrap();
            }
        }
    }
}

#[test]
fn diff_toolbar_switches_both_views_in_all_languages_and_window_sizes() {
    use iced::widget::Id;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        for width in [1080., 1440.] {
            let mut app = comparison_app();
            app.i18n = Rc::new(I18n::new(language));
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (width, 920.), app.view());
            let before = ui
                .find(Id::new("source-before"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            let after = ui
                .find(Id::new("source-after"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            for id in [
                "diff-view",
                "diff-spaces",
                "diff-highlight",
                "diff-sync",
                "diff-source",
                "fold-unchanged",
            ] {
                let bounds = ui.find(Id::new(id)).unwrap().visible_bounds().unwrap();
                assert!(
                    bounds.width > 0.
                        && bounds.x + bounds.width <= width
                        && bounds.y + bounds.height <= before.y
                );
            }
            assert!(before.width > 150. && after.width > 150.);
            assert_eq!(before.y, after.y);
            assert_eq!(before.height, after.height);
            assert!(before.x + before.width < after.x);
            assert!(after.x + after.width <= width);
            for key in [crate::i18n::Key::DiffBefore, crate::i18n::Key::DiffAfter] {
                assert!(
                    ui.find(app.i18n.text(key))
                        .unwrap()
                        .visible_bounds()
                        .is_some()
                );
            }
            if language == Language::Russian
                && width == 1440.
                && let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from)
            {
                ui.snapshot(&iced::Theme::Dark)
                    .unwrap()
                    .matches_image(output.join("side-by-side-diff"))
                    .unwrap();
            }
            let button = ui
                .click(Id::new("toggle-diff-view"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(button.x + button.width <= width);
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.workspace.preferences.diff_view, DiffView::Unified);
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (width, 920.), app.view());
            assert!(ui.find(Id::new("source-code")).is_ok());
            assert!(ui.find(Id::new("source-before")).is_err());
            let old_number = ui
                .find(Id::new("unified-number-0-0"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            let new_number = ui
                .find(Id::new("unified-number-1-0"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert_eq!(old_number.y, new_number.y);
            assert!(old_number.x + old_number.width < new_number.x);
            assert!(new_number.x + new_number.width < width);
            assert!(ui.find("~").is_err());
            assert!(ui.find("−").is_err());
            if language == Language::Russian
                && width == 1440.
                && let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from)
            {
                ui.snapshot(&iced::Theme::Dark)
                    .unwrap()
                    .matches_image(output.join("unified-diff"))
                    .unwrap();
            }
            ui.click(Id::new("toggle-diff-view")).unwrap();
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.workspace.preferences.diff_view, DiffView::SideBySide);
        }
    }
}

#[test]
fn diff_modes_preserve_documents_folds_scroll_and_saved_preferences() {
    use crate::ui::code::folding::SideRow;
    let mut app = comparison_app();
    let id = app.preview().id;
    let document = Arc::clone(app.preview().document.as_ref().unwrap());
    let _ = app.update(Message::CodeScrolled { id, x: 31., y: 88. });
    let _ = app.update(Message::DiffScrolled {
        id,
        side: Side::Before,
        x: 13.,
        y: 160.,
    });
    let _ = app.update(Message::DiffScrolled {
        id,
        side: Side::After,
        x: 47.,
        y: 160.,
    });
    let _ = app.update(Message::ToggleUnchanged(id));
    let range = match app.preview().folding.side_row(0) {
        SideRow::Fold { range, .. } => range,
        _ => panic!("Unchanged opening lines must collapse"),
    };
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    ui.click(iced::widget::Id::from(format!(
        "diff-fold-{id}-0-{}",
        range.start
    )))
    .unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    assert!(matches!(
        app.preview().folding.side_row(0),
        SideRow::Line(_)
    ));
    let _ = app.update(Message::ToggleDiffView(id));
    assert_eq!(app.workspace.preferences.diff_view, DiffView::Unified);
    assert!(matches!(
        app.preview().folding.row(0),
        crate::ui::code::folding::Row::Line(_)
    ));
    let _ = app.update(Message::ToggleDiffView(id));
    assert!(Arc::ptr_eq(
        &document,
        app.preview().document.as_ref().unwrap()
    ));
    let _ = app.update(Message::ToggleUnchanged(id));
    assert_eq!((app.preview().scroll_x, app.preview().scroll_y), (31., 88.));
    assert_eq!(
        (app.preview().diff_scroll_x, app.preview().diff_scroll_y),
        (47., 160.)
    );
    let _ = app.update(Message::ToggleDiffView(id));
    let saved = serde_json::to_value(&app.workspace).unwrap();
    let restored: crate::domain::workspace::Workspace = serde_json::from_value(saved).unwrap();
    assert_eq!(restored.preferences.diff_view, DiffView::Unified);
    let other = open(&mut app, "other.py");
    assert_ne!(id, other);
    let _ = app.finish_preview(other, Ok((*document).clone()));
    assert_eq!(app.workspace.preferences.diff_view, DiffView::Unified);
    let _ = app.update(Message::ToggleDiffView(id));
    let _ = app.update(Message::DiffScrolled {
        id,
        side: Side::Before,
        x: 999.,
        y: 999.,
    });
    assert_eq!(app.workspace.preferences.diff_view, DiffView::Unified);
    assert_eq!(app.preview().diff_scroll_y, 0.);
}

#[test]
fn unified_folds_expand_and_line_number_setting_hides_both_columns() {
    use iced::widget::Id;
    let mut app = comparison_app();
    app.i18n = Rc::new(I18n::new(Language::Russian));
    app.workspace.preferences.diff_view = DiffView::Unified;
    let id = app.preview().id;
    let _ = app.update(Message::ToggleUnchanged(id));
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    assert!(ui.find(Id::new("unified-number-0-0")).is_err());
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join("unified-fold-separators"))
            .unwrap();
    }
    ui.click(Id::from(format!("unchanged-{id}-0"))).unwrap();
    for message in ui.into_messages() {
        let _ = app.update(message);
    }
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    for side in [0, 1] {
        assert!(
            ui.find(Id::from(format!("unified-number-{side}-0")))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
    }
    drop(ui);
    let _ = app.update(Message::SetLineNumbers(false));
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    for side in [0, 1] {
        assert!(
            ui.find(Id::from(format!("unified-number-{side}-0")))
                .is_err()
        );
    }
    assert!(
        ui.find(Id::new("unified-line-0"))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
}

#[test]
fn ordinary_files_do_not_show_a_diff_switch() {
    let mut app = app();
    let id = open(&mut app, "plain.txt");
    loaded(&mut app, id, "unchanged");
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(ui.find(iced::widget::Id::new("toggle-diff-view")).is_err());
    assert!(ui.find(iced::widget::Id::new("source-code")).is_ok());
    assert!(
        ui.find(iced::widget::Id::new("source-overview-unified"))
            .is_err()
    );
}

#[test]
fn comparison_scrollbars_support_dragging_and_wheel_scrolling() {
    use iced::{Event, Point, mouse, widget::Id};
    for mode in [DiffView::SideBySide, DiffView::Unified] {
        for width in [1080., 1440.] {
            let mut app = comparison_app();
            app.workspace.preferences.diff_view = mode;
            app.i18n = Rc::new(I18n::new(Language::Russian));
            let id = app.preview().id;
            let before = (0..220)
                .map(|index| format!("value_{index} = {index}\n"))
                .collect::<String>();
            let after = before
                .replace(
                    "value_10 = 10\n",
                    "value_10 = 10\nbonus = 25\nready = True\n",
                )
                .replace("value_100 = 100\nvalue_101 = 101\n", "")
                .replace("value_205 = 205\n", "value_205 = 1000\n");
            let _ = app.finish_preview(
                id,
                Ok(Document::from_source(
                    crate::domain::changes::Source {
                        text: after,
                        previous: Some(before),
                        ..Default::default()
                    },
                    "py",
                )),
            );
            let source = match mode {
                DiffView::SideBySide => crate::ui::code::comparison::CENTER_SCROLL_ID,
                DiffView::Unified => "source-code",
            };
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (width, 920.), app.view());
            let pane = ui.find(Id::new(source)).unwrap().visible_bounds().unwrap();
            assert!(ui.find(Id::new("source-overview-center")).is_err());
            let track = match mode {
                DiffView::SideBySide => {
                    assert!(ui.find(Id::new("source-overview-unified")).is_err());
                    let before = ui
                        .find(Id::new("source-before"))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    let after = ui
                        .find(Id::new("source-after"))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    assert!(
                        (pane.center_x() - (before.x + before.width + after.x) / 2.).abs() < 0.1
                    );
                    pane
                }
                DiffView::Unified => {
                    let marks = ui
                        .find(Id::new("source-overview-unified"))
                        .unwrap()
                        .visible_bounds()
                        .unwrap();
                    assert_eq!(marks.width, theme::CODE_CHANGE_MARK_WIDTH);
                    assert!((marks.x + marks.width - pane.x - pane.width).abs() < 0.1);
                    assert_eq!(marks.y, pane.y);
                    assert!(marks.y + marks.height <= pane.y + pane.height);
                    marks
                }
            };
            if width == 1440.
                && let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from)
            {
                ui.snapshot(&iced::Theme::Dark)
                    .unwrap()
                    .matches_image(output.join(format!("change-overview-{mode:?}")))
                    .unwrap();
            }
            ui.point_at(track.center());
            ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels { x: 0., y: -100. },
            })]);
            let messages: Vec<_> = ui.into_messages().collect();
            assert!(messages.iter().any(|message| matches!(message,
                Message::CodeScrolled { y, .. } | Message::DiffScrolled { y, .. } if *y > 0.
            )));
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (width, 920.), app.view());
            let start = Point::new(
                pane.x + pane.width - theme::CODE_SCROLLBAR_WIDTH / 2.,
                pane.y + 8.,
            );
            let end = Point::new(track.center_x(), track.y + track.height - 2.);
            ui.point_at(start);
            ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))]);
            ui.point_at(end);
            ui.simulate([
                Event::Mouse(mouse::Event::CursorMoved { position: end }),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ]);
            let messages: Vec<_> = ui.into_messages().collect();
            assert!(
                messages.iter().any(|message| matches!(message,
                    Message::CodeScrolled { y, .. } | Message::DiffScrolled { y, .. } if *y > 4000.
                )),
                "Dragging the scrollbar must reach the document end in {mode:?}"
            );
        }
    }
}

#[tokio::test]
async fn comparison_gutter_stays_visible_across_empty_rows_and_below_source() {
    use iced::{Color, Point, Size, mouse, widget::Id};
    use iced_test::{core::renderer::Headless, runtime::UserInterface};

    let mut app = comparison_app();
    app.workspace.preferences.diff_view = DiffView::SideBySide;
    app.workspace.preferences.line_numbers = true;
    app.workspace.preferences.theme = Some(crate::domain::theme::DARCULA_ID.into());
    let id = app.preview().id;
    let _ = app.finish_preview(
        id,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: "first\nlast\n".into(),
                previous: Some("first\nremoved\nlast\n".into()),
                ..Default::default()
            },
            "txt",
        )),
    );
    let size = Size::new(1080., 720.);
    let mut sim = iced_test::Simulator::with_size(diff_settings(), size, app.view());
    let line = |sim: &mut iced_test::Simulator<_, _>, number| {
        sim.find(Id::from(format!("diff-line-1-{number}")))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let first = line(&mut sim, 1);
    let last = line(&mut sim, 2);
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut ui = UserInterface::build(app.view(), size, Default::default(), &mut renderer);
    ui.draw(
        &mut renderer,
        &app.theme(),
        &Default::default(),
        mouse::Cursor::Unavailable,
    );
    let screenshot = renderer.screenshot(Size::new(1080, 720), 1., Color::BLACK);
    let pixel = |point: Point| {
        let start = (point.y.round() as usize * 1080 + point.x.round() as usize) * 4;
        &screenshot[start..start + 4]
    };
    let x = first.x + 16.;
    let blank_y = (first.center_y() + last.center_y()) / 2.;
    let below_y = last.y + last.height + 20.;
    let gutter = pixel(Point::new(x, first.center_y()));
    assert_eq!(gutter, pixel(Point::new(x, blank_y)));
    assert_eq!(gutter, pixel(Point::new(x, below_y)));
    assert_ne!(gutter, pixel(Point::new(x + 100., below_y)));
}

#[test]
fn comparison_columns_resize_from_the_middle_and_save_their_widths() {
    use iced::{Event, Point, mouse, widget::Id};

    for (delta, drag_heading) in [(150., true), (-1500., false)] {
        let mut app = comparison_app();
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        let divider = ui
            .find(Id::new("diff-resize-grip"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let before = ui
            .find(Id::new("source-before"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let start = Point::new(
            divider.center_x(),
            if drag_heading {
                divider.center_y()
            } else {
                before.center_y()
            },
        );
        ui.point_at(start);
        ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        let end = Point::new(start.x + delta, start.y);
        ui.point_at(end);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: end }),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(
            messages.as_slice(),
            [
                Message::ResizeDiff {
                    finished: false,
                    ..
                },
                Message::ResizeDiff { finished: true, .. }
            ]
        ));
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.saving);
        let saved = serde_json::to_string(&app.workspace).unwrap();
        app.workspace = serde_json::from_str(&saved).unwrap();
        app.workspace.normalize();
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        let resized = ui
            .find(Id::new("source-before"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let after = ui
            .find(Id::new("source-after"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let moved = ui
            .find(Id::new("diff-column-divider"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!((moved.x - (resized.x + resized.width)).abs() < 1.);
        assert!((after.x - (moved.x + moved.width)).abs() < 1.);
        assert!(resized.width >= 119. && after.width >= 119.);
        if drag_heading {
            assert!((resized.width - before.width - delta).abs() < 1.);
        } else {
            assert!(resized.width < before.width - 150.);
        }
    }
}

#[tokio::test]
async fn diff_scrolling_synchronizes_both_axes_across_unequal_content_widths() {
    use iced::{Rectangle, Vector, futures::StreamExt, mouse};
    use iced_test::{
        core::{
            clipboard,
            renderer::Headless,
            widget::{
                Id, Operation,
                operation::{self, Scrollable},
            },
        },
        runtime::{Action, UserInterface, task, user_interface},
    };
    #[derive(Default)]
    struct Offsets([Option<Vector>; 2], [f32; 2]);
    impl Operation for Offsets {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            bounds: Rectangle,
            content: Rectangle,
            offset: Vector,
            _: &mut dyn Scrollable,
        ) {
            for side in [Side::Before, Side::After] {
                if id == Some(&Id::new(side.scroll_id())) {
                    self.0[side.index()] = Some(offset);
                    self.1[side.index()] = content.width - bounds.width;
                }
            }
        }
    }
    let mut app = comparison_app();
    app.workspace.preferences.diff_before_share = 0.72;
    let id = app.preview().id;
    let before: String = (0..120)
        .map(|index| format!("line_{index} = ''\n"))
        .collect();
    let after = before.replace(
        "line_100 = ''",
        &format!("line_100 = '{}'", "wide source ".repeat(16)),
    );
    let _ = app.finish_preview(
        id,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: after,
                previous: Some(before),
                ..Default::default()
            },
            "py",
        )),
    );
    app.preview_mut().diff_scroll_x = 25.;
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1440., 920.);
    let mut cache = user_interface::Cache::default();
    for _ in 0..2 {
        cache = UserInterface::build(app.view(), size, cache, &mut renderer).into_cache();
    }
    let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
    let mut stream = task::into_stream(app.restore_preview_scroll()).unwrap();
    while let Some(action) = stream.next().await {
        if let Action::Widget(mut operation) = action {
            ui.operate(&renderer, operation.as_mut());
        }
    }
    cache = ui.into_cache();
    for (side, delta, expected) in [
        (Side::Before, Vector::new(-120., 0.), Vector::new(115., 0.)),
        (Side::After, Vector::new(40., 0.), Vector::new(85., 0.)),
        (Side::Before, Vector::new(0., -240.), Vector::new(85., 180.)),
        (Side::After, Vector::new(0., 95.), Vector::new(85., 109.)),
    ] {
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        let mut selector = iced_test::Selector::find(Id::new(side.scroll_id()));
        ui.operate(&renderer, &mut operation::black_box(&mut selector));
        let operation::Outcome::Some(Some(pane)) = selector.finish() else {
            panic!("Comparison pane must exist")
        };
        let mut messages = Vec::new();
        ui.update(
            &[iced::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels {
                    x: delta.x,
                    y: delta.y,
                },
            })],
            mouse::Cursor::Available(pane.visible_bounds().unwrap().center()),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(messages.iter().any(|message| matches!(message, Message::DiffScrolled { side: changed, .. } if *changed == side)));
        cache = ui.into_cache();
        let commands = iced::Task::batch(
            messages
                .into_iter()
                .map(|message| app.update(message))
                .collect::<Vec<_>>(),
        );
        let mut stream = task::into_stream(commands).unwrap();
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        while let Some(action) = stream.next().await {
            if let Action::Widget(mut operation) = action {
                ui.operate(&renderer, operation.as_mut());
            }
        }
        let mut offsets = Offsets::default();
        ui.operate(&renderer, &mut offsets);
        assert_eq!(offsets.0, [Some(expected); 2]);
        cache = ui.into_cache();
    }
    let _ = app.update(Message::ToggleDiffView(id));
    cache = UserInterface::build(app.view(), size, cache, &mut renderer).into_cache();
    let _ = app.update(Message::ToggleDiffView(id));
    let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
    let mut stream = task::into_stream(app.restore_preview_scroll()).unwrap();
    while let Some(action) = stream.next().await {
        if let Action::Widget(mut operation) = action {
            ui.operate(&renderer, operation.as_mut());
        }
    }
    let mut offsets = Offsets::default();
    ui.operate(&renderer, &mut offsets);
    assert_eq!(offsets.0, [Some(Vector::new(85., 109.)); 2]);
    assert!(offsets.1[0] > 115. && (offsets.1[0] - offsets.1[1]).abs() < 1.);
}

#[tokio::test]
async fn opening_changes_waits_for_the_saved_comparison_view() {
    use iced::futures::StreamExt;
    use iced::widget::Id;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("small.rs");
    std::fs::write(&path, "fn main() {}\n").unwrap();
    for args in [
        &["init"][..],
        &["add", "small.rs"],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--no-gpg-sign",
            "-m",
            "Initial",
        ],
    ] {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(directory.path())
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let source = "fn main() {\n    let value = 42;\n}\n";
    std::fs::write(&path, source).unwrap();
    for view in [DiffView::Unified, DiffView::SideBySide] {
        let mut app = App::new(Rc::new(I18n::new(Language::English)));
        app.loaded = true;
        app.workspace
            .create_space("Work".into(), vec![directory.path().to_owned()]);
        app.workspace.preferences.diff_view = view;
        let mut next = app.update(Message::OpenWorkingChange(path.clone()));
        for _ in 0..2 {
            let mut stream = task::into_stream(next).unwrap();
            let message = loop {
                if let Action::Output(message) = stream.next().await.unwrap()
                    && !matches!(message, Message::FileFacts(_, _, _))
                {
                    break message;
                }
            };
            next = app.update(message);
            assert!(app.preview().loading);
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
            assert!(ui.find(Id::new("source-code")).is_err());
            assert!(ui.find(Id::new("source-before")).is_err());
        }
        let mut stream = task::into_stream(next).unwrap();
        while let Some(action) = stream.next().await {
            if let Action::Output(message) = action {
                let _ = app.update(message);
            }
        }
        assert!(!app.preview().loading);
        let document = app.preview().document.as_ref().unwrap();
        assert_eq!(document.text, source);
        assert!(document.comparison.is_some());
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        let expected = match view {
            DiffView::Unified => "unified-number-0-0",
            DiffView::SideBySide => "source-before",
        };
        assert!(
            ui.find(Id::new(expected))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
    }
}

#[test]
fn closing_and_reopening_an_incomplete_preview_rejects_old_stages() {
    let mut app = app();
    let original = open_change(&mut app, "small.rs");
    let generation = app.generation;
    let _ = app.update(Message::FilePrepared(
        generation,
        original,
        Preparation::Text,
        Ok(Document::plain("current".into())),
    ));
    assert_eq!(app.preview().preparation, Preparation::Syntax);
    let _ = app.close_tab(original);
    let _ = app.reopen_closed_tab();
    let reopened = app.preview().id;
    assert_ne!(original, reopened);
    assert!(app.preview().loading);
    assert_eq!(app.preview().preparation, Preparation::Text);
    let _ = app.update(Message::FilePrepared(
        generation,
        original,
        Preparation::Syntax,
        Ok(Document::new("stale".into(), "rs")),
    ));
    let _ = app.update(Message::FilePrepared(
        generation + 1,
        reopened,
        Preparation::Text,
        Ok(Document::plain("wrong project".into())),
    ));
    let _ = app.update(Message::FilePrepared(
        generation,
        reopened,
        Preparation::Syntax,
        Ok(Document::new("wrong order".into(), "rs")),
    ));
    assert!(app.preview().document.is_none());
    let _ = app.update(Message::FilePrepared(
        generation,
        reopened,
        Preparation::Text,
        Err(Failure::Read),
    ));
    assert!(!app.preview().loading);
    assert_eq!(app.preview().error, Some(Failure::Read));
}

#[test]
fn expanded_ranges_remain_specific_to_each_tab_under_the_shared_mode() {
    use crate::{domain::changes::Source, ui::code::folding::Row};
    use iced::widget::Id;
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let mut app = app();
        app.workspace.preferences.diff_view = DiffView::Unified;
        app.i18n = Rc::new(I18n::new(language));
        let first = open_change(&mut app, "diff.rs");
        let tail = (0..40)
            .map(|index| format!("// unchanged {index}\n"))
            .collect::<String>();
        let original = format!("fn main() {{\n    let old = 1;\n    keep();\n}}\n{tail}");
        let current = format!("fn main() {{\n    let new = 2;\n    keep();\n}}\n{tail}");
        let document = Document::from_source(
            Source {
                text: current.clone(),
                previous: Some(original),
                ..Source::default()
            },
            "rs",
        );
        let _ = app.finish_preview(first, Ok(document));
        assert!(app.editor_buffer().is_none());
        app.preview_mut().scroll_y = 100.;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.click(Id::new("fold-unchanged")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.preview().folding.collapsed);
        assert_eq!(app.preview().scroll_y, 0.);
        assert_eq!(app.preview().folding.row(0), Row::Fold(0..1));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("folded-code-{suffix}")))
                .unwrap();
        }
        ui.click(Id::from(format!("unchanged-{first}-0"))).unwrap();
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(), [Message::ExpandUnchanged(id, range)] if *id == first && *range == (0..1))
        );
        for message in messages {
            let _ = app.update(message);
        }
        assert_eq!(app.preview().folding.row(0), Row::Line(0));
        let second = open(&mut app, "plain.rs");
        loaded(&mut app, second, "plain");
        assert!(!app.preview().folding.collapsed);
        let _ = app.update(Message::SelectTab(first));
        assert!(app.preview().folding.collapsed);
        let _ = app.update(Message::ToggleUnchanged(first));
        assert!(!app.preview().folding.collapsed);
        assert_eq!(app.preview().scroll_y, 100.);
        assert_eq!(app.preview().document.as_ref().unwrap().text, current);
        let _ = app.update(Message::ToggleUnchanged(first));
        app.preview_mut().revision = Some("commit".to_owned());
        assert!(app.preview().folding.collapsed);
        let refreshed = Document::new("clean\n".to_owned(), "rs");
        let _ = app.finish_preview(first, Ok(refreshed));
        assert!(!app.preview().folding.collapsed);
        assert_eq!(app.preview().scroll_y, 0.);
    }
}

#[test]
fn selecting_the_open_project_does_not_refresh_or_reset_its_state() {
    let mut app = app();
    let id = open(&mut app, "src/main.rs");
    loaded(&mut app, id, "current source");
    app.modules.git.branch = Some(crate::domain::repository::project::BranchKey {
        root: PathBuf::from("project"),
        reference: "refs/heads/feature".to_owned(),
    });
    app.modules.git.query = "search".to_owned();
    app.modules.git.history_scroll_y = 450.;
    let before = (app.generation, app.repo_request, app.file_request);
    let _ = app.update(Message::SelectProject(0, 0));
    assert_eq!((app.generation, app.repo_request, app.file_request), before);
    assert_eq!(app.preview().id, id);
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "current source"
    );
    assert_eq!(
        app.modules
            .git
            .branch
            .as_ref()
            .map(|key| key.reference.as_str()),
        Some("refs/heads/feature")
    );
    assert_eq!(app.modules.git.query, "search");
    assert_eq!(app.modules.git.history_scroll_y, 450.);
    assert!(!app.saving);
}

#[tokio::test]
async fn footer_copies_the_complete_active_file_path_and_falls_back_to_project() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, clipboard, task};
    let mut app = app();
    let path = PathBuf::from("project").join("src").join("main.rs");
    let _ = app.open_file(path.clone());
    let id = app.preview().id;
    loaded(&mut app, id, "source");
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let bounds = ui
        .click(iced::widget::Id::new("footer-path"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert!(
        bounds.width < 300.,
        "The copy target must fit the short path"
    );
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [Message::CopyPath]
    ));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(iced::widget::Id::new("footer-path")).unwrap();
    ui.tap_key(iced::keyboard::key::Named::Enter);
    assert!(matches!(
        ui.into_messages().collect::<Vec<_>>().as_slice(),
        [Message::CopyPath, Message::CopyPath]
    ));
    let mut previous = None;
    for expected in [path, PathBuf::from("project")] {
        let mut stream = task::into_stream(app.update(Message::CopyPath)).unwrap();
        match stream.next().await.unwrap() {
            Action::Clipboard(clipboard::Action::Write { contents, .. }) => {
                assert_eq!(contents, expected.to_string_lossy())
            }
            action => panic!("Expected a clipboard write, got {action:?}"),
        }
        let Action::Output(Message::PathCopied(request, copied)) = stream.next().await.unwrap()
        else {
            panic!("Expected copy feedback after the write");
        };
        assert_eq!(copied, expected);
        let _ = app.update(Message::PathCopied(request, copied));
        if let Some(previous) = previous {
            let _ = app.update(Message::ClearCopiedPath(previous));
        }
        assert!(app.footer_path_was_copied());
        previous = Some(request);
        let _ = app.close_tab(id);
    }
    for language in [Language::English, Language::Russian, Language::Spanish] {
        app.i18n = Rc::new(I18n::new(language));
        for theme in [iced::Theme::Dark, iced::Theme::Light] {
            let success = crate::ui::theme::GREEN.resolve(&theme).into_rgba8();
            assert_eq!(footer_hint_pixel(&app, &theme, true), success);
        }
    }
    let theme = iced::Theme::Dark;
    let success = crate::ui::theme::GREEN.resolve(&theme).into_rgba8();
    assert_ne!(footer_hint_pixel(&app, &theme, false), success);
    let _ = app.update(Message::ClearCopiedPath(previous.unwrap()));
    assert!(!app.footer_path_was_copied());
    assert_ne!(footer_hint_pixel(&app, &theme, true), success);
}

// Sample the bottom padding of the hover hint, above the footer button and clear of its text.
fn footer_hint_pixel(app: &App, theme: &iced::Theme, hover: bool) -> [u8; 4] {
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (900., 500.), app.view());
    let path = ui
        .find(iced::widget::Id::new("footer-path"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    if hover {
        let position = path.center();
        ui.point_at(position);
        ui.simulate([iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position,
        })]);
    }
    let directory = tempfile::tempdir().unwrap();
    ui.snapshot(theme)
        .unwrap()
        .matches_image(directory.path().join("footer"))
        .unwrap();
    let png = std::fs::read_dir(directory.path())
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let image = image::open(png).unwrap().into_rgba8();
    let scale = image.width() as f32 / 900.;
    image
        .get_pixel(
            (path.center_x() * scale) as u32,
            ((path.y - 10.) * scale) as u32,
        )
        .0
}

#[test]
fn switching_tabs_reuses_documents_and_restores_both_scroll_axes() {
    let mut app = app();
    let first = open(&mut app, "src/first.rs");
    loaded(&mut app, first, "first");
    let document = app.preview().document.as_ref().unwrap().text.as_ptr();
    let _ = app.update(Message::CodeScrolled {
        id: first,
        x: 180.,
        y: 640.,
    });
    let second = open(&mut app, "src/second.rs");
    loaded(&mut app, second, "second");
    let _ = app.update(Message::CodeScrolled {
        id: second,
        x: 35.,
        y: 90.,
    });

    assert_eq!(open(&mut app, "src/first.rs"), first);
    assert_eq!(app.tabs.files.len(), 2);
    assert_eq!(
        app.preview().document.as_ref().unwrap().text.as_ptr(),
        document
    );
    assert_eq!(
        (app.preview().scroll_x, app.preview().scroll_y),
        (180., 640.)
    );
    assert!(!app.preview().loading);
    assert_eq!(
        app.files.selected_path,
        Some(PathBuf::from("project/src/first.rs"))
    );

    let _ = app.update(Message::SelectTab(second));
    assert_eq!((app.preview().scroll_x, app.preview().scroll_y), (35., 90.));
    let _ = app.update(Message::SelectTab(first));
    assert_eq!(app.preview().id, first);
    let _ = app.update(Message::SelectTab(second));
    assert_eq!(app.preview().id, second);
}

#[test]
fn finder_metadata_cannot_replace_the_current_file() {
    let mut app = app();
    let id = open(&mut app, "source.rs");
    let path = app.workspace.directory().unwrap().join(".DS_Store");
    let _ = app.open_file(path);
    assert_eq!(app.preview().id, id);
}

#[test]
fn wide_commit_tab_keeps_its_label_clear_of_the_close_button() {
    use iced::widget::Id;
    let mut app = app();
    let filename = format!("{}.vue", "W".repeat(40));
    let id = open(&mut app, &filename);
    app.preview_mut().revision = Some("51ad1920123456789".into());
    let label = crate::ui::tab_label::label(&filename, app.preview().revision.as_deref());
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings {
            default_font: theme::font(),
            ..iced::Settings::default()
        },
        (1920., 720.),
        app.view(),
    );
    let text = ui.find(label.as_str()).unwrap().visible_bounds().unwrap();
    let close_id = Id::from(format!("close-file-tab-{id}"));
    let close = ui.find(close_id.clone()).unwrap().visible_bounds().unwrap();
    assert!(
        text.x + text.width < close.x,
        "The commit label must not cover the close button"
    );
    ui.click(close_id).unwrap();
    assert!(
        ui.into_messages()
            .any(|message| matches!(message, Message::CloseTab(target) if target == id))
    );
}

#[test]
fn middle_click_closes_only_its_tab_and_wheel_scrolling_keeps_tabs() {
    use iced::{Event, mouse, widget::Id};
    let mut app = app();
    let first = open(&mut app, "first.rs");
    let second = open(&mut app, "second.rs");
    let third = open(&mut app, "third.rs");
    for target in [second, third, first] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        let bounds = ui
            .find(Id::from(format!("file-tab-{target}")))
            .unwrap()
            .visible_bounds()
            .unwrap();
        ui.point_at(bounds.center());
        ui.simulate([Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0., y: -1. },
        })]);
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)),
        ]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(matches!(messages.as_slice(), [Message::CloseTab(id)] if *id == target));
        let _ = app.update(messages.into_iter().next().unwrap());
        assert!(!app.tabs.files.iter().any(|tab| tab.id == target));
        if target == second {
            assert_eq!(app.preview().id, third);
        }
    }
    assert!(app.preview().title.is_empty());
}

#[test]
fn close_shortcut_closes_tabs_without_exiting_and_keeps_their_documents_for_reopening() {
    use iced::keyboard::{Event, Key, Modifiers, key};
    let event = |name: &str, code, modifiers| {
        iced::Event::Keyboard(Event::KeyPressed {
            key: Key::Character(name.into()),
            modified_key: Key::Character(name.into()),
            physical_key: key::Physical::Code(code),
            location: iced::keyboard::Location::Standard,
            modifiers,
            repeat: false,
            text: None,
        })
    };
    let mut app = app();
    let first = open(&mut app, "first.rs");
    loaded(&mut app, first, "first");
    let second = open(&mut app, "second.rs");
    loaded(&mut app, second, "second");
    let document = app.preview().document.as_ref().unwrap().text.as_ptr();
    for expected in [Some("first.rs"), None, None] {
        let _ = app
            .update(crate::app::shortcut(event("w", key::Code::KeyW, Modifiers::COMMAND)).unwrap());
        assert_eq!(app.tabs.files.len(), 1);
        assert_eq!(
            app.preview().path,
            expected.map(|path| PathBuf::from("project").join(path))
        );
    }
    for expected in ["first.rs", "second.rs"] {
        let _ = app.update(
            crate::app::shortcut(event(
                "t",
                key::Code::KeyT,
                Modifiers::COMMAND | Modifiers::SHIFT,
            ))
            .unwrap(),
        );
        assert_eq!(
            app.preview().path,
            Some(PathBuf::from("project").join(expected))
        );
    }
    assert_eq!(
        app.preview().document.as_ref().unwrap().text.as_ptr(),
        document
    );
}

#[test]
fn closing_the_active_tab_keeps_tabs_during_dialogs_and_settings() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    let second = open(&mut app, "second.rs");
    app.space_draft = Some(crate::app::spaces::Draft::default());
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.preview().id, second);
    app.space_draft = None;
    app.navigation = crate::app::Navigation::Settings;
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.preview().id, second);
    app.navigation = crate::app::Navigation::Files;
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.preview().id, first);
    let _ = app.update(Message::CloseActiveTab);
    assert!(app.preview().title.is_empty());
    let _ = app.update(Message::CloseActiveTab);
    assert!(app.preview().title.is_empty());
}

#[test]
fn closed_tabs_reopen_in_reverse_order_with_cached_documents_and_scroll_positions() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    loaded(&mut app, first, "first");
    let first_document = app.preview().document.as_ref().unwrap().text.as_ptr();
    app.preview_mut().scroll_x = 45.;
    app.preview_mut().scroll_y = 320.;
    let second = open(&mut app, "second.rs");
    loaded(&mut app, second, "second");
    let second_document = app.preview().document.as_ref().unwrap().text.as_ptr();
    let _ = app.update(Message::CloseTab(first));
    let _ = app.update(Message::CloseActiveTab);
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.tabs.closed.len(), 2);

    app.space_draft = Some(crate::app::spaces::Draft::default());
    let _ = app.update(Message::ReopenClosedTab);
    assert!(app.preview().path.is_none());
    app.space_draft = None;
    app.navigation = crate::app::Navigation::Settings;
    let _ = app.update(Message::ReopenClosedTab);
    assert!(app.preview().path.is_none());
    app.navigation = crate::app::Navigation::Files;

    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().title, "second.rs");
    assert_ne!(app.preview().id, second);
    assert_eq!(
        app.preview().document.as_ref().unwrap().text.as_ptr(),
        second_document
    );
    assert!(!app.preview().loading);
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().title, "first.rs");
    assert_ne!(app.preview().id, first);
    assert_eq!(
        app.preview().document.as_ref().unwrap().text.as_ptr(),
        first_document
    );
    assert_eq!(
        (app.preview().scroll_x, app.preview().scroll_y),
        (45., 320.)
    );
    assert_eq!(app.files.selected_path, app.preview().path);
    let active = app.preview().id;
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().id, active);
    assert_eq!(app.tabs.files.len(), 2);
}

#[test]
fn closed_documents_have_a_byte_budget_without_losing_tab_history() {
    let mut app = app();
    // Distinct lines exercise eviction even when repeated lines share their allocations.
    // The sample exceeds twice the budget even with smaller allocations on 32-bit targets.
    let text: String = (0..10_000)
        .map(|index| format!("let value_{index} = {index}; // Closed preview.\n"))
        .collect();
    let mut documents = Vec::new();
    let mut original_bytes = 0;
    for index in 0..20 {
        let id = open(&mut app, &format!("file-{index}.rs"));
        let document = Document::plain(text.clone());
        original_bytes += document.memory_bytes();
        let _ = app.finish_preview(id, Ok(document));
        documents.push(Arc::downgrade(app.preview().document.as_ref().unwrap()));
        app.preview_mut().scroll_y = index as f32 * 24.;
        let _ = app.close_tab(id);
    }
    let retained: usize = app
        .tabs
        .closed
        .iter()
        .filter_map(|preview| preview.document.as_ref())
        .map(|document| document.memory_bytes())
        .sum();
    eprintln!(
        "Closed documents: {} bytes before budget, {} bytes retained",
        original_bytes, retained
    );
    assert!(original_bytes > CLOSED_DOCUMENT_BYTES * 2);
    assert!(retained <= CLOSED_DOCUMENT_BYTES);
    assert!(documents[0].upgrade().is_none());
    assert!(documents[19].upgrade().is_some());
    assert_eq!(app.tabs.closed.len(), 20);
    for index in (0..20).rev() {
        let _ = app.reopen_closed_tab();
        assert_eq!(app.preview().title, format!("file-{index}.rs"));
        assert_eq!(app.preview().scroll_y, index as f32 * 24.);
        assert_eq!(app.preview().loading, app.preview().document.is_none());
    }
}

#[tokio::test]
async fn suspended_pages_reopen_from_disk_and_detect_changed_files() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.txt");
    let content = "a\n".repeat(400_000);
    std::fs::write(&path, &content).unwrap();
    let source = Source::Working {
        compare: false,
        root: directory.path().into(),
        path: path.clone(),
    };
    let first = source
        .clone()
        .read_page(TextCursor::default(), None)
        .await
        .unwrap();
    let page = first.page.unwrap();
    let second = source
        .clone()
        .read_page(page.next.unwrap(), page.version)
        .await
        .unwrap();
    let second_page = second.page.unwrap();
    for changed in [false, true] {
        let mut app = app();
        let id = open(&mut app, "large.txt");
        app.preview_mut().source = Some(source.clone());
        app.preview_mut().page_history = vec![page.cursor];
        let _ = app.finish_preview(id, Ok(second.clone()));
        app.preview_mut().scroll_y = 240.;
        let _ = app.close_tab(id);
        app.tabs.trim_closed_documents(0);
        assert!(app.tabs.closed[0].document.is_none());
        if changed {
            std::fs::write(&path, "changed\n").unwrap();
        }
        let mut actions = task::into_stream(app.reopen_closed_tab()).unwrap();
        let mut loaded = None;
        while let Some(action) = actions.next().await {
            if let Action::Output(Message::FilePrepared(_, _, Preparation::Text, result)) = action {
                loaded = Some(result.unwrap());
            }
        }
        let loaded = loaded.unwrap();
        assert_eq!(
            loaded.page.unwrap().cursor,
            if changed {
                TextCursor::default()
            } else {
                second_page.cursor
            }
        );
        let id = app.preview().id;
        let _ = app.continue_preview(id, Preparation::Text, Ok(loaded.clone()));
        let _ = app.finish_preview(id, Ok(loaded));
        assert_eq!(app.preview().scroll_y, if changed { 0. } else { 240. });
        assert_eq!(app.preview().page_history.len(), usize::from(!changed));
    }
}

#[test]
fn suspended_comparisons_restore_expanded_folds_only_for_matching_content() {
    use crate::ui::code::folding::Row;
    for changed in [false, true] {
        let mut app = comparison_app();
        let id = app.preview().id;
        let _ = app.toggle_unchanged(id);
        let document = app.preview().document.as_ref().unwrap().as_ref().clone();
        let range = (0..app.preview().folding.len(&document))
            .find_map(|index| match app.preview().folding.row(index) {
                Row::Fold(range) => Some(range),
                Row::Line(_) => None,
            })
            .unwrap();
        let _ = app.expand_unchanged(id, range.clone());
        let count = app.preview().folding.len(&document);
        app.preview_mut().scroll_y = 96.;
        app.preview_mut().diff_scroll_y = 144.;
        let _ = app.close_tab(id);
        app.tabs.trim_closed_documents(0);
        assert!(app.tabs.closed[0].document.is_none());
        let _ = app.reopen_closed_tab();
        let id = app.preview().id;
        let _ = app.continue_preview(
            id,
            Preparation::Text,
            Ok(Document::plain(document.text.clone())),
        );
        let restored = if changed {
            Document::from_source(
                crate::domain::changes::Source {
                    text: format!("new_entry = 1\n{}", document.text),
                    previous: Some(document.text),
                    ..Default::default()
                },
                "py",
            )
        } else {
            document
        };
        let _ = app.finish_preview(id, Ok(restored));
        let preview = app.preview();
        assert!(preview.suspended.is_none());
        assert!(preview.folding.collapsed);
        if changed {
            assert!(preview.folding.len(preview.document.as_ref().unwrap()) < count);
            assert_eq!(preview.diff_scroll_y, 0.);
        } else {
            assert_eq!(
                preview.folding.len(preview.document.as_ref().unwrap()),
                count
            );
            assert_eq!((preview.scroll_y, preview.diff_scroll_y), (96., 144.));
            assert!(matches!(preview.folding.row(range.start), Row::Line(_)));
        }
    }
}

#[test]
fn restoring_tabs_skips_open_duplicates_and_projects_keep_their_closure_history() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    loaded(&mut app, first, "first");
    let second = open(&mut app, "second.rs");
    loaded(&mut app, second, "second");
    let _ = app.close_tab(first);
    let _ = app.close_tab(second);
    let manual = open(&mut app, "second.rs");
    let _ = app.update(Message::Refresh);
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.tabs.files.len(), 2);
    assert_eq!(app.preview().title, "first.rs");
    assert!(app.tabs.files.iter().any(|tab| tab.id == manual));
    let _ = app.update(Message::CloseActiveTab);
    app.workspace
        .create_space("Other".into(), vec![PathBuf::from("other")]);
    let _ = app.load_directory();
    let _ = app.update(Message::ReopenClosedTab);
    assert!(app.preview().path.is_none());
    assert!(app.tabs.closed.is_empty());
    app.workspace.select_project(0, 0);
    let _ = app.load_directory();
    assert_eq!(app.preview().title, "second.rs");
    assert!(app.preview().loading);
    assert_eq!(app.tabs.closed.len(), 1);
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().title, "first.rs");
    assert_eq!(app.preview().document.as_ref().unwrap().text, "first");
    assert_eq!(app.tabs.files.len(), 2);
}

#[test]
fn switching_projects_restores_tabs_documents_positions_and_pending_reads() {
    let mut app = app();
    let ready = open(&mut app, "ready.rs");
    loaded(&mut app, ready, "ready source");
    let _ = app.update(Message::CodeScrolled {
        id: ready,
        x: 21.,
        y: 64.,
    });
    let pending = open(&mut app, "pending.rs");
    assert!(app.preview().loading);
    let ready_document = Arc::clone(
        app.tabs
            .files
            .iter()
            .find(|tab| tab.id == ready)
            .unwrap()
            .document
            .as_ref()
            .unwrap(),
    );
    let _ = app.close_tab(ready);
    assert_eq!(app.tabs.closed.len(), 1);

    app.workspace
        .create_space("Other".into(), vec![PathBuf::from("other")]);
    let _ = app.load_directory();
    assert!(app.preview().path.is_none());
    assert!(app.tabs.closed.is_empty());
    loaded(&mut app, pending, "stale result");
    assert!(app.preview().path.is_none());
    assert!(app.preview().document.is_none());

    app.workspace.select_project(0, 0);
    let _ = app.load_directory();
    assert_eq!(app.preview().id, pending);
    assert_eq!(app.preview().title, "pending.rs");
    assert!(app.preview().loading);
    assert_eq!(app.tabs.closed.len(), 1);
    let _ = app.update(Message::FilePrepared(
        app.generation - 1,
        pending,
        Preparation::Text,
        Ok(Document::new("stale".into(), "rs")),
    ));
    assert!(app.preview().loading);
    assert!(app.preview().document.is_none());
    loaded(&mut app, pending, "restored source");
    assert!(!app.preview().loading);
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "restored source"
    );

    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().title, "ready.rs");
    assert_eq!((app.preview().scroll_x, app.preview().scroll_y), (21., 64.));
    assert!(Arc::ptr_eq(
        &ready_document,
        app.preview().document.as_ref().unwrap()
    ));
}

#[test]
fn protected_drafts_travel_with_their_project_when_switches_bypass_the_prompt() {
    let mut app = app();
    let id = open(&mut app, "draft.rs");
    let _ = app.finish_preview(id, Ok(Document::new("draft text".into(), "rs")));
    let buffer = app.preview_mut().editor.as_mut().unwrap();
    buffer.saving = true;
    let document = Arc::clone(app.preview().document.as_ref().unwrap());

    app.workspace
        .create_space("Other".into(), vec![PathBuf::from("other")]);
    let _ = app.load_directory();
    assert!(app.preview().path.is_none());
    let stashed = app
        .tabs
        .stash
        .iter()
        .find(|(root, _)| *root == PathBuf::from("project"))
        .unwrap();
    assert!(stashed.1.files[0].editor.is_some());
    assert!(stashed.1.files[0].document.is_some());

    app.workspace.select_project(0, 0);
    let _ = app.load_directory();
    assert_eq!(app.preview().id, id);
    assert_eq!(app.preview().title, "draft.rs");
    let buffer = app.preview().editor.as_ref().unwrap();
    assert!(buffer.saving);
    assert_eq!(buffer.document.text.as_str(), "draft text");
    assert!(Arc::ptr_eq(
        &document,
        app.preview().document.as_ref().unwrap()
    ));
}

#[test]
fn the_stash_keeps_only_the_four_most_recent_projects() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    loaded(&mut app, first, "first");
    for index in 0..5 {
        app.workspace.create_space(
            format!("Space {index}"),
            vec![PathBuf::from(format!("root-{index}"))],
        );
        let _ = app.load_directory();
        let id = open(&mut app, "tab.rs");
        loaded(&mut app, id, "background source");
    }
    assert_eq!(app.tabs.stash.len(), 4);
    assert!(
        app.tabs
            .stash
            .iter()
            .all(|(root, _)| *root != PathBuf::from("project"))
    );

    app.workspace.select_project(3, 0);
    let _ = app.load_directory();
    assert_eq!(
        app.preview().title,
        PathBuf::from("project").join("tab.rs").to_string_lossy()
    );
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "background source"
    );
    // Restoring a project removes its entry while the departing project joins the stash.
    assert_eq!(app.tabs.stash.len(), 3);

    app.workspace.select_project(0, 0);
    let _ = app.load_directory();
    assert_eq!(app.preview().title, "first.rs");
    assert!(app.preview().document.is_none());
    assert!(app.preview().loading);
    assert_eq!(app.tabs.stash.len(), 4);
}

#[tokio::test]
async fn stashed_documents_beyond_the_budget_reload_from_disk_on_return() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("large.txt");
    let content = "stashed line\n".repeat(1_400_000);
    std::fs::write(&path, &content).unwrap();
    let mut app = app();
    let id = open(&mut app, "large.txt");
    app.preview_mut().source = Some(Source::Working {
        compare: false,
        root: directory.path().to_owned(),
        path: path.clone(),
    });
    let _ = app.finish_preview(id, Ok(Document::plain(content.clone())));
    assert!(app.preview().document.is_some());
    app.preview_mut().scroll_y = 240.;

    app.workspace
        .create_space("Other".into(), vec![PathBuf::from("other")]);
    let _ = app.load_directory();
    let stashed = app
        .tabs
        .stash
        .iter()
        .find(|(root, _)| *root == PathBuf::from("project"))
        .unwrap();
    let preview = &stashed.1.files[0];
    assert!(preview.document.is_none());
    assert!(preview.suspended.is_some());
    assert!(preview.editor.is_none());

    app.workspace.select_project(0, 0);
    let mut actions = task::into_stream(app.sync_preview_project()).unwrap();
    let mut loaded = None;
    while let Some(action) = actions.next().await {
        if let Action::Output(Message::FilePrepared(_, _, Preparation::Text, result)) = action {
            loaded = Some(result.unwrap());
        }
    }
    let loaded = loaded.expect("The restored preview must reread its document");
    assert!(loaded.page.is_some());
    assert_eq!(loaded.text, content[..loaded.text.len()]);
    let _ = app.continue_preview(id, Preparation::Text, Ok(loaded.clone()));
    let _ = app.finish_preview(id, Ok(loaded));
    assert!(!app.preview().loading);
    assert!(app.preview().document.is_some());
    assert_eq!(app.preview().scroll_y, 240.);
}

#[test]
fn restoring_pending_or_failed_tabs_retries_and_rejects_previous_read_results() {
    let mut app = app();
    for failure in [false, true] {
        let old = open(&mut app, "pending.rs");
        if failure {
            let _ = app.finish_preview(old, Err(Failure::Read));
        }
        let _ = app.close_tab(old);
        let _ = app.update(Message::ReopenClosedTab);
        let restored = app.preview().id;
        assert_ne!(restored, old);
        assert!(app.preview().loading);
        assert!(app.preview().error.is_none());
        loaded(&mut app, old, "outdated");
        assert!(app.preview().loading);
        loaded(&mut app, restored, "restored");
        assert_eq!(app.preview().document.as_ref().unwrap().text, "restored");
        assert!(!app.preview().loading);
    }
}

#[test]
fn pending_reads_finish_in_their_tab_and_cannot_reopen_closed_tabs() {
    let mut app = app();
    let first = open(&mut app, "first.rs");
    let second = open(&mut app, "second.rs");
    loaded(&mut app, first, "first result");
    assert_eq!(app.preview().id, second);
    assert!(app.preview().loading);
    let _ = app.update(Message::SelectTab(first));
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "first result"
    );

    let _ = app.update(Message::CloseTab(second));
    loaded(&mut app, second, "closed result");
    assert_eq!(app.tabs.files.len(), 1);
    assert_eq!(app.preview().id, first);
    let reopened = open(&mut app, "second.rs");
    assert_ne!(reopened, second);
    loaded(&mut app, second, "late result");
    assert!(app.preview().loading);
    loaded(&mut app, reopened, "reopened result");
    assert_eq!(
        app.preview().document.as_ref().unwrap().text,
        "reopened result"
    );

    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.preview().id, first);
    let _ = app.update(Message::CloseActiveTab);
    assert!(app.preview().title.is_empty());
    loaded(&mut app, first, "late first result");
    assert!(app.preview().document.is_none());
}

#[test]
fn f4_opens_the_working_file_from_a_comparison_or_commit_and_reuses_its_tab() {
    use iced::{
        event::Status,
        keyboard::{
            Event, Key, Location, Modifiers,
            key::{Code, Named, Physical},
        },
    };
    let mut app = app();
    let window = iced::window::Id::unique();
    app.window_id = Some(window);
    let press_f4 = |app: &mut App| {
        let _ = app.update(Message::Shortcut(super::super::shortcuts::Event::Key(
            window,
            Event::KeyPressed {
                key: Key::Named(Named::F4),
                modified_key: Key::Named(Named::F4),
                physical_key: Physical::Code(Code::F4),
                location: Location::Standard,
                modifiers: Modifiers::NONE,
                repeat: false,
                text: None,
            },
            Status::Ignored,
        )));
    };
    let relative = "nested/src/lib.rs";
    let comparison = open_change(&mut app, relative);
    press_f4(&mut app);
    let working = app.preview().id;
    assert_ne!(working, comparison);
    assert_eq!(
        app.preview().path.as_deref(),
        Some(Path::new("project/nested/src/lib.rs"))
    );
    assert!(matches!(
        &app.preview().source,
        Some(Source::Working { compare: false, .. })
    ));
    assert_eq!(app.tabs.files.len(), 2);

    let _ = app.open_git_revision("project/nested".into(), "src/lib.rs".into(), "a".repeat(40));
    press_f4(&mut app);
    assert_eq!(app.preview().id, working);
    assert_eq!(app.tabs.files.len(), 3);
    press_f4(&mut app);
    assert_eq!(app.preview().id, working);
    assert_eq!(app.tabs.files.len(), 3);
}

#[test]
fn commit_versions_have_separate_tabs_from_working_files() {
    let mut app = app();
    let working = open(&mut app, "src/lib.rs");
    loaded(&mut app, working, "working");
    let commit = Commit {
        id: "a".repeat(40),
        parents: Vec::new(),
        subject: "Snapshot".to_owned(),
        author: "Author".to_owned(),
        signature: String::new(),
        committed: String::new(),
        is_current_author: false,
        date: "2026-11-08".to_owned(),
        timestamp: 0,
        refs: String::new(),
        graph: GraphRow::default(),
    };
    let file = ChangedFile {
        original: None,
        path: "src/lib.rs".to_owned(),
        status: 'M',
    };
    let source = Source::Commit {
        root: PathBuf::from("project"),
        commit: Box::new(commit.clone()),
        file: file.clone(),
    };
    let _ = app.open_source(source.clone());
    let historical = app.preview().id;
    loaded(&mut app, historical, "historical");
    let _ = app.open_source(source);
    assert_eq!(app.tabs.files.len(), 2);
    assert_eq!(app.preview().id, historical);
    assert_eq!(app.preview().revision.as_deref(), Some(commit.id.as_str()));
    let _ = app.update(Message::OpenWorkingSource);
    assert_eq!(app.preview().id, working);
    assert_eq!(open(&mut app, "src/lib.rs"), working);
    assert_eq!(app.preview().document.as_ref().unwrap().text, "working");

    let _ = app.open_source(Source::Commit {
        root: PathBuf::from("project"),
        commit: Box::new(Commit {
            id: "b".repeat(40),
            ..commit
        }),
        file,
    });
    assert_eq!(app.tabs.files.len(), 3);
    let _ = app.close_tab(historical);
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.tabs.files.len(), 3);
    assert_eq!(
        app.preview().revision.as_deref(),
        Some("a".repeat(40).as_str())
    );
    assert_eq!(app.preview().document.as_ref().unwrap().text, "historical");
    assert!(!app.preview().loading);
}

#[test]
fn refresh_keeps_tabs_and_project_changes_reject_pending_reads() {
    let mut app = app();
    let ready = open(&mut app, "ready.rs");
    loaded(&mut app, ready, "ready");
    let pending = open(&mut app, "pending.rs");
    let generation = app.generation;
    let _ = app.update(Message::Refresh);
    assert_eq!(app.tabs.files.len(), 2);
    assert_eq!(app.preview().id, pending);
    let _ = app.update(Message::FileLoaded(generation, pending, Err(Failure::Read)));
    assert!(app.preview().loading);
    loaded(&mut app, pending, "after refresh");
    assert!(!app.preview().loading);
    let _ = app.update(Message::SelectTab(ready));
    assert_eq!(app.preview().document.as_ref().unwrap().text, "ready");

    app.workspace
        .create_space("Other".to_owned(), vec![PathBuf::from("other")]);
    let _ = app.load_directory();
    loaded(&mut app, pending, "old project");
    assert!(app.preview().title.is_empty());
    assert!(app.preview().document.is_none());
}

#[test]
fn reopening_failed_files_retries_in_the_same_tab_slot() {
    let mut app = app();
    let first = open(&mut app, "failed.rs");
    let _ = app.update(Message::FileLoaded(
        app.generation,
        first,
        Err(Failure::Read),
    ));
    let retry = open(&mut app, "failed.rs");
    assert_eq!(app.tabs.files.len(), 1);
    assert_ne!(retry, first);
    assert!(app.preview().loading);
    loaded(&mut app, first, "stale");
    assert!(app.preview().loading);
    loaded(&mut app, retry, "retried");
    assert_eq!(app.preview().document.as_ref().unwrap().text, "retried");
}

#[test]
fn closing_a_tab_does_not_trigger_its_selection_button() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let first = open(&mut app, "src/first.rs");
        loaded(&mut app, first, "first");
        let second = open(&mut app, "src/second.rs");
        loaded(&mut app, second, "second");
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings {
                default_font: theme::font(),
                ..Default::default()
            },
            (1080., 720.),
            app.view(),
        );
        ui.click(iced::widget::Id::from(format!("close-file-tab-{first}")))
            .unwrap();
        let messages: Vec<_> = ui.into_messages().collect();
        assert!(matches!(messages.as_slice(), [Message::CloseTab(id)] if *id == first));
        let _ = app.update(messages.into_iter().next().unwrap());
        assert_eq!(app.preview().id, second);
    }
}

#[tokio::test]
async fn switching_tabs_restores_widget_offsets_and_reveals_overflowed_tabs() {
    use iced::{Rectangle, Vector, futures::StreamExt};
    use iced_test::{
        core::{
            renderer::Headless,
            widget::{Id, Operation, operation::Scrollable},
        },
        runtime::{Action, UserInterface, task, user_interface},
    };

    #[derive(Default)]
    struct Offsets {
        code: Option<Vector>,
        tabs: Option<Vector>,
    }
    impl Operation for Offsets {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _: Rectangle,
            _: Rectangle,
            translation: Vector,
            _: &mut dyn Scrollable,
        ) {
            if id == Some(&Id::new("source-code")) {
                self.code = Some(translation);
            }
            if id == Some(&Id::new("file-tabs")) {
                self.tabs = Some(translation);
            }
        }
    }

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".to_owned(), vec![root.to_owned()]);
    let source: String = (1..=300)
        .map(|index| format!("let line_{index} = \"{}\";\n", "wide source ".repeat(20)))
        .collect();
    let mut ids = Vec::new();
    for number in 0..8 {
        let name = if number % 2 == 0 {
            format!("{}_file_{number}.rs", "W".repeat(32))
        } else {
            format!("file_{number}.rs")
        };
        let path = root.join(name);
        std::fs::write(&path, &source).unwrap();
        let _ = app.open_file(path);
        let id = app.preview().id;
        loaded(&mut app, id, &source);
        ids.push(id);
    }
    let first = ids[0];
    let last = ids[7];
    let _ = app.update(Message::CodeScrolled {
        id: first,
        x: 180.,
        y: 640.,
    });
    let _ = app.update(Message::CodeScrolled {
        id: last,
        x: 35.,
        y: 90.,
    });
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1080., 720.);
    let mut cache = user_interface::Cache::default();
    for _ in 0..2 {
        cache = UserInterface::build(app.view(), size, cache, &mut renderer).into_cache();
    }
    for (id, expected) in [
        (first, Vector::new(180., 640.)),
        (last, Vector::new(35., 90.)),
        (first, Vector::new(180., 640.)),
    ] {
        let commands = app.update(Message::SelectTab(id));
        let mut stream = task::into_stream(commands).unwrap();
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        while let Some(action) = stream.next().await {
            match action {
                Action::Widget(mut operation) => {
                    ui.operate(&renderer, operation.as_mut());
                }
                Action::Output(message) => messages.push(message),
                _ => {}
            }
        }
        let mut offsets = Offsets::default();
        ui.operate(&renderer, &mut offsets);
        assert_eq!(offsets.code, Some(expected));
        let tabs = offsets.tabs.unwrap();
        assert_eq!(tabs.x > 0., id == last);
        let mut selector = iced_test::Selector::find(Id::from(format!("file-tab-{id}")));
        ui.operate(
            &renderer,
            &mut iced_test::core::widget::operation::black_box(&mut selector),
        );
        let iced_test::core::widget::operation::Outcome::Some(Some(tab)) = selector.finish() else {
            panic!("The active tab must exist");
        };
        assert!(
            tab.visible_bounds().is_some(),
            "The active tab must remain visible"
        );
        cache = ui.into_cache();
        for message in messages {
            let _ = app.update(message);
        }
    }
}

#[test]
fn markdown_buttons_stay_beside_the_overflow_menu_in_every_language() {
    use iced::widget::Id;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.panes = iced::widget::pane_grid::State::new(crate::app::Panel::Workspace).0;
        let markdown = open(&mut app, "guide.markdown");
        let _ = app.finish_preview(markdown, Ok(Document::new("# Guide".into(), "markdown")));
        for name in ["first.txt", "second.txt", "third.txt"] {
            open(&mut app, name);
        }
        // Leave enough room for the four tabs and only one additional button.
        let width = {
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (2000., 720.), app.view());
            let header = ui.find(Id::new("file-tabs-header")).unwrap().bounds();
            2000. - header.width + 4. * theme::FILE_TAB_MIN_WIDTH + theme::FILE_TAB_TOOL_SIZE
        };
        let size = (width, 720.);
        {
            let mut ui = iced_test::Simulator::with_size(diff_settings(), size, app.view());
            assert!(ui.find(Id::new("open-tabs")).is_err());
            assert!(ui.find(Id::new("markdown-source")).is_err());
        }
        let _ = app.select_tab(markdown);
        let mut ui = iced_test::Simulator::with_size(diff_settings(), size, app.view());
        let menu = ui
            .find(Id::new("open-tabs"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let mut right = menu.x + menu.width;
        for id in ["markdown-source", "markdown-split", "markdown-preview"] {
            let bounds = ui.click(Id::new(id)).unwrap().visible_bounds().unwrap();
            assert!(bounds.x >= right);
            assert_eq!(bounds.width, theme::FILE_TAB_TOOL_HEIGHT);
            right = bounds.x + bounds.width;
        }
        let modes: Vec<_> = ui
            .into_messages()
            .map(|message| {
                let Message::SetMarkdownViewMode(tab, mode) = message else {
                    panic!("Unexpected tab action");
                };
                assert_eq!(tab, markdown);
                mode
            })
            .collect();
        assert_eq!(
            modes,
            [
                MarkdownViewMode::Source,
                MarkdownViewMode::Split,
                MarkdownViewMode::Preview
            ]
        );
    }
}

#[test]
fn overflow_arrow_lists_open_tabs_and_selects_a_hidden_file_in_every_language() {
    use iced::widget::Id;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.loaded = true;
        app.workspace
            .create_space("Work".into(), vec![PathBuf::from("project")]);
        let first = open(&mut app, "first.rs");
        {
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
            assert!(ui.find(Id::new("open-tabs")).is_err());
        }
        let mut ids = vec![first];
        for index in 1..12 {
            ids.push(open(&mut app, &format!("file-{index}.rs")));
        }
        {
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (6000., 720.), app.view());
            assert!(ui.find(Id::new("open-tabs")).is_err());
        }
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        ui.click(Id::new("open-tabs")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.tabs.menu.is_some());
        let target = ids[4];
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        ui.click(Id::from(format!("open-file-tab-{target}")))
            .unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert_eq!(app.preview().id, target);
        assert_eq!(app.tabs.files.len(), ids.len());
        assert!(app.tabs.menu.is_none());
        let _ = app.update(Message::OpenTabMenu(iced::Point::new(500., 100.)));
        let _ = app.update(Message::DismissDialog);
        assert!(app.tabs.menu.is_none());
        assert_eq!(app.preview().id, target);
    }
}

#[test]
fn remote_comparison_keeps_local_preview_until_result_and_never_steals_focus() {
    let mut app = app();
    let path = PathBuf::from("project/compare.txt");
    let _ = app.begin_remote_comparison(
        "server".into(),
        "Test server".into(),
        path.clone(),
        "/srv/compare.txt".into(),
    );
    let initial = app.preview().id;
    assert_eq!(app.active_local_file(), Some(path.clone()));
    assert!(app.preview().pending_comparison.is_some());
    let _ = app.finish_preview(initial, Ok(Document::new("local copy\n".into(), "txt")));
    assert!(app.preview().pending_comparison.is_some());
    let selected = open(&mut app, "other.txt");
    let _ = app.open_remote_preview(
        path,
        "/srv/compare.txt".into(),
        ("server".into(), "Test server".into()),
        Arc::new("local copy\n".into()),
        Some(Arc::new("server copy\n".into())),
    );
    assert_eq!(app.preview().id, selected);
    let comparison = app
        .tabs
        .files
        .iter()
        .find(|p| p.pending_comparison.is_some())
        .unwrap();
    assert!(comparison.comparison_received());
    assert_eq!(comparison.document.as_ref().unwrap().text, "local copy\n");
    let id = comparison.id;
    // A delayed local preparation response must not replace the server result.
    let _ = app.finish_preview(initial, Ok(Document::new("obsolete\n".into(), "txt")));
    let _ = app.finish_preview(
        id,
        Ok(Document::from_source(
            crate::domain::changes::Source {
                text: "local copy\n".into(),
                previous: Some("server copy\n".into()),
                ..Default::default()
            },
            "txt",
        )),
    );
    let completed = app.tabs.files.iter().find(|p| p.id == id).unwrap();
    assert!(completed.pending_comparison.is_none());
    assert!(completed.document.as_ref().unwrap().comparison.is_some());
    assert_eq!(app.preview().id, selected);
}

#[test]
fn closed_comparison_does_not_reopen_when_server_finishes() {
    let mut app = app();
    let path = PathBuf::from("project/compare.txt");
    let _ = app.begin_remote_comparison(
        "server".into(),
        "Test server".into(),
        path.clone(),
        "/srv/compare.txt".into(),
    );
    let id = app.preview().id;
    let _ = app.update(Message::CloseTab(id));
    let count = app.tabs.files.len();
    let _ = app.open_remote_preview(
        path,
        "/srv/compare.txt".into(),
        ("server".into(), "Test server".into()),
        Arc::new("local\n".into()),
        Some(Arc::new("remote\n".into())),
    );
    assert_eq!(app.tabs.files.len(), count);
    assert!(
        app.tabs
            .files
            .iter()
            .all(|p| p.pending_comparison.is_none())
    );
}

#[test]
fn pending_comparison_renders_two_labeled_panes_in_every_language() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let _ = app.begin_remote_comparison(
            "server".into(),
            "Test server".into(),
            "project/compare.txt".into(),
            "/srv/compare.txt".into(),
        );
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new("local copy\n".into(), "txt")));
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        let remote = ui
            .find(app.i18n.text(crate::i18n::Key::DeploymentRemote))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let local = ui
            .find(app.i18n.text(crate::i18n::Key::DeploymentLocal))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(remote.x < local.x);
        let content = ui
            .find(iced::widget::Id::new("source-code"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(content.x >= local.x - 12.);
    }
}

#[tokio::test]
async fn pending_remote_comparison_reads_local_text_without_waiting_for_network() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("compare.txt");
    std::fs::write(&path, "local copy\n").unwrap();
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Test".into(), vec![directory.path().to_owned()]);
    let mut next = app.begin_remote_comparison(
        "server".into(),
        "Test server".into(),
        path.clone(),
        "/srv/compare.txt".into(),
    );
    for _ in 0..3 {
        let mut stream = task::into_stream(next).unwrap();
        let message = loop {
            if let Action::Output(message) = stream.next().await.unwrap() {
                break message;
            }
        };
        next = app.update(message);
        assert_eq!(
            app.preview().document.as_ref().unwrap().text,
            "local copy\n"
        );
        assert!(app.preview().pending_comparison.is_some());
    }
    assert!(!app.preview().loading);
    assert!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .is_none()
    );
    assert_eq!(std::fs::read_to_string(path).unwrap(), "local copy\n");
}

#[tokio::test]
async fn remote_comparison_prepares_full_result_in_background() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let mut app = app();
    let path = PathBuf::from("project/compare.txt");
    let _ = app.begin_remote_comparison(
        "server".into(),
        "Test server".into(),
        path.clone(),
        "/srv/compare.txt".into(),
    );
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::new("local\n".into(), "txt")));
    let selected = open(&mut app, "other.txt");
    let next = app.open_remote_preview(
        path,
        "/srv/compare.txt".into(),
        ("server".into(), "Test server".into()),
        Arc::new("local\n".into()),
        Some(Arc::new("server\n".into())),
    );
    let mut stream = task::into_stream(next).unwrap();
    let message = loop {
        if let Action::Output(message) = stream.next().await.unwrap() {
            break message;
        }
    };
    assert!(matches!(message, Message::FileLoaded(_, _, Ok(_))));
    let _ = app.update(message);
    assert_eq!(app.preview().id, selected);
    let comparison = app.tabs.files.iter().find(|p| p.remote).unwrap();
    assert!(comparison.pending_comparison.is_none());
    assert_eq!(comparison.document.as_ref().unwrap().text, "local\n");
    assert!(comparison.document.as_ref().unwrap().comparison.is_some());
    let id = comparison.id;
    let _ = app.select_tab(id);
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    assert!(
        ui.find(app.i18n.text(crate::i18n::Key::DeploymentRemote))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
    assert!(
        ui.find(app.i18n.text(crate::i18n::Key::DeploymentLocal))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
}

#[tokio::test]
async fn explicit_remote_comparison_keeps_identical_and_empty_files_side_by_side() {
    for text in ["same content\n", ""] {
        let source = Source::Remote {
            path: "same.txt".into(),
            remote: "/srv/same.txt".into(),
            label: "Test server".into(),
            identity: "server".into(),
            local_root: None,
            text: Arc::new(text.into()),
            previous: Some(Arc::new(text.into())),
        };
        let document = source
            .clone()
            .compare(Arc::new(Document::new(text.into(), "txt")))
            .await
            .unwrap();
        let comparison = document
            .comparison
            .as_ref()
            .expect("Explicit comparisons retain both sides");
        assert!(comparison.hunks.is_empty());
        assert_eq!(document.text, text);
        let mut app = app();
        let _ = app.open_source(source);
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(document));
        assert!(app.preview().editor.is_none());
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        for key in [
            crate::i18n::Key::DeploymentRemote,
            crate::i18n::Key::DeploymentLocal,
        ] {
            assert!(
                ui.find(app.i18n.text(key))
                    .unwrap()
                    .visible_bounds()
                    .is_some()
            );
        }
    }
}

#[tokio::test]
async fn project_files_skip_git_comparison_and_have_separate_change_tabs() {
    use iced::futures::StreamExt;
    use iced_test::runtime::Action;
    let mut app = app();
    let path = PathBuf::from("project/file.txt");
    let _ = app.open_file(path.clone());
    let local = app.preview().id;
    app.preview_mut().preparation = Preparation::Syntax;
    let task = app.continue_preview(
        local,
        Preparation::Syntax,
        Ok(Document::plain("local".into())),
    );
    if let Some(mut stream) = iced_test::runtime::task::into_stream(task) {
        while let Some(action) = stream.next().await {
            assert!(!matches!(action, Action::Output(_)));
        }
    }
    assert!(!app.preview().loading);
    assert!(app.preview().editor.is_some());
    assert!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .is_none()
    );
    let _ = app.open_working_change(path.clone());
    let change = app.preview().id;
    assert_ne!(local, change);
    app.preview_mut().preparation = Preparation::Syntax;
    let task = app.continue_preview(
        change,
        Preparation::Syntax,
        Ok(Document::plain("local".into())),
    );
    assert!(iced_test::runtime::task::into_stream(task).is_some());
    assert_eq!(app.preview().preparation, Preparation::Changes);
    assert!(app.preview().editor.is_none());
    let _ = app.open_file(path);
    assert_eq!(app.preview().id, local);
    let _ = app.refresh_saved_editor(local);
    app.preview_mut().preparation = Preparation::Syntax;
    let _ = app.continue_preview(
        local,
        Preparation::Syntax,
        Ok(Document::plain("saved".into())),
    );
    assert!(!app.preview().loading);
    assert!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .is_none()
    );
}

#[test]
fn comparison_controls_follow_the_document_in_every_file_section() {
    use crate::domain::workspace::FilePanel;
    use iced::widget::Id;
    let mut app = comparison_app();
    for panel in [FilePanel::Project, FilePanel::Changes] {
        app.file_panel = panel;
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        for control in ["toggle-diff-view", "fold-unchanged"] {
            assert!(ui.find(Id::from(control)).is_ok());
        }
    }
    app.preview_mut().document = Some(Arc::new(Document::plain("local file\n".into())));
    for panel in [FilePanel::Project, FilePanel::Changes] {
        app.file_panel = panel;
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        for control in ["toggle-diff-view", "fold-unchanged"] {
            assert!(ui.find(Id::from(control)).is_err());
        }
    }
}

#[test]
fn server_comparisons_keep_the_saved_layout_and_controls_in_project_files() {
    use iced::widget::Id;
    for mode in [DiffView::Unified, DiffView::SideBySide] {
        let mut app = app();
        app.file_panel = crate::domain::workspace::FilePanel::Project;
        app.workspace.preferences.diff_view = mode;
        let path = PathBuf::from("project/compare.txt");
        let local = "unchanged\n".repeat(30) + "local\n";
        let remote = "unchanged\n".repeat(30) + "server\n";
        let _ = app.begin_remote_comparison(
            "server".into(),
            "Test server".into(),
            path.clone(),
            "/srv/compare.txt".into(),
        );
        let id = app.preview().id;
        let _ = app.finish_preview(id, Ok(Document::new(local.clone(), "txt")));
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        let source = ui
            .find(Id::new("source-code"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert_eq!(
            ui.find(app.i18n.text(crate::i18n::Key::DeploymentLocal))
                .is_ok(),
            mode == DiffView::SideBySide
        );
        if mode == DiffView::Unified {
            assert!(source.width > 600.);
        }
        drop(ui);
        let _ = app.open_remote_preview(
            path,
            "/srv/compare.txt".into(),
            ("server".into(), "Test server".into()),
            Arc::new(local.clone()),
            Some(Arc::new(remote.clone())),
        );
        let document = Document::from_source(
            crate::domain::changes::Source {
                text: local,
                previous: Some(remote),
                ..Default::default()
            },
            "txt",
        );
        let _ = app.finish_preview(app.preview().id, Ok(document));
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        assert!(ui.find(Id::new("fold-unchanged")).is_ok());
        assert_eq!(
            ui.find(Id::new("source-before")).is_ok(),
            mode == DiffView::SideBySide
        );
        ui.click(Id::new("toggle-diff-view")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert_ne!(app.workspace.preferences.diff_view, mode);
    }
}

#[test]
fn server_target_popup_stays_inside_the_active_file() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.preferences.show_git = false;
        let id = open(&mut app, "example.rs");
        loaded(&mut app, id, "fn main() {\n    println!(\"Hello\");\n}\n");
        app.modules.deployment.target = Some((
            crate::modules::deployment::Operation::Compare(PathBuf::from("project/example.rs")),
            vec![
                ("dev".into(), "Development".into()),
                ("prod".into(), "Production".into()),
            ],
        ));
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
        let tabs = ui
            .find(iced::widget::Id::new("file-tabs-header"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let target = ui
            .find(iced::widget::Id::new("deployment-target-0"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        assert!(target.x >= tabs.x && target.y >= tabs.y + tabs.height);
        assert!(target.width < 400.);
        assert!(
            ui.find(app.i18n.text(crate::i18n::Key::DeploymentCancel))
                .is_err()
        );
        if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
            std::fs::create_dir_all(&output).unwrap();
            ui.snapshot(&app.theme())
                .unwrap()
                .matches_image(output.join(format!("server-popup-{language:?}")))
                .unwrap();
        }
        drop(ui);
        let _ = open(&mut app, "other.rs");
        assert!(app.modules.deployment.target.is_none());
        app.modules.deployment.target = Some((
            crate::modules::deployment::Operation::Compare(PathBuf::from("project/other.rs")),
            vec![("dev".into(), "Development".into())],
        ));
        let _ = app.select_tab(id);
        assert!(app.modules.deployment.target.is_none());
    }
}

#[tokio::test]
async fn server_comparison_reuses_only_the_matching_highlighted_local_snapshot() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    for unchanged in [true, false] {
        let mut app = app();
        let path = PathBuf::from("project/compare.rs");
        let _ = app.begin_remote_comparison(
            "server".into(),
            "Server".into(),
            path.clone(),
            "/compare.rs".into(),
        );
        let id = app.preview().id;
        let original = "let value = 1;\n";
        let _ = app.finish_preview(id, Ok(Document::new(original.into(), "rs")));
        let prepared = app.preview().document.clone().unwrap();
        let text = if unchanged {
            original
        } else {
            "let value = 2;\n"
        };
        let task = app.open_remote_preview(
            path,
            "/compare.rs".into(),
            ("server".into(), "Server".into()),
            Arc::new(text.into()),
            Some(Arc::new("let value = 0;\n".into())),
        );
        assert_eq!(
            app.preview().preparation,
            if unchanged {
                Preparation::Changes
            } else {
                Preparation::Text
            }
        );
        let mut stream = task::into_stream(task).unwrap();
        while let Some(action) = stream.next().await {
            if let Action::Output(message) = action {
                if unchanged {
                    let Message::FileLoaded(_, _, Ok(document)) = &message else {
                        panic!("Matching syntax must skip text and syntax stages");
                    };
                    let after = document.comparison.as_ref().unwrap().rows[0].cells[1]
                        .as_ref()
                        .unwrap();
                    assert!(Arc::ptr_eq(
                        &document.lines[after.index],
                        &prepared.lines[0]
                    ));
                } else {
                    assert!(matches!(
                        message,
                        Message::FilePrepared(_, _, Preparation::Text, Ok(_))
                    ));
                }
                let _ = app.update(message);
            }
        }
    }
}

#[test]
fn moving_a_folder_retargets_editor_and_preserves_its_buffer() {
    use super::super::editor::{Buffer, Target};
    let mut app = app();
    let previous = open(&mut app, "src/nested/main.rs");
    loaded(&mut app, previous, "before");
    let mut buffer = Buffer::new(
        "before".into(),
        Target::Local("project/src/nested/main.rs".into()),
    );
    buffer.document.edit("after".into());
    buffer.document.saved = Arc::new("after".into());
    app.preview_mut().editor = Some(buffer);

    let _ = app.reconcile_file_tabs(Path::new("project/src"), Some(Path::new("project/lib")));
    let preview = app.preview();
    let buffer = preview.editor.as_ref().unwrap();
    assert_eq!(
        Path::new(&preview.title),
        Path::new("lib").join("nested").join("main.rs")
    );
    assert_ne!(preview.id, previous);
    assert!(
        matches!(&buffer.target, Target::Local(path) if path == Path::new("project/lib/nested/main.rs"))
    );
    let mut document = buffer.document.clone();
    document.undo(false);
    assert_eq!(document.text.as_str(), "before");

    let _ = app.reconcile_file_tabs(Path::new("project/lib"), None);
    assert!(app.preview().path.is_none());
    let _ = app.reopen_closed_tab();
    assert!(app.preview().path.is_none());
}

#[test]
fn tree_previews_reuse_one_slot_and_become_permanent_on_open_or_edit() {
    let mut app = app();
    app.workspace.preferences.preview_tab = true;
    let first = PathBuf::from("project/first.rs");
    let second = PathBuf::from("project/second.rs");
    let _ = app.preview_tree_file(first.clone());
    let stale = app.preview().id;
    let _ = app.preview_tree_file(second.clone());
    assert_eq!(app.tabs.files.len(), 1);
    assert!(app.preview_for_request(stale).is_none());
    assert!(app.preview().temporary);
    let _ = app.open_file(second.clone());
    assert!(!app.preview().temporary);
    let _ = app.preview_tree_file(first);
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("draft".into())));
    let _ = app.update(Message::Editor(crate::app::editor::Event::Replace(
        id,
        "edited".into(),
    )));
    assert!(!app.preview().temporary);
    let _ = app.preview_tree_file(second);
    assert!(!app.preview().temporary);
    assert_eq!(app.tabs.files.len(), 2);
}

#[test]
fn double_clicking_a_preview_tab_keeps_the_open_document() {
    use iced::widget::Id;

    let mut app = app();
    app.workspace.preferences.preview_tab = true;
    let other = open(&mut app, "other.rs");
    let _ = app.preview_tree_file(PathBuf::from("project/first.rs"));
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::plain("draft".into())));
    let _ = app.select_tab(other);
    let tab_id = Id::from(format!("file-tab-{id}"));

    for clicks in [1, 2] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        for _ in 0..clicks {
            ui.click(tab_id.clone()).unwrap();
        }
        let mut promotions = 0;
        for message in ui.into_messages() {
            if matches!(message, Message::KeepPreviewTab(target) if target == id) {
                promotions += 1;
            }
            let _ = app.update(message);
        }
        assert_eq!(promotions, clicks - 1);
        assert_eq!(app.preview().id, id);
        assert_eq!(app.preview().temporary, clicks == 1);
        assert_eq!(app.editor_buffer().unwrap().content.text(), "draft");
    }

    let session = &app.workspace.project_tabs[Path::new("project")];
    assert!(
        session
            .files
            .iter()
            .any(|tab| tab.path == Path::new("first.rs"))
    );
    let _ = app.preview_tree_file(PathBuf::from("project/second.rs"));
    assert!(app.preview().temporary);
    assert_eq!(app.tabs.files.len(), 3);
    assert!(!app.preview_for_request(id).unwrap().temporary);
}

#[test]
fn clicking_a_preview_tabs_close_button_closes_it() {
    use iced::widget::Id;

    let mut app = app();
    app.workspace.preferences.preview_tab = true;
    let _ = app.preview_tree_file(PathBuf::from("project/first.rs"));
    let id = app.preview().id;
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.click(Id::from(format!("close-file-tab-{id}"))).unwrap();
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(matches!(messages.as_slice(), [Message::CloseTab(target)] if *target == id));
    let _ = app.update(messages.into_iter().next().unwrap());
    assert!(app.preview_for_request(id).is_none());
}

#[test]
fn local_markdown_links_resolve_relative_to_the_open_file() {
    let mut app = app();
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("docs").join("index.md");
    let _ = app.open_standalone_file(path);
    let tab = app.preview();
    assert!(matches!(
        tab.markdown_link("../User%20Guide.md".into()),
        Message::External(crate::domain::external::Request::File { path })
            if path == root.path().join("User Guide.md")
    ));
    let url = "https://example.org/guide";
    assert!(matches!(tab.markdown_link(url.into()), Message::OpenUrl(link) if link == url));
}

#[test]
fn shared_markdown_mode_preserves_each_tabs_draft_cursor_selection_and_undo() {
    use crate::app::editor::Event;
    use MarkdownViewMode::{Preview, Source, Split};
    use iced::widget::text_editor::{Action, Cursor, Edit, Position};

    let mut app = app();
    let first = open(&mut app, "one.MD");
    let _ = app.finish_preview(first, Ok(Document::plain("alpha".into())));
    assert_eq!(app.markdown_view_mode(), Some(Source));
    let _ = app.update(Message::SetMarkdownViewMode(first, Split));
    assert!(app.saving);
    let _ = app.update(Message::Editor(Event::Action(
        first,
        Action::Edit(Edit::Insert('#')),
    )));
    let cursor = Cursor {
        position: Position { line: 0, column: 6 },
        selection: Some(Position { line: 0, column: 1 }),
    };
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .content
        .move_to(cursor);
    let _ = app.update(Message::SetMarkdownViewMode(first, Preview));
    assert!(app.editor_buffer().is_none());
    let _ = app.update(Message::Editor(Event::DuplicateLine));
    let _ = app.update(Message::Editor(Event::Undo(first, false)));
    let snapshot = crate::app::external::window_snapshot(&app, true);
    assert_eq!(snapshot["draft"]["text"], "#alpha");
    assert_eq!(snapshot["selection"]["text"], "alpha");

    let second = open(&mut app, "two.markdown");
    let _ = app.update(Message::FileLoaded(
        app.generation,
        second,
        Ok(Document::plain("second".into())),
    ));
    assert_eq!(app.markdown_view_mode(), Some(Preview));
    assert!(!app.markdown.items.is_empty());
    let _ = app.update(Message::SetMarkdownViewMode(first, Source));
    assert_eq!(app.markdown_view_mode(), Some(Preview));
    let _ = app.update(Message::SetMarkdownViewMode(second, Split));
    let _ = app.select_tab(first);
    assert_eq!(app.markdown_view_mode(), Some(Split));
    let _ = app.update(Message::SetMarkdownViewMode(first, Source));
    let buffer = app.editor_buffer().unwrap();
    assert_eq!(buffer.content.cursor(), cursor);
    assert_eq!(buffer.content.selection().as_deref(), Some("alpha"));
    assert_eq!(buffer.document.saved.as_str(), "alpha");
    assert!(buffer.document.dirty());
    let _ = app.update(Message::Editor(Event::Undo(first, false)));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "alpha");
    let _ = app.update(Message::Editor(Event::Undo(first, true)));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "#alpha");
    let _ = app.select_tab(second);
    assert_eq!(app.markdown_view_mode(), Some(Source));
    assert!(app.markdown.items.is_empty());
}

#[test]
fn stored_markdown_mode_applies_after_restart_and_project_switch() {
    let mut app = app();
    let first = open(&mut app, "one.md");
    let _ = app.finish_preview(first, Ok(Document::plain("# One".into())));
    let _ = app.update(Message::SetMarkdownViewMode(
        first,
        MarkdownViewMode::Preview,
    ));
    app.workspace.add_project(0, PathBuf::from("other-project"));
    app.workspace.select_project(0, 0);

    let json = serde_json::to_string(&app.workspace).unwrap();
    let mut restored = App::new(Rc::new(I18n::new(Language::English)));
    restored.workspace = serde_json::from_str(&json).unwrap();
    let _ = restored.load_directory();
    let first = restored.preview().id;
    assert_eq!(restored.preview().title, "one.md");
    let _ = restored.finish_preview(first, Ok(Document::plain("# One".into())));
    assert_eq!(
        restored.markdown_view_mode(),
        Some(MarkdownViewMode::Preview)
    );

    restored.workspace.select_project(0, 1);
    let _ = restored.load_directory();
    let _ = restored.open_file(PathBuf::from("other-project/two.md"));
    let second = restored.preview().id;
    let _ = restored.finish_preview(second, Ok(Document::plain("# Two".into())));
    assert_eq!(
        restored.markdown_view_mode(),
        Some(MarkdownViewMode::Preview)
    );
    assert!(restored.editor_buffer().is_none());
}

#[test]
fn markdown_modes_support_plain_revisions_and_pages_and_exclude_comparisons() {
    let mut app = app();
    let _ = app.open_git_revision("project".into(), "guide.md".into(), "abc".into());
    let revision = app.preview().id;
    let _ = app.finish_preview(revision, Ok(Document::plain("# Guide".into())));
    let _ = app.update(Message::SetMarkdownViewMode(
        revision,
        MarkdownViewMode::Preview,
    ));
    assert_eq!(app.markdown_view_mode(), Some(MarkdownViewMode::Preview));
    assert!(app.preview().editor.is_none());

    let page = open(&mut app, "large.md");
    let document = Document::plain("## A page".into()).with_page(Some(TextPage {
        cursor: TextCursor::default(),
        next: Some(TextCursor { offset: 9, line: 2 }),
        version: None,
    }));
    let _ = app.finish_preview(page, Ok(document));
    assert_eq!(app.markdown_view_mode(), Some(MarkdownViewMode::Preview));
    assert!(app.preview().editor.is_none());

    for name in ["plain.txt", "jsx.mdx"] {
        let id = open(&mut app, name);
        let _ = app.finish_preview(id, Ok(Document::plain("text".into())));
        let _ = app.update(Message::SetMarkdownViewMode(id, MarkdownViewMode::Source));
        assert!(app.markdown_view_mode().is_none());
        assert!(app.editor_buffer().is_some());
    }
    let diff = open_change(&mut app, "guide.md");
    let _ = app.finish_preview(diff, Ok(Document::plain("# Unchanged".into())));
    let _ = app.update(Message::SetMarkdownViewMode(diff, MarkdownViewMode::Split));
    assert!(app.markdown_view_mode().is_none());
    assert_eq!(
        app.workspace.preferences.markdown_view_mode,
        MarkdownViewMode::Preview
    );
}

#[test]
fn image_zoom_is_bounded_and_applies_only_to_the_active_loaded_tab() {
    let mut app = app();
    let window_zoom = app.workspace.preferences.window_zoom;
    let handle = || iced::widget::image::Handle::from_rgba(1, 1, vec![255; 4]);
    let first = open(&mut app, "first.png");
    let _ = app.update(Message::ZoomImage(first, ImageZoom::In));
    assert_eq!(app.preview().image_zoom, 0);
    let _ = app.update(Message::ImageLoaded(app.generation, first, Ok(handle())));
    for _ in 0..50 {
        let _ = app.update(Message::ZoomImage(first, ImageZoom::In));
    }
    assert_eq!(app.preview().image_zoom, 12);
    let second = open(&mut app, "second.jpg");
    let _ = app.update(Message::ImageLoaded(app.generation, second, Ok(handle())));
    let _ = app.update(Message::ZoomImage(first, ImageZoom::Reset));
    let _ = app.update(Message::ZoomImage(first, ImageZoom::In));
    assert_eq!(app.preview().image_zoom, 0);
    for _ in 0..50 {
        let _ = app.update(Message::ZoomImage(second, ImageZoom::Out));
    }
    assert_eq!(app.preview().image_zoom, -6);
    let _ = app.select_tab(first);
    assert_eq!(app.preview().image_zoom, 12);
    let _ = app.update(Message::ZoomImage(first, ImageZoom::Reset));
    assert_eq!(app.preview().image_zoom, 0);
    assert_eq!(app.workspace.preferences.window_zoom, window_zoom);
}

#[test]
fn svg_modes_preserve_edits_and_reject_old_image_results() {
    let mut app = app();
    let image_id = open(&mut app, "drawing.SVG");
    let handle = || iced::widget::image::Handle::from_rgba(1, 1, vec![0u8; 4]);
    let _ = app.update(Message::ImageLoaded(app.generation, image_id, Ok(handle())));
    let _ = app.update(Message::ZoomImage(image_id, ImageZoom::In));
    assert_eq!(app.preview().image_zoom, 1);
    let _ = app.update(Message::ToggleSvgSource(image_id));
    let source_id = app.preview().id;
    assert_ne!(image_id, source_id);
    let _ = app.finish_preview(source_id, Ok(Document::plain("<svg/>".into())));
    let _ = app.update(Message::ImageLoaded(app.generation, image_id, Ok(handle())));
    assert!(app.preview().image.is_none());
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "<svg/>"
    );
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .document
        .edit("<svg />".into());
    let _ = app.update(Message::ToggleSvgSource(source_id));
    assert_eq!(app.preview().id, source_id);
    assert!(app.preview().svg_source);
    app.preview_mut()
        .editor
        .as_mut()
        .unwrap()
        .document
        .undo(false);
    let _ = app.update(Message::ToggleSvgSource(source_id));
    let new_id = app.preview().id;
    let _ = app.update(Message::ImageLoaded(app.generation, new_id, Ok(handle())));
    assert_eq!(app.preview().image_zoom, 0);
    assert!(app.editor_buffer().is_none());
    assert!(app.preview().image.is_some());
    let _ = app.update(Message::ToggleSvgSource(new_id));
    assert!(app.editor_buffer().unwrap().document.can_undo(true));
}

#[test]
fn closing_a_refreshing_comparison_never_shows_the_plain_editor() {
    use super::super::changes::Event::PreviewLoaded;
    use iced::widget::Id;

    let mut app = comparison_fixture(true);
    app.workspace.preferences.diff_view = DiffView::SideBySide;
    let id = app.preview().id;
    let neighbor = open(&mut app, "neighbor.rs");
    let _ = app.finish_preview(neighbor, Ok(Document::plain("neighbor".into())));
    let _ = app.select_tab(id);
    let _ = app.update(Message::Worktree(PreviewLoaded(
        app.generation,
        id,
        Err(Failure::Read),
    )));
    assert!(app.preview().error.is_some());
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(ui.find(Id::new("source-before")).is_ok());
    ui.click(Id::from(format!("close-file-tab-{id}"))).unwrap();
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(matches!(messages.as_slice(), [Message::CloseTab(target)] if *target == id));
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.preview().id, neighbor);
    let _ = app.update(Message::ReopenClosedTab);
    assert!(app.preview().loading);
    let reopened = app.preview().id;
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(ui.find(Id::new("source-before")).is_ok());
    drop(ui);
    let _ = app.update(Message::CloseActiveTab);
    assert_eq!(app.preview().id, neighbor);
    let _ = app.update(Message::FileLoaded(
        app.generation,
        reopened,
        Ok(Document::plain("late".into())),
    ));
    assert_eq!(app.preview().document.as_ref().unwrap().text, "neighbor");
}

#[test]
fn closing_a_background_tab_does_not_reload_the_visible_comparison() {
    let mut app = comparison_fixture(true);
    let id = app.preview().id;
    let background = open(&mut app, "background.rs");
    let _ = app.select_tab(id);
    let _ = app.update(Message::Worktree(
        super::super::changes::Event::PreviewLoaded(app.generation, id, Ok(None)),
    ));
    assert_eq!(app.changes.preview_pending, None);
    let _ = app.update(Message::CloseTab(background));
    assert_eq!(app.preview().id, id);
    assert_eq!(app.changes.preview_pending, None);
    assert!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .is_some()
    );
}

#[test]
fn diff_toolbar_separates_scroll_offsets_and_resynchronizes() {
    use comparison::Event;
    let mut app = comparison_app();
    let id = app.preview().id;
    let _ = app.scroll_diff(id, Side::Before, 10., 20.);
    let _ = app.update(Message::Comparison(Event::Sync));
    let _ = app.scroll_diff(id, Side::After, 40., 60.);
    assert_eq!(app.preview().side_offset(Side::Before), (10., 20.));
    let _ = app.scroll_diff(id, Side::Before, 3., 5.);
    assert_eq!(app.preview().side_offset(Side::After), (40., 60.));
    let _ = app.update(Message::Comparison(Event::Sync));
    assert_eq!(app.preview().side_offset(Side::After), (3., 5.));
}

#[tokio::test]
async fn diff_toolbar_keeps_focus_during_stage_and_restore_without_submitting_twice() {
    use crate::app::tabs::comparison::Event;
    use iced::keyboard::{Modifiers, key::Named};
    let mut keyboard = WorkspaceKeyboard::new().await;
    for (target, stage) in [("diff-stage-action", true), ("diff-restore-action", false)] {
        let mut app = comparison_fixture(true);
        app.save_blocked = true;
        let id = app.preview().id;
        let _ = app.update(Message::Comparison(Event::Step(true)));
        keyboard
            .expect_focus(&app, iced::widget::operation::focus(target), target)
            .await;
        let enter = WorkspaceKeyboard::key(Named::Enter, Modifiers::NONE);
        let actions = keyboard.keys(&app, std::slice::from_ref(&enter));
        let [Message::Comparison(operation)] = actions.as_slice() else {
            panic!("{actions:?}")
        };
        assert_eq!(matches!(operation, Event::Stage(..)), stage);
        let _ = app.update(Message::Comparison(operation.clone()));
        assert_eq!(app.preview().stage_pending, stage);
        keyboard.expect_focus(&app, Task::none(), target).await;
        assert!(keyboard.keys(&app, &[enter]).is_empty());
        if stage {
            let _ = app.update(Message::Comparison(Event::Staged(
                app.generation,
                id,
                false,
                Ok(()),
            )));
            keyboard.expect_focus(&app, Task::none(), target).await;
        }
    }
}

#[tokio::test]
async fn diff_toolbar_file_menu_keeps_focus_while_switching_commit_files() {
    check_commit_file_navigation(false).await;
    check_commit_file_navigation(true).await;
}

async fn check_commit_file_navigation(read_error: bool) {
    use crate::app::tabs::comparison::Event;
    use iced::keyboard::{Modifiers, key::Named};
    let mut app = comparison_app();
    app.save_blocked = true;
    app.preview_mut().commit_files = ["balance.py", "next.py"]
        .map(|path| ChangedFile {
            original: None,
            path: path.into(),
            status: 'M',
        })
        .into();
    let mut keyboard = WorkspaceKeyboard::new().await;
    let trigger = "diff-files-trigger";
    keyboard
        .expect_focus(&app, iced::widget::operation::focus(trigger), trigger)
        .await;
    let press = |key| WorkspaceKeyboard::key(key, Modifiers::NONE);
    for message in keyboard.keys(&app, &[press(Named::Enter)]) {
        let _ = app.update(message);
    }
    assert!(app.preview().commit_menu.is_some());
    let document = app.preview().document.clone().unwrap();
    let selected = keyboard.keys(&app, &[press(Named::End), press(Named::Enter)]);
    assert!(
        matches!(selected.as_slice(), [Message::Comparison(Event::File(1))]),
        "{selected:?}"
    );
    let _ = app.update(selected.into_iter().next().unwrap());
    assert!(app.preview().loading);
    keyboard.expect_focus(&app, Task::none(), trigger).await;
    let result = if read_error {
        Err(crate::domain::Failure::Read)
    } else {
        Ok((*document).clone())
    };
    let loaded = app.finish_preview(app.preview().id, result);
    keyboard.expect_focus(&app, loaded, trigger).await;
    assert_eq!(app.preview().error.is_some(), read_error);
    assert_eq!(app.preview().commit_index(), Some(1));
    let events = keyboard.keys(&app, &[press(Named::Space)]);
    assert!(
        matches!(
            events.as_slice(),
            [Message::Comparison(Event::Files(Some(_)))]
        ),
        "{events:?}"
    );
}

#[test]
fn diff_toolbar_commit_files_stay_bound_to_the_original_commit() {
    use iced::{
        keyboard::{Key, Modifiers, key::Named},
        widget::Id,
    };
    let mut app = comparison_app();
    app.preview_mut().commit_files = vec![
        ChangedFile {
            original: None,
            path: "balance.py".into(),
            status: 'M',
        },
        ChangedFile {
            original: None,
            path: "src/next.py".into(),
            status: 'A',
        },
    ]
    .into();
    let revision = app.preview().revision.clone();
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    ui.click(Id::new("diff-files")).unwrap();
    for m in ui.into_messages() {
        let _ = app.update(m);
    }
    assert!(app.preview().commit_menu.is_some());
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    assert!(ui.find(app.i18n.text(crate::i18n::Key::DiffFiles)).is_ok());
    ui.tap_key(Named::ArrowDown);
    ui.tap_key(Named::ArrowRight);
    ui.tap_key(Named::Enter);
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [Message::Comparison(comparison::Event::File(1))]
        ),
        "{messages:?}"
    );
    assert!(
        app.comparison_shortcut(&Key::Named(Named::ArrowLeft), Modifiers::ALT)
            .is_none()
    );
    let next = app
        .comparison_shortcut(&Key::Named(Named::ArrowRight), Modifiers::ALT)
        .unwrap();
    let _ = app.update(next);
    assert_eq!(app.preview().commit_index(), Some(1));
    assert_eq!(app.preview().revision, revision);
    assert!(
        app.preview()
            .path
            .as_ref()
            .unwrap()
            .ends_with("src/next.py")
    );
}

#[tokio::test]
async fn diff_toolbar_filters_run_without_changing_the_working_buffer() {
    use crate::ui::code::comparison::{Highlight, Options, SpacePolicy};
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let mut app = comparison_fixture(true);
    let original = app.editor_buffer().unwrap().document.text.clone();
    let options = Options {
        spaces: SpacePolicy::Trim,
        highlight: Highlight::Characters,
    };
    let job = app.update(Message::Comparison(comparison::Event::Configure(options)));
    let mut stream = task::into_stream(job).unwrap();
    while let Some(action) = stream.next().await {
        if let Action::Output(message) = action {
            let _ = app.update(message);
        }
    }
    assert_eq!(
        app.preview()
            .document
            .as_ref()
            .unwrap()
            .comparison
            .as_ref()
            .unwrap()
            .options,
        options
    );
    assert!(!app.preview().can_restore_hunk());
    assert!(!app.preview().can_stage_hunk());
    assert!(Arc::ptr_eq(
        &original,
        &app.editor_buffer().unwrap().document.text
    ));
}

#[test]
fn diff_toolbar_switches_layout_and_limits_the_source_alias_to_comparisons() {
    use iced::keyboard::{Key, Modifiers, key::Named};
    let mut app = comparison_fixture(true);
    let key = Key::Named(Named::ArrowDown);
    assert_eq!(
        matches!(
            app.comparison_shortcut(&key, Modifiers::COMMAND),
            Some(Message::OpenWorkingSource)
        ),
        cfg!(target_os = "macos")
    );
    assert!(app.comparison_shortcut(&key, Modifiers::empty()).is_none());
    for mode in [DiffView::Unified, DiffView::Unified, DiffView::SideBySide] {
        let _ = app.update(Message::Comparison(comparison::Event::View(mode)));
        assert_eq!(app.workspace.preferences.diff_view, mode);
    }
    let _ = app.update(Message::OpenWorkingSource);
    assert!(!app.preview().working_comparison());
    assert!(app.comparison_shortcut(&key, Modifiers::COMMAND).is_none());
}

#[test]
fn tab_actions_open_settings_and_preserve_layout_preferences() {
    use crate::i18n::Key;
    use iced::widget::Id;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        open(&mut app, "one/index.rs");
        let second = open(&mut app, "two/index.ts");
        let last = open(&mut app, "third.rs");
        let mut options = app.workspace.preferences.editor_tabs;
        assert!(!options.bottom);
        options.bottom = true;
        options.hide_icons = true;
        options.hide_extensions = true;
        options.close_left = true;
        options.show_directory = true;
        options.activate_left = true;
        let _ = app.update(Message::SetEditorTabs(options));
        let json = serde_json::to_string(&app.workspace).unwrap();
        app.workspace = serde_json::from_str(&json).unwrap();
        assert_eq!(
            crate::ui::tab_label::for_tab(&app, &app.tabs.files[1]),
            "index · two"
        );
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 800.), app.view());
        assert!(ui.find(Id::new("file-tabs-header")).unwrap().bounds().y > 400.);
        let close = ui
            .find(Id::from(format!("close-file-tab-{last}")))
            .unwrap()
            .bounds();
        assert!(
            close.x
                < ui.find(Id::from(format!("file-tab-{last}")))
                    .unwrap()
                    .bounds()
                    .x
        );
        ui.click(Id::new("tab-actions")).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 800.), app.view());
        ui.click(app.i18n.text(Key::ConfigureTabs)).unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
        assert!(app.tabs.menu.is_none());
        assert_eq!(app.settings_tab, crate::app::SettingsTab::EditorTabs);
        let _ = app.select_tab(second);
        let _ = app.close_tab(second);
        assert_eq!(app.preview().title, "one/index.rs");
    }
}

#[test]
fn bulk_close_preserves_drafts_and_restores_active_tab_first() {
    use super::super::editor::{Buffer, Target};
    let mut app = app();
    open(&mut app, "clean.rs");
    let dirty = open(&mut app, "dirty.rs");
    let mut buffer = Buffer::new("before".into(), Target::Local("project/dirty.rs".into()));
    buffer.document.edit("after".into());
    app.preview_mut().editor = Some(buffer);
    open(&mut app, "other.rs");
    let _ = app.update(Message::CloseTabs(true));
    assert_eq!(app.tabs.files.len(), 1);
    assert_eq!(app.preview().id, dirty);
    assert!(app.protect_editor(&Message::CloseTabs(false)));
    assert!(app.preview().editor.as_ref().unwrap().protected());
    let mut app = self::app();
    let first = open(&mut app, "first.rs");
    open(&mut app, "second.rs");
    let _ = app.select_tab(first);
    let _ = app.update(Message::CloseTabs(false));
    assert!(app.preview().title.is_empty());
    assert_eq!(app.recently_closed().next().unwrap().id, first);
    let second = app.recently_closed().nth(1).unwrap().id;
    let _ = app.update(Message::ReopenSelected(second));
    assert_eq!(app.preview().title, "second.rs");
    let _ = app.update(Message::ReopenClosedTab);
    assert_eq!(app.preview().title, "first.rs");
}

#[test]
fn conflict_toolbar_keys_request_a_merge_and_stage_only_a_saved_file() {
    use crate::domain::changes::{FileChange, FileStatus};
    use comparison::Event;
    use iced::keyboard::{Key, Modifiers, key::Named::*};
    for mode in [DiffView::SideBySide, DiffView::Unified] {
        let mut app = comparison_fixture(true);
        app.file_panel_visible = false;
        app.workspace.preferences.show_spaces_sidebar = false;
        app.workspace.preferences.diff_view = mode;
        let path = app.preview().path.clone().unwrap();
        let id = app.preview().id;
        Arc::make_mut(&mut app.changes.status).files.insert(
            path,
            FileChange {
                status: FileStatus::Conflict,
                original: None,
            },
        );
        let keyboard = |app: &App| {
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
            for key in [F6, F6, Tab, Tab, Tab, Tab, Tab, Tab, Enter] {
                ui.tap_key(key);
            }
            let mut back = iced_test::simulator::press_key(Key::Named(Tab), None);
            if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. }) =
                &mut back
            {
                *modifiers = Modifiers::SHIFT;
            }
            ui.simulate(std::iter::repeat_n(back, 7));
            ui.tap_key(Space);
            ui.into_messages().collect::<Vec<_>>()
        };
        let messages = keyboard(&app);
        assert!(
            matches!(messages.as_slice(), [
            Message::Comparison(Event::Resolve(tab)),
            Message::Comparison(Event::MarkResolved(target))
        ] if *tab == id && *target == id),
            "{messages:?}"
        );
        app.preview_mut()
            .editor
            .as_mut()
            .unwrap()
            .document
            .edit("changed".into());
        let messages = keyboard(&app);
        assert!(
            messages
                .iter()
                .all(|msg| !matches!(msg, Message::Comparison(Event::MarkResolved(_)))),
            "{messages:?}"
        );
    }
}

#[tokio::test]
async fn conflict_wand_is_scoped_to_working_files_and_ignores_stale_results() {
    use crate::domain::changes::{FileChange, FileStatus};
    use comparison::Event;
    for lang in [Language::English, Language::Spanish, Language::Russian] {
        let mut app = comparison_fixture(true);
        app.i18n = Rc::new(I18n::new(lang));
        let path = app.preview().path.clone().unwrap();
        let id = app.preview().id;
        let wand = iced::widget::Id::new("diff-resolve-simple");
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        assert!(ui.find(wand.clone()).is_err());
        drop(ui);
        Arc::make_mut(&mut app.changes.status).files.insert(
            path,
            FileChange {
                status: FileStatus::Conflict,
                original: None,
            },
        );
        let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
        ui.click(wand).unwrap();
        assert!(
            ui.into_messages()
                .any(|m| matches!(m,Message::Comparison(Event::Resolve(tab)) if tab == id))
        );
        let original = app.preview().editor.as_ref().unwrap().document.text.clone();
        let _ = app.update_comparison(Event::Resolved(
            id,
            original.clone(),
            Ok(Some("merged".into())),
        ));
        let _ = app.update_comparison(Event::Resolved(
            id,
            original.clone(),
            Ok(Some("stale".into())),
        ));
        let buffer = app.preview_mut().editor.as_mut().unwrap();
        assert_eq!(*buffer.document.text, "merged");
        assert!(buffer.document.undo(false));
        assert_eq!(buffer.document.text, original);
    }
}

#[test]
fn control_tab_wraps_in_display_order_and_preserves_modal_focus() {
    use iced::keyboard::{Key, Modifiers, key};
    let mut app = app();
    let cycle = |app: &mut App, shift| {
        let modifiers = if shift {
            Modifiers::CTRL | Modifiers::SHIFT
        } else {
            Modifiers::CTRL
        };
        let msg = crate::app::shortcuts::key_message(
            &Key::Named(key::Named::Tab),
            key::Physical::Code(key::Code::Tab),
            modifiers,
            &app.workspace.preferences.shortcuts,
        )
        .unwrap();
        let _ = app.update(msg);
    };
    let first = open(&mut app, "one.rs");
    cycle(&mut app, true);
    assert_eq!(app.preview().id, first);
    let second = open(&mut app, "two.rs");
    let third = open(&mut app, "three.rs");
    cycle(&mut app, false);
    assert_eq!(app.preview().id, first);
    cycle(&mut app, true);
    assert_eq!(app.preview().id, third);
    cycle(&mut app, true);
    assert_eq!(app.preview().id, second);
    let _ = app.update(Message::SearchEverywhere(
        crate::app::search_everywhere::Event::Open(crate::app::search_everywhere::Scope::All),
    ));
    cycle(&mut app, false);
    assert_eq!(app.preview().id, second);
}

#[test]
fn moving_a_tab_keeps_its_draft_selection_and_saved_order() {
    use super::super::editor::{Buffer, Target};
    let mut app = app();
    let first = open(&mut app, "first.txt");
    let active = open(&mut app, "second.txt");
    let mut editor = Buffer::new(
        "original".into(),
        Target::Local("project/second.txt".into()),
    );
    editor.document.edit("unfinished".into());
    app.preview_mut().editor = Some(editor);
    let ids = |app: &App| app.tabs.files.iter().map(|tab| tab.id).collect::<Vec<_>>();
    for _ in 0..2 {
        let _ = app.update(Message::MoveActiveTab(false));
        assert_eq!(ids(&app), [active, first]);
        assert_eq!(app.preview().id, active);
        assert!(app.preview().editor.as_ref().unwrap().document.dirty());
    }
    app.remember_project_tabs();
    let mut restored = self::app();
    restored.workspace =
        serde_json::from_value(serde_json::to_value(&app.workspace).unwrap()).unwrap();
    let _ = restored.load_directory();
    assert_eq!(restored.tabs.files[0].title, "second.txt");
    assert_eq!(restored.preview().title, "second.txt");
    let _ = app.update(Message::SearchEverywhere(
        crate::app::search_everywhere::Event::Open(crate::app::search_everywhere::Scope::All),
    ));
    let _ = app.update(Message::MoveActiveTab(true));
    assert_eq!(ids(&app), [active, first]);
    let _ = app.update(Message::DismissDialog);
    let _ = app.update(Message::MoveActiveTab(true));
    assert_eq!(ids(&app), [first, active]);
    assert_eq!(app.preview().id, active);
}

#[tokio::test]
async fn keyboard_opens_tab_menus_and_reaches_hidden_and_closed_files() {
    use iced::{
        advanced::renderer::Headless,
        futures::StreamExt,
        keyboard::{
            Key, Modifiers,
            key::{Code, Named, Physical},
        },
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    for (name, code, menu) in [
        ("О", Code::KeyJ, TabMenu::Open),
        ("Л", Code::KeyK, TabMenu::Actions),
    ] {
        let mut app = app();
        for i in 0..25 {
            open(&mut app, &format!("long-name-{i}.txt"));
        }
        let closed = open(&mut app, "closed.txt");
        let _ = app.close_tab(closed);
        let last = app.preview().id;
        let first = app.tabs.files[0].id;
        let _ = app.select_tab(first);
        let msg = crate::app::shortcuts::key_message(
            &Key::Character(name.into()),
            Physical::Code(code),
            Modifiers::COMMAND | Modifiers::SHIFT,
            &app.workspace.preferences.shortcuts,
        )
        .unwrap();
        let mut stream = task::into_stream(app.update(msg)).unwrap();
        let size = iced::Size::new(1080., 720.);
        let mut messages = Vec::new();
        {
            let mut ui = UserInterface::build(
                app.view(),
                size,
                user_interface::Cache::default(),
                &mut renderer,
            );
            while let Some(action) = stream.next().await {
                match action {
                    Action::Widget(mut op) => {
                        ui.operate(&renderer, op.as_mut());
                        let _ = op.finish();
                    }
                    Action::Output(message) => messages.push(message),
                    _ => {}
                }
            }
        }
        for message in messages {
            let _ = app.update(message);
        }
        assert!(app.tabs.menu.is_some());
        assert_eq!(app.tabs.menu_kind, menu);
        let mut ui = iced_test::Simulator::with_size(diff_settings(), size, app.view());
        if menu == TabMenu::Actions {
            for key in [
                Named::Home,
                Named::ArrowDown,
                Named::ArrowDown,
                Named::Enter,
            ] {
                ui.tap_key(key);
            }
            for message in ui.into_messages() {
                let _ = app.update(message);
            }
            assert_eq!(app.tabs.menu_kind, TabMenu::Closed);
            ui = iced_test::Simulator::with_size(diff_settings(), size, app.view());
            ui.tap_key(Named::ArrowDown);
        } else {
            ui.tap_key(Named::End);
            assert!(
                ui.find(iced::widget::Id::from(format!("open-file-tab-{last}")))
                    .unwrap()
                    .visible_bounds()
                    .is_some()
            );
        }
        ui.tap_key(Named::Enter);
        let actions = ui.into_messages().collect::<Vec<_>>();
        assert_eq!(actions.len(), 1);
        if menu == TabMenu::Actions {
            assert!(matches!(actions[0],Message::ReopenSelected(id) if id==closed));
        } else {
            assert!(matches!(actions[0],Message::SelectTab(id) if id==last));
        }
        for action in actions {
            let _ = app.update(action);
        }
        assert!(app.tabs.menu.is_none());
        assert_eq!(
            app.preview().title,
            if menu == TabMenu::Actions {
                "closed.txt"
            } else {
                "long-name-24.txt"
            }
        );
    }
}

#[test]
fn keyboard_panel_cycle_reaches_tab_controls_diff_choices_and_commit_files() {
    use crate::app::tabs::comparison::Event;
    use iced::keyboard::key::Named::*;
    let mut app = comparison_app();
    app.file_panel_visible = false;
    app.workspace.preferences.show_spaces_sidebar = false;
    app.preview_mut().commit_files = vec![
        ChangedFile {
            original: None,
            path: "balance.py".into(),
            status: 'M',
        },
        ChangedFile {
            original: None,
            path: "next.py".into(),
            status: 'M',
        },
    ]
    .into();
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    for key in [
        F6, Enter, F6, Tab, Enter, Tab, Tab, Tab, Enter, Tab, ArrowRight, Tab, ArrowRight, Tab,
        ArrowRight,
    ] {
        ui.tap_key(key);
    }
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [
                Message::ToggleDiffView(_),
                Message::Comparison(Event::Step(true)),
                Message::Comparison(Event::Files(Some(_))),
                Message::Comparison(Event::View(DiffView::Unified)),
                Message::Comparison(Event::Configure(_)),
                Message::Comparison(Event::Configure(_))
            ]
        ),
        "{messages:?}"
    );
}

#[test]
fn keyboard_empty_preview_supports_search_recent_locations_and_the_project_tree() {
    use crate::app::search_everywhere::{Event, Scope};
    use iced::keyboard::key::Named::*;
    let mut app = app();
    app.workspace.preferences.show_spaces_sidebar = false;
    app.file_panel_visible = false;
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
    for key in [
        F6, Enter, ArrowDown, Space, Tab, Enter, ArrowDown, Enter, End, Enter,
    ] {
        ui.tap_key(key);
    }
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            events.as_slice(),
            [
                Message::SearchEverywhere(Event::Open(Scope::All)),
                Message::SearchEverywhere(Event::Open(Scope::Files)),
                Message::SearchEverywhere(Event::Open(Scope::Recent)),
                Message::SearchEverywhere(Event::Open(Scope::Locations(false))),
                Message::SelectFilePanel(crate::domain::workspace::FilePanel::Project),
            ]
        ),
        "{events:?}"
    );
}

#[tokio::test]
async fn keyboard_tab_focus_follows_reorder_switch_close_and_empty_workspace() {
    use iced::keyboard::{Modifiers, key::Named};
    for tree in [true, false] {
        let mut app = app();
        app.save_blocked = true;
        app.file_panel_visible = tree;
        app.workspace
            .preferences
            .disabled_modules
            .insert("git".into());
        let path = PathBuf::from("project").join("last.txt");
        app.tree.insert(
            "project".into(),
            vec![crate::domain::workspace::FileEntry {
                name: "last.txt".into(),
                path: path.clone(),
                directory: false,
            }],
        );
        let first = open(&mut app, "first.txt");
        let _ = app.finish_preview(first, Ok(Document::plain("first".into())));
        let last = open(&mut app, "last.txt");
        let _ = app.finish_preview(last, Ok(Document::plain("last".into())));
        let mut ui = WorkspaceKeyboard::new().await;
        for (event, id) in [
            (Message::CycleTab(false), first),
            (Message::MoveActiveTab(true), first),
            (Message::CloseActiveTab, last),
        ] {
            let task = app.update(event);
            assert_eq!(app.preview().id, id);
            ui.expect_focus(&app, task, format!("text-editor-{id}"))
                .await;
        }
        let task = app.update(Message::CloseActiveTab);
        assert!(!app.preview().is_open());
        let expected = if tree {
            format!("project:{}", path.display())
        } else {
            "empty-search".into()
        };
        ui.expect_focus(&app, task, expected).await;
        let events = ui.keys(
            &app,
            &[WorkspaceKeyboard::key(Named::Enter, Modifiers::NONE)],
        );
        if tree {
            assert!(
                matches!(events.as_slice(), [Message::OpenFile(file)] if file == &path),
                "{events:?}"
            );
        } else {
            assert!(
                matches!(events.as_slice(), [Message::SearchEverywhere(_)]),
                "{events:?}"
            );
            let task = app.update(Message::ReopenClosedTab);
            ui.expect_focus(&app, task, format!("text-editor-{}", app.preview().id))
                .await;
        }
    }
}

#[tokio::test]
async fn keyboard_tab_switch_focuses_rendered_markdown_and_images() {
    let mut app = app();
    app.file_panel_visible = false;
    app.workspace
        .preferences
        .disabled_modules
        .insert("git".into());
    app.workspace.preferences.markdown_view_mode = MarkdownViewMode::Preview;
    let markdown = open(&mut app, "readme.md");
    let _ = app.finish_preview(markdown, Ok(Document::plain("[link](docs.md)".into())));
    let picture = open(&mut app, "icon.png");
    let _ = app.update(Message::ImageLoaded(
        app.generation,
        picture,
        Ok(iced::widget::image::Handle::from_rgba(1, 1, vec![255; 4])),
    ));
    let mut ui = WorkspaceKeyboard::new().await;
    let task = app.update(Message::SelectTab(markdown));
    ui.expect_focus(&app, task, crate::ui::markdown::PREVIEW_FOCUS)
        .await;
    let task = app.update(Message::SelectTab(picture));
    ui.expect_focus(&app, task, format!("image-preview-{picture}"))
        .await;
}

#[test]
fn keyboard_file_parts_skip_unavailable_directions_for_working_files_and_revisions() {
    use iced::keyboard::key::Named::*;
    for revision in [false, true] {
        let mut app = app();
        app.file_panel_visible = false;
        app.workspace.preferences.show_spaces_sidebar = false;
        if revision {
            let _ = app.open_git_revision("project".into(), "large.txt".into(), "abc".into());
        } else {
            open(&mut app, "large.txt");
        }
        let first = app.preview().id;
        let next = TextCursor { offset: 6, line: 2 };
        let page = Document::plain("first\n".into()).with_page(Some(TextPage {
            cursor: TextCursor::default(),
            next: Some(next),
            version: None,
        }));
        let _ = app.finish_preview(first, Ok(page));
        let actions = |app: &App| {
            let mut ui =
                iced_test::Simulator::with_size(diff_settings(), (1080., 720.), app.view());
            for key in [F6, F6, Enter, ArrowRight, Space, Tab, Enter] {
                ui.tap_key(key);
            }
            ui.into_messages().collect::<Vec<_>>()
        };
        let events = actions(&app);
        assert!(
            matches!(
                events.as_slice(),
                [
                    Message::ReadFilePart(id, PageDirection::Next),
                    Message::ReadFilePart(_, PageDirection::Refresh),
                    Message::ReadFilePart(_, PageDirection::Next)
                ] if *id == first
            ),
            "{events:?}"
        );
        let _ = app.update(events.into_iter().next().unwrap());
        assert!(app.preview().loading);
        let last = app.preview().id;
        let page = Document::plain("last".into()).with_page(Some(TextPage {
            cursor: next,
            next: None,
            version: None,
        }));
        let _ = app.finish_preview(last, Ok(page));
        let events = actions(&app);
        assert!(
            matches!(
                events.as_slice(),
                [
                    Message::ReadFilePart(id, PageDirection::Previous),
                    Message::ReadFilePart(_, PageDirection::Refresh),
                    Message::ReadFilePart(_, PageDirection::Previous)
                ] if *id == last
            ),
            "{events:?}"
        );
        let _ = app.update(events.into_iter().next().unwrap());
        assert!(app.preview().loading);
    }
}

#[tokio::test]
async fn keyboard_file_part_focus_survives_loading_and_new_request_ids() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        widget::Id,
    };
    use iced_test::runtime::{UserInterface, user_interface};

    let mut app = app();
    let first = open(&mut app, "large.txt");
    let next = TextCursor { offset: 6, line: 2 };
    let page = Document::plain("first\n".into()).with_page(Some(TextPage {
        cursor: TextCursor::default(),
        next: Some(next),
        version: None,
    }));
    let _ = app.finish_preview(first, Ok(page));
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1080., 720.);
    let mut ui = UserInterface::build(
        app.view(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    let id = Id::new("file-part-next");
    ui.operate(&renderer, &mut operation::focusable::focus(id.clone()));
    let mut cache = ui.into_cache();
    let _ = app.update(Message::ReadFilePart(first, PageDirection::Next));
    let request = app.preview().id;
    assert_ne!(first, request);
    for ready in [false, true] {
        if ready {
            let page = Document::plain("last".into()).with_page(Some(TextPage {
                cursor: next,
                next: None,
                version: None,
            }));
            let _ = app.finish_preview(request, Ok(page));
        }
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        let mut focused = operation::focusable::is_focused(id.clone());
        ui.operate(&renderer, &mut operation::black_box(&mut focused));
        assert!(matches!(focused.finish(), operation::Outcome::Some(true)));
        cache = ui.into_cache();
    }
}

#[test]
fn keyboard_panel_cycle_keeps_editor_tab_input_and_markdown_controls_separate() {
    use iced::keyboard::key::Named::*;
    let mut app = app();
    app.file_panel_visible = false;
    app.workspace.preferences.show_spaces_sidebar = false;
    app.workspace.preferences.markdown_view_mode = MarkdownViewMode::Source;
    let tab = open(&mut app, "guide.md");
    let _ = app.finish_preview(tab, Ok(Document::new("# Heading".into(), "markdown")));
    let mut ui = iced_test::Simulator::with_size(diff_settings(), (1440., 920.), app.view());
    for key in [F6, Tab, Enter, Tab, Space, F6, Tab] {
        ui.tap_key(key);
    }
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [
                Message::SetMarkdownViewMode(_, MarkdownViewMode::Split),
                Message::SetMarkdownViewMode(_, MarkdownViewMode::Preview),
                Message::Editor(crate::app::editor::Event::Action(
                    _,
                    iced::widget::text_editor::Action::Edit(_)
                ))
            ]
        ),
        "{messages:?}"
    );
}

#[tokio::test]
async fn keyboard_refresh_of_a_changed_large_file_keeps_focus_on_the_first_part() {
    use iced::{futures::StreamExt, widget::operation};
    use iced_test::runtime::{Action, task};
    let root = tempfile::tempdir().unwrap();
    let directory = dunce::canonicalize(root.path()).unwrap();
    let path = directory.join("changed.txt");
    std::fs::write(&path, "line\n".repeat(20_000)).unwrap();
    let source = Source::Working {
        root: directory,
        path: path.clone(),
        compare: false,
    };
    let start = source
        .clone()
        .read_page(TextCursor::default(), None)
        .await
        .unwrap()
        .page
        .unwrap();
    let second = source
        .clone()
        .read_page(start.next.unwrap(), start.version)
        .await
        .unwrap();
    let mut app = app();
    app.save_blocked = true;
    let id = open(&mut app, "changed.txt");
    app.preview_mut().source = Some(source);
    app.preview_mut().page_history = vec![start.cursor];
    let _ = app.finish_preview(id, Ok(second));
    let mut ui = WorkspaceKeyboard::new().await;
    let refresh = "file-part-refresh";
    ui.expect_focus(&app, operation::focus(refresh), refresh)
        .await;
    std::fs::write(&path, "updated\n").unwrap();
    let mut actions = task::into_stream(app.read_file_part(id, PageDirection::Refresh)).unwrap();
    ui.expect_focus(&app, Task::none(), refresh).await;
    let mut result = None;
    while let Some(action) = actions.next().await {
        if let Action::Output(Message::FilePrepared(_, request, Preparation::Text, read)) = action {
            assert_eq!(request, app.preview().id);
            result = Some(read.unwrap());
        }
    }
    let updated = result.unwrap();
    assert_eq!(updated.page.unwrap().cursor, TextCursor::default());
    let request = app.preview().id;
    let _ = app.continue_preview(request, Preparation::Text, Ok(updated.clone()));
    let task = app.finish_preview(request, Ok(updated));
    ui.expect_focus(&app, task, refresh).await;
    assert!(app.preview().page_history.is_empty());
}
