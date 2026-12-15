use super::*;
use crate::i18n::{I18n, Language};
use std::rc::Rc;
#[test]
fn obsolete_completion_cannot_replace_new_query() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.text_search.serial = 2;
    app.text_search.project = Some(Search::new(0, PathBuf::from("/project")));
    app.text_search.project.as_mut().unwrap().busy = true;
    let _ = app.update_text_search(Event::Loaded(true, 1, Results::default()));
    assert!(app.text_search.project.as_ref().unwrap().busy);
    app.text_search.cancel();
    let _ = app.update_text_search(Event::Loaded(true, 2, Results::default()));
    assert!(app.text_search.project.is_none());
}
#[test]
fn replace_all_uses_one_undo_step() {
    let mut document = crate::domain::editor::Document::new("кот кот".into());
    let pattern = text_search::compile("кот", &Options::default()).unwrap();
    assert!(document.edit(pattern.replace_all(&document.text, "пёс").into_owned()));
    assert_eq!(document.text.as_str(), "пёс пёс");
    document.undo(false);
    assert_eq!(document.text.as_str(), "кот кот");
}

fn editor_app(language: Language) -> App {
    let mut app = App::new(Rc::new(I18n::new(language)));
    app.workspace
        .create_space("Search".into(), vec![PathBuf::from("project")]);
    app.loaded = true;
    let _ = app.open_file(PathBuf::from("project/file.txt"));
    let id = app.preview().id;
    let _ = app.finish_preview(
        id,
        Ok(crate::ui::code::Document::new("кот кот\n".into(), "txt")),
    );
    app
}
#[tokio::test]
async fn replacement_updates_editor_and_undo_restores_original() {
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(false));
    let _ = app.update_text_search(Event::Query(false, "кот".into()));
    let _ = app.update_text_search(Event::Replacement("пёс".into()));
    let apply = app.update_text_search(Event::Replace(true));
    let mut actions = iced_test::runtime::task::into_stream(apply).unwrap();
    use iced::futures::StreamExt;
    while let Some(iced_test::runtime::Action::Output(message)) = actions.next().await {
        let _ = app.update(message);
    }
    assert_eq!(app.editor_buffer().unwrap().content.text(), "пёс пёс\n");
    assert!(app.editor_buffer().unwrap().document.dirty());
    let id = app.preview().id;
    let _ = app.update_editor(editor::Event::Undo(id, false));
    assert_eq!(app.editor_buffer().unwrap().content.text(), "кот кот\n");
}
#[test]
fn unicode_match_navigation_selects_exact_text() {
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(false));
    let found = text_search::matches(
        "кот кот\n",
        &text_search::compile("кот", &Options::default()).unwrap(),
        10,
    );
    app.text_search.file.as_mut().unwrap().results.hits = found
        .into_iter()
        .map(|found| crate::infrastructure::text_search::Hit {
            path: PathBuf::new(),
            found,
        })
        .collect();
    let _ = app.update_text_search(Event::Move(false, true));
    assert_eq!(
        app.editor_buffer().unwrap().content.selection().as_deref(),
        Some("кот")
    );
    assert_eq!(
        app.editor_buffer()
            .unwrap()
            .content
            .cursor()
            .position
            .column,
        13
    );
}
#[test]
fn translated_search_panels_fit_the_workspace() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = editor_app(language);
        let _ = app.update_text_search(Event::Open(false));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        assert!(ui.find(iced::widget::Id::from("file-search")).is_ok());
        drop(ui);
        let _ = app.update_text_search(Event::Open(true));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        assert!(ui.find(iced::widget::Id::from("project-search")).is_ok());
        assert!(ui.find(app.i18n.text(Key::FindNoResults)).is_err());
        drop(ui);
        app.text_search.project.as_mut().unwrap().query = "no-hit".into();
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        assert!(ui.find(app.i18n.text(Key::FindNoResults)).is_ok());
        assert!(ui.find(app.i18n.text(Key::FindRefresh)).is_ok());
        assert!(ui.find(app.i18n.text(Key::FindPin)).is_err());
    }
}

#[test]
fn opening_file_search_again_preserves_query_and_pending_search() {
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(false));
    let _ = app.update_text_search(Event::Query(false, "кот".into()));
    let serial = app.text_search.serial;
    let _ = app.update_text_search(Event::Open(false));
    assert_eq!(app.text_search.serial, serial);
    assert_eq!(app.file_search().unwrap().query, "кот");
}

#[test]
fn floating_search_windows_remember_independent_geometry_after_reopening() {
    use iced::{Point, Rectangle, Size, widget::Id};
    let mut app = editor_app(Language::English);
    let file_origin = Point::new(70., 90.);
    let project_origin = Point::new(150., 160.);
    let file_size = Size::new(555., 105.);
    let project_size = Size::new(730., 400.);

    for (project, origin, size, id) in [
        (false, file_origin, file_size, "file-search-window"),
        (true, project_origin, project_size, "project-search-window"),
    ] {
        let _ = app.update_text_search(Event::Open(project));
        let _ = app.update_text_search(Event::Place(
            project,
            Placement {
                origin: Some(origin),
                size: Some(size),
            },
        ));
        let _ = app.update_text_search(Event::Close(project));
        let _ = app.update_text_search(Event::Open(project));
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        let actual = ui.find(Id::from(id)).unwrap().visible_bounds().unwrap();
        assert_eq!(actual, Rectangle::new(origin, size));
        drop(ui);
        let _ = app.update_text_search(Event::Close(project));
    }
    let _ = app.update_text_search(Event::Open(false));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
    let actual = ui
        .find(Id::from("file-search-window"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert_eq!(actual, Rectangle::new(file_origin, file_size));
}

#[tokio::test]
async fn replacing_an_obsolete_snapshot_preserves_newer_typing() {
    use iced::futures::StreamExt;
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(false));
    let _ = app.update_text_search(Event::Query(false, "кот".into()));
    let pending = app.update_text_search(Event::Replace(true));
    let tab = app.preview().id;
    let _ = app.update_editor(editor::Event::Replace(tab, "new draft".into()));
    let mut actions = iced_test::runtime::task::into_stream(pending).unwrap();
    while let Some(iced_test::runtime::Action::Output(message)) = actions.next().await {
        let _ = app.update(message);
    }
    assert_eq!(
        app.editor_buffer().unwrap().document.text.as_str(),
        "new draft"
    );
}

#[test]
fn stale_result_cannot_move_the_editor_cursor_outside_the_source() {
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(false));
    let pattern = text_search::compile("target", &Options::default()).unwrap();
    let path = app.preview().path.clone().unwrap();
    let before = app.editor_buffer().unwrap().content.cursor();
    for text in ["x target", "\na target"] {
        app.text_search.file.as_mut().unwrap().results.hits =
            text_search::matches(text, &pattern, 1)
                .into_iter()
                .map(|found| crate::infrastructure::text_search::Hit {
                    path: path.clone(),
                    found,
                })
                .collect();
        let _ = app.reveal_match();
        assert_eq!(app.editor_buffer().unwrap().content.cursor(), before);
    }
}

#[test]
fn double_click_opens_the_selected_file_and_exact_match() {
    use crate::infrastructure::text_search::Hit;

    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(true));
    let path = PathBuf::from("project/other.rs");
    let body = "let name = \"кот кот\";\n";
    let pattern = text_search::compile("кот", &Options::default()).unwrap();
    let search = app.text_search.project.as_mut().unwrap();
    search.query = "кот".into();
    search.results.hits = text_search::matches(body, &pattern, 10)
        .into_iter()
        .map(|found| Hit {
            path: path.clone(),
            found,
        })
        .collect();
    let _ = app.update_text_search(Event::Select(1));
    assert_eq!(app.text_search.project.as_ref().unwrap().selected, 1);
    let _ = app.update_text_search(Event::Select(1));
    assert!(app.text_search.project.is_none());
    assert_eq!(app.preview().path.as_ref(), Some(&path));
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(crate::ui::code::Document::new(body.into(), "rs")));
    let _ = app.reveal_match();
    let content = &app.editor_buffer().unwrap().content;
    assert_eq!(content.selection().as_deref(), Some("кот"));
    assert_eq!(
        content.cursor().position.column,
        body.rfind("кот").unwrap() + "кот".len()
    );
}

#[test]
fn clicking_the_selected_result_keeps_its_preview() {
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(true));
    let path = app.preview().path.clone().unwrap();
    let pattern = text_search::compile("кот", &Options::default()).unwrap();
    let mut excerpt = Excerpt::new(0);
    excerpt.push("кот кот");
    let preview = Arc::new(source::Preview::new(path.clone(), 1, excerpt, &pattern));
    let search = app.text_search.project.as_mut().unwrap();
    search.query = "кот".into();
    search.results.hits = text_search::matches("кот кот", &pattern, 10)
        .into_iter()
        .map(|found| crate::infrastructure::text_search::Hit {
            path: path.clone(),
            found,
        })
        .collect();
    search.preview = Some(preview.clone());
    app.text_search.last_click = Some((0, std::time::Instant::now() - Duration::from_secs(1)));

    let _ = app.update_text_search(Event::Select(0));
    let search = app.text_search.project.as_ref().unwrap();
    assert_eq!(search.selected, 0);
    assert!(Arc::ptr_eq(search.preview.as_ref().unwrap(), &preview));
}

#[test]
fn preview_stays_in_place_when_a_different_result_loads() {
    use crate::infrastructure::text_search::Hit;
    use crate::ui::screens::text_search::PREVIEW_ID;

    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(true));
    let pattern = text_search::compile("word", &Options::default()).unwrap();
    let paths = [
        PathBuf::from("project/first.rs"),
        PathBuf::from("project/second.rs"),
    ];
    let search = app.text_search.project.as_mut().unwrap();
    search.query = "word".into();
    let found = text_search::matches("word", &pattern, 1).remove(0);
    search.results.hits = paths
        .iter()
        .map(|path| Hit {
            path: path.clone(),
            found: found.clone(),
        })
        .collect();
    search.prepare_results();

    let preview = |path: PathBuf, rows: usize| {
        let mut excerpt = Excerpt::new(0);
        for _ in 0..rows {
            excerpt.push("word");
        }
        Arc::new(source::Preview::new(path, 1, excerpt, &pattern))
    };
    let bounds = |app: &App| {
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view())
            .find(iced::widget::Id::from(PREVIEW_ID))
            .unwrap()
            .visible_bounds()
            .unwrap()
    };
    let serial = app.text_search.serial;
    let _ = app.update_text_search(Event::Preview(
        serial,
        0,
        CancellationToken::new(),
        Some(preview(paths[0].clone(), 1)),
    ));
    let initial = bounds(&app);
    let _ = app.update_text_search(Event::Select(1));
    assert_eq!(bounds(&app), initial);
    assert_eq!(
        app.text_search
            .project
            .as_ref()
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .path,
        paths[0],
    );

    let obsolete = CancellationToken::new();
    obsolete.cancel();
    let _ = app.update_text_search(Event::Preview(serial, 1, obsolete, None));
    assert_eq!(bounds(&app), initial);

    let _ = app.update_text_search(Event::Preview(
        serial,
        1,
        CancellationToken::new(),
        Some(preview(paths[1].clone(), 9)),
    ));
    assert_eq!(bounds(&app), initial);
    assert_eq!(
        app.text_search
            .project
            .as_ref()
            .unwrap()
            .preview
            .as_ref()
            .unwrap()
            .path,
        paths[1],
    );
}

#[test]
fn project_search_corner_and_divider_resize_the_results_and_preview() {
    use crate::{
        infrastructure::text_search::Hit,
        ui::screens::text_search::{PREVIEW_ID, RESULTS_ID},
    };
    use iced::{Event as Input, Point, Rectangle, Vector, mouse, widget::Id};

    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(true));
    let path = PathBuf::from("project/first.rs");
    let pattern = text_search::compile("word", &Options::default()).unwrap();
    let source = "let word = 1;\n".repeat(36);
    let mut excerpt = Excerpt::new(0);
    source.lines().for_each(|line| excerpt.push(line));
    let search = app.text_search.project.as_mut().unwrap();
    search.query = "word".into();
    search.results.hits = text_search::matches(&source, &pattern, 36)
        .into_iter()
        .map(|found| Hit {
            path: path.clone(),
            found,
        })
        .collect();
    search.prepare_results();
    search.preview = Some(Arc::new(source::Preview::new(path, 9, excerpt, &pattern)));

    let mut bounds = [Rectangle::default(); 4];
    for step in 0..4 {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        let [window, results, preview, divider] = [
            "project-search-window",
            RESULTS_ID,
            PREVIEW_ID,
            "project-search-divider",
        ]
        .map(|id| ui.find(Id::new(id)).unwrap().visible_bounds().unwrap());
        if step == 1 {
            assert!(window.width > bounds[0].width && window.height > bounds[0].height);
            assert!(results.width > bounds[1].width && results.height > bounds[1].height);
            assert!(preview.width > bounds[2].width && preview.height > bounds[2].height);
        }
        if step == 2 {
            assert_eq!(window, bounds[0]);
            assert!(results.height > bounds[1].height + 60.);
            assert!(preview.height < bounds[2].height - 60.);
            assert!(divider.y > bounds[3].y + 60.);
        }
        if let Some(output) = crate::infrastructure::paths::render_dir() {
            ui.snapshot(&app.theme())
                .unwrap()
                .matches_image(PathBuf::from(output).join(format!("search-resize-{step}")))
                .unwrap();
        }
        if step == 3 {
            assert_eq!(window, bounds[0]);
            assert!(results.height < bounds[1].height - 90.);
            assert!(preview.height > bounds[2].height + 90.);
            break;
        }
        bounds = [window, results, preview, divider];
        let (start, delta) = if step == 0 {
            (
                Point::new(window.x + window.width - 5., window.y + window.height - 5.),
                Vector::new(90., 180.),
            )
        } else {
            (
                divider.center(),
                Vector::new(0., if step == 1 { 70. } else { -110. }),
            )
        };
        ui.point_at(start);
        ui.simulate([Input::Mouse(mouse::Event::ButtonPressed(
            mouse::Button::Left,
        ))]);
        let end = start + delta;
        ui.point_at(end);
        ui.simulate([
            Input::Mouse(mouse::Event::CursorMoved { position: end }),
            Input::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(messages.iter().any(|message| match message {
            Message::TextSearch(Event::Place(true, _)) => step == 0,
            Message::TextSearch(Event::ResizePanes(_)) => step > 0,
            _ => false,
        }));
        for message in messages {
            let _ = app.update(message);
        }
    }
}

#[tokio::test]
async fn opening_the_first_search_preview_keeps_the_result_list_scrolled() {
    use crate::ui::theme;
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
            if id == Some(&Id::new(RESULTS_ID)) {
                self.0 = Some(offset.y);
            }
        }
    }

    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::Open(true));
    let path = PathBuf::from("project/file.txt");
    let pattern = text_search::compile("word", &Options::default()).unwrap();
    let text = "word\n".repeat(60);
    let search = app.text_search.project.as_mut().unwrap();
    search.query = "word".into();
    search.results.hits = text_search::matches(&text, &pattern, 60)
        .into_iter()
        .map(|found| crate::infrastructure::text_search::Hit {
            path: path.clone(),
            found,
        })
        .collect();
    search.prepare_results();
    let size = Size::new(1080., 720.);
    let mut renderer =
        iced_test::renderer::Renderer::new(theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut ui = UserInterface::build(
        app.view(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    ui.operate(
        &renderer,
        &mut operation::scrollable::scroll_to(
            Id::new(RESULTS_ID),
            iced::widget::scrollable::AbsoluteOffset {
                x: None,
                y: Some(100.),
            },
        ),
    );
    let mut scroll = Scroll::default();
    ui.operate(&renderer, &mut scroll);
    assert_eq!(scroll.0, Some(100.));
    let cache = ui.into_cache();

    let mut excerpt = Excerpt::new(1);
    excerpt.push("word");
    let preview = Arc::new(source::Preview::new(path, 1, excerpt, &pattern));
    let _ = app.update_text_search(Event::Preview(
        app.text_search.serial,
        0,
        CancellationToken::new(),
        Some(preview),
    ));
    let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
    let mut scroll = Scroll::default();
    ui.operate(&renderer, &mut scroll);
    assert_eq!(scroll.0, Some(100.));
}

fn with_hits(project: bool, language: Language) -> App {
    let mut app = editor_app(language);
    let _ = app.update_text_search(if project {
        Event::Open(true)
    } else {
        Event::OpenReplace
    });
    let path = app.preview().path.clone().unwrap();
    let pattern = text_search::compile("кот", &Options::default()).unwrap();
    let search = app.search_mut(project).unwrap();
    search.query = "кот".into();
    let text = if project {
        "кот\n".repeat(65)
    } else {
        "кот кот\n".into()
    };
    search.results.hits = text_search::matches(&text, &pattern, 100)
        .into_iter()
        .map(|found| crate::infrastructure::text_search::Hit {
            path: path.clone(),
            found,
        })
        .collect();
    search.prepare_results();
    app
}

fn reverse(key: iced::keyboard::key::Named) -> iced::Event {
    let mut event = iced_test::simulator::press_key(iced::keyboard::Key::Named(key), None);
    if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. }) = &mut event {
        *modifiers = iced::keyboard::Modifiers::SHIFT;
    }
    event
}

#[test]
fn keyboard_file_search_activates_the_focused_button_and_preserves_text_input() {
    use iced::keyboard::key::Named::*;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let app = with_hits(false, language);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        ui.simulate([reverse(F6)]);
        for key in [Tab, Tab, Tab, Enter] {
            ui.tap_key(key);
        }
        ui.simulate([reverse(Enter)]);
        for key in [
            Tab, Enter, Tab, Space, Tab, Enter, Tab, Enter, Tab, Enter, Tab,
        ] {
            ui.tap_key(key);
        }
        ui.typewrite("x");
        for key in [Tab, Enter, Tab, Space, Escape] {
            ui.tap_key(key);
        }
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(),[
            Message::TextSearch(Event::Move(false,true)),
            Message::TextSearch(Event::Move(false,false)),
            Message::TextSearch(Event::Option(false,0)),
            Message::TextSearch(Event::Option(false,1)),
            Message::TextSearch(Event::Option(false,2)),
            Message::TextSearch(Event::Move(false,false)),
            Message::TextSearch(Event::Move(false,true)),
            Message::TextSearch(Event::Replacement(value)),
            Message::TextSearch(Event::Replace(false)),
            Message::TextSearch(Event::Replace(true)),
            Message::TextSearch(Event::Close(false))
        ] if value=="x"),
            "{messages:?}"
        );
    }
}

#[test]
fn keyboard_project_search_separates_result_navigation_from_fields_and_actions() {
    use iced::keyboard::key::Named::*;
    let app = with_hits(true, Language::Russian);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    for key in [
        Tab, Tab, Tab, Home, End, ArrowDown, ArrowUp, Tab, Enter, Tab, Tab, Tab, Enter, Tab, Tab,
        Tab, End, Home, PageDown, PageUp, Enter, Tab, Enter, Tab, Space, Escape,
    ] {
        ui.tap_key(key);
    }
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(),[
        Message::TextSearch(Event::Move(true,true)),
        Message::TextSearch(Event::Move(true,false)),
        Message::TextSearch(Event::Option(true,0)),
        Message::TextSearch(Event::Folder(folder)),
        Message::TextSearch(Event::Jump(usize::MAX)),
        Message::TextSearch(Event::Jump(0)),
        Message::TextSearch(Event::ResultPage(true)),
        Message::TextSearch(Event::ResultPage(false)),
        Message::TextSearch(Event::Activate),
        Message::TextSearch(Event::Pin),
        Message::TextSearch(Event::Refresh),
        Message::TextSearch(Event::Close(true))
    ] if folder.is_empty()),
        "{messages:?}"
    );
}

#[test]
fn keyboard_project_pages_span_snippet_windows_and_ignore_obsolete_requests() {
    let mut app = with_hits(true, Language::Spanish);
    let serial = app.text_search.serial;
    for (action, index) in [
        (Event::Jump(usize::MAX), 64),
        (Event::Step(true), 0),
        (Event::Step(false), 64),
        (Event::PageReady(serial, false, 12), 52),
        (Event::PageReady(serial + 1, true, 10), 52),
        (Event::Jump(0), 0),
        (Event::PageReady(serial, false, 15), 0),
    ] {
        let _ = app.update_text_search(action);
        let search = app.text_search.project.as_ref().unwrap();
        assert_eq!(search.selected, index);
        assert!(search.snippet_window.contains(&index));
    }
}

#[test]
fn keyboard_pinned_results_retain_controls_and_can_be_reopened_from_the_workspace() {
    use iced::keyboard::key::Named::*;
    let mut app = with_hits(true, Language::English);
    let _ = app.update_text_search(Event::Pin);
    app.workspace.preferences.show_spaces_sidebar = false;
    app.file_panel_visible = false;
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    for key in [F6, F6, F6, Tab, ArrowDown, Enter, Escape] {
        ui.tap_key(key);
    }
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            messages.as_slice(),
            [
                Message::TextSearch(Event::Move(true, true)),
                Message::TextSearch(Event::Activate),
                Message::TextSearch(Event::Close(true))
            ]
        ),
        "{messages:?}"
    );
    let _ = app.update_text_search(Event::Close(true));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.tap_key(F6);
    ui.tap_key(F6);
    ui.tap_key(Enter);
    assert!(matches!(
        ui.into_messages().next(),
        Some(Message::TextSearch(Event::Restore))
    ));
    let serial = app.text_search.serial;
    let _ = app.update_text_search(Event::Restore);
    assert_ne!(serial, app.text_search.serial);
    assert_eq!(
        app.text_search.project.as_ref().unwrap().return_focus,
        Some(iced::widget::Id::new("search-restore"))
    );
}

#[tokio::test]
async fn nested_search_and_replace_restore_the_original_focus_on_escape() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
        widget::Id,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut app = editor_app(Language::English);
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1080., 720.);
    let original = Id::new("tab-actions-trigger");
    let mut ui = UserInterface::build(
        app.view(),
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    ui.operate(
        &renderer,
        &mut operation::focusable::focus(original.clone()),
    );
    let mut cache = ui.into_cache();
    for (event, expected) in [
        (Event::Open(false), Id::new("file-search")),
        (Event::OpenReplace, Id::new("file-replacement")),
        (Event::Open(true), Id::new("project-search")),
        (Event::Close(true), Id::new("file-replacement")),
        (Event::Close(false), original),
    ] {
        let task = app.update_text_search(event);
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        let mut messages = Vec::new();
        let mut stream = task::into_stream(task).unwrap();
        while let Some(action) = stream.next().await {
            match action {
                Action::Widget(mut op) => {
                    ui.operate(&renderer, op.as_mut());
                    while let operation::Outcome::Chain(mut next) = op.finish() {
                        ui.operate(&renderer, next.as_mut());
                        op = next;
                    }
                }
                Action::Output(message) => messages.push(message),
                _ => {}
            }
        }
        let mut focused = operation::focusable::find_focused();
        ui.operate(&renderer, &mut operation::black_box(&mut focused));
        assert!(
            matches!(focused.finish(),operation::Outcome::Some(id) if id==expected),
            "{expected:?}"
        );
        cache = ui.into_cache();
        for message in messages {
            let _ = app.update(message);
        }
    }
}

#[tokio::test]
async fn project_search_cancellation_resumes_a_pending_file_query() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let mut app = editor_app(Language::English);
    let _ = app.update_text_search(Event::OpenReplace);
    let _ = app.update_text_search(Event::Query(false, "кот".into()));
    let _ = app.update_text_search(Event::Replacement("пёс".into()));
    let _ = app.update_text_search(Event::Open(true));
    let mut stream = task::into_stream(app.update_text_search(Event::Close(true))).unwrap();
    let mut restarted = false;
    while let Some(action) = stream.next().await {
        if let Action::Output(Message::TextSearch(Event::Run(false, serial))) = action {
            assert_eq!(serial, app.text_search.serial);
            restarted = true;
        }
    }
    assert!(restarted);
    let search = app.file_search().unwrap();
    assert_eq!(search.query, "кот");
    assert_eq!(search.replacement, "пёс");
    assert!(search.replace);
}

#[test]
fn keyboard_project_preview_scrolls_without_changing_the_selected_result() {
    use iced::keyboard::key::Named::*;
    let mut app = with_hits(true, Language::English);
    let pattern = text_search::compile("кот", &Options::default()).unwrap();
    let mut excerpt = Excerpt::new(1);
    for _ in 0..36 {
        excerpt.push("кот");
    }
    let path = app.preview().path.clone().unwrap();
    app.text_search.project.as_mut().unwrap().preview =
        Some(Arc::new(source::Preview::new(path, 12, excerpt, &pattern)));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    for _ in 0..4 {
        ui.simulate([reverse(Tab)]);
    }
    ui.simulate([reverse(ArrowDown)]);
    ui.tap_key(Tab);
    for key in [ArrowRight, ArrowDown, PageUp, ArrowLeft] {
        ui.tap_key(key);
    }
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(),[
        Message::TextSearch(Event::AdjustPanes(true)),
        Message::TextSearch(Event::ScrollPreview(x,0.)),
        Message::TextSearch(Event::ScrollPreview(0.,y)),
        Message::TextSearch(Event::ScrollPreview(0.,page)),
        Message::TextSearch(Event::ScrollPreview(left,0.))
    ] if *x>0. && *y>0. && *page < -*y && *left<0.),
        "{messages:?}"
    );
}

#[test]
fn keyboard_search_title_moves_resizes_and_restores_only_its_own_window() {
    use iced::keyboard::key::Named::*;
    for project in [false, true] {
        let app = with_hits(project, Language::English);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        if project {
            ui.tap_key(Tab);
        } else {
            ui.simulate([reverse(F6)]);
        }
        ui.tap_key(ArrowLeft);
        ui.simulate([reverse(ArrowRight)]);
        ui.tap_key(Enter);
        let messages = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(messages.as_slice(),[
            Message::TextSearch(Event::Place(a,moved)),
            Message::TextSearch(Event::Place(b,resized)),
            Message::TextSearch(Event::Place(c,reset))
        ] if *a==project && *b==project && *c==project && moved.origin.is_some() && moved.size.is_none()
            && resized.size.is_some_and(|size|size.width==if project{936.}else{636.})
            && *reset==Placement::default()),
            "{messages:?}"
        );
    }
}
