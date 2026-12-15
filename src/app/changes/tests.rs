use super::*;
use crate::i18n::{I18n, Language};
use crate::ui::theme::iced;
use std::{path::PathBuf, rc::Rc};

fn folder_test_app(grouped: bool) -> (App, Vec<PathBuf>) {
    use crate::domain::{
        changes::{FileChange, FileStatus},
        workspace::FilePanel,
    };
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    let project = PathBuf::from("project");
    app.workspace
        .create_space("Work".into(), vec![project.clone()]);
    app.workspace.preferences.show_git = false;
    app.file_panel = FilePanel::Changes;
    app.changes.loaded = true;
    let roots = if grouped {
        vec![project.join("repo"), project.join("repo-other")]
    } else {
        vec![project]
    };
    std::sync::Arc::make_mut(&mut app.changes.status).roots = roots.clone();
    for (index, root) in roots.iter().enumerate() {
        for path in [
            format!("src/top{index}.rs"),
            format!("src/nested/middle{index}.rs"),
            format!("src/nested/deep/leaf{index}.rs"),
            format!("src-other/sibling{index}.rs"),
        ] {
            std::sync::Arc::make_mut(&mut app.changes.status)
                .files
                .insert(
                    root.join(path),
                    FileChange {
                        status: FileStatus::Modified,
                        original: None,
                    },
                );
        }
    }
    (app, roots)
}

fn assert_visible_files(app: &App, visible: &[&str], hidden: &[&str]) {
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
    for file in visible {
        assert!(ui.find(*file).unwrap().visible_bounds().is_some(), "{file}");
    }
    for file in hidden {
        assert!(ui.find(*file).is_err(), "{file}");
    }
}

#[test]
fn collapsing_a_worktree_folder_keeps_all_descendants_closed_after_reopening() {
    let (mut app, _) = folder_test_app(false);
    assert_visible_files(
        &app,
        &["top0.rs", "middle0.rs", "leaf0.rs", "sibling0.rs"],
        &[],
    );
    for _ in 0..2 {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        ui.click("src").unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
    }
    assert_visible_files(
        &app,
        &["top0.rs", "sibling0.rs"],
        &["middle0.rs", "leaf0.rs"],
    );
    let _ = app.update(Message::ToggleWorktreeFolder {
        repository: None,
        path: "src/nested".into(),
    });
    assert_visible_files(
        &app,
        &["top0.rs", "middle0.rs", "sibling0.rs"],
        &["leaf0.rs"],
    );
}

#[test]
fn collapsing_a_repository_closes_its_folders_without_changing_other_repositories() {
    let (mut app, roots) = folder_test_app(true);
    for _ in 0..2 {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        ui.click(iced::widget::Id::from(format!(
            "changes-repository-{}",
            roots[0].display()
        )))
        .unwrap();
        for message in ui.into_messages() {
            let _ = app.update(message);
        }
    }
    assert_visible_files(
        &app,
        &["top1.rs", "middle1.rs", "leaf1.rs", "sibling1.rs"],
        &["top0.rs", "middle0.rs", "leaf0.rs", "sibling0.rs"],
    );
    let _ = app.update(Message::ToggleWorktreeFolder {
        repository: Some(roots[0].clone()),
        path: "src".into(),
    });
    assert_visible_files(
        &app,
        &["top0.rs", "top1.rs", "middle1.rs", "leaf1.rs"],
        &["middle0.rs", "leaf0.rs"],
    );
}

#[test]
fn grouped_folder_collapse_preserves_similar_siblings_and_other_repository_paths() {
    let (mut app, roots) = folder_test_app(true);
    for _ in 0..2 {
        let _ = app.update(Message::ToggleWorktreeFolder {
            repository: Some(roots[0].clone()),
            path: "src".into(),
        });
    }
    assert_visible_files(
        &app,
        &[
            "top0.rs",
            "sibling0.rs",
            "top1.rs",
            "middle1.rs",
            "leaf1.rs",
        ],
        &["middle0.rs", "leaf0.rs"],
    );
}

#[test]
fn uncommitted_files_are_visible_in_the_side_panel_and_open_from_the_tree() {
    use crate::domain::{
        changes::{FileChange, FileStatus},
        workspace::FilePanel,
    };
    let mut app = App::new(Rc::new(I18n::new(Language::Russian)));
    app.loaded = true;
    app.workspace
        .create_space("Work".into(), vec![PathBuf::from("/project")]);
    app.file_panel = FilePanel::Changes;
    app.changes.loaded = true;
    let path = PathBuf::from("/project/services/changed.py");
    std::sync::Arc::make_mut(&mut app.changes.status)
        .files
        .insert(
            path.clone(),
            FileChange {
                status: FileStatus::Modified,
                original: None,
            },
        );
    for index in 0..50 {
        std::sync::Arc::make_mut(&mut app.changes.status)
            .files
            .insert(
                PathBuf::from(format!("/project/services/file{index:02}.py")),
                FileChange {
                    status: FileStatus::Added,
                    original: None,
                },
            );
    }
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    let bounds = ui.find("changed.py").unwrap().visible_bounds().unwrap();
    assert!(bounds.width > 0. && bounds.height > 0.);
    assert!(ui.find("M").is_err());
    let panel = ui
        .find(iced::widget::Id::new("project-files-panel"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    let browser = ui
        .find(iced::widget::Id::new("project-files-browser"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert_eq!(browser.x, panel.x);
    assert_eq!(browser.width, panel.width);
    assert!(ui.find("file49.py").unwrap().visible_bounds().is_none());
    if let Some(output) = crate::infrastructure::paths::render_dir().map(PathBuf::from) {
        ui.snapshot(&iced::Theme::Dark)
            .unwrap()
            .matches_image(output.join("uncommitted-panel"))
            .unwrap();
    }
    let top = (browser.x + browser.width - 5., browser.y + 12.);
    let bottom = (top.0, browser.y + browser.height - 14.);
    ui.point_at(top);
    ui.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
        iced::mouse::Button::Left,
    ))]);
    ui.point_at(bottom);
    ui.simulate([
        iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: bottom.into(),
        }),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ]);
    assert!(ui.find("file49.py").unwrap().visible_bounds().is_some());
    ui.simulate([iced::Event::Mouse(iced::mouse::Event::ButtonPressed(
        iced::mouse::Button::Left,
    ))]);
    ui.point_at(top);
    ui.simulate([
        iced::Event::Mouse(iced::mouse::Event::CursorMoved {
            position: top.into(),
        }),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(
            iced::mouse::Button::Left,
        )),
    ]);
    ui.click("changed.py").unwrap();
    for _ in 0..51 {
        ui.tap_key(iced::keyboard::key::Named::ArrowDown);
    }
    assert!(ui.find("file49.py").unwrap().visible_bounds().is_some());
    assert!(ui.find("changed.py").unwrap().visible_bounds().is_none());
    assert!(
        matches!(ui.into_messages().collect::<Vec<_>>().as_slice(), [Message::OpenWorkingChange(file)] if *file == path)
    );
}

#[test]
fn status_results_cannot_cross_project_or_request_boundaries() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.generation = 4;
    app.changes.request = 2;
    app.changes.pending = true;
    let mut status = Worktree::default();
    status.folders.insert(
        PathBuf::from("/old"),
        crate::domain::changes::FileStatus::Modified,
    );
    let _ = app.update_changes(Event::Loaded(3, 2, Ok(Arc::new(status.clone()))));
    let _ = app.update_changes(Event::Loaded(4, 1, Ok(Arc::new(status))));
    assert!(app.changes.status.folders.is_empty());
    assert!(app.changes.pending);
    let _ = app.update_changes(Event::Loaded(4, 2, Ok(Arc::default())));
    assert!(!app.changes.pending);
    assert!(app.changes.loaded);
    let _ = app.update_changes(Event::Loaded(4, 2, Err(Failure::Read)));
    assert_eq!(app.changes.error, Some(Failure::Read));
    let _ = app.update_changes(Event::Loaded(4, 2, Ok(Arc::default())));
    assert!(app.changes.error.is_none());
}

#[test]
fn background_previews_preserve_scroll_and_reject_old_file_results() {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.generation = 2;
    app.file_request = 5;
    app.preview_mut().id = 5;
    app.preview_mut().scroll_y = 240.;
    app.preview_mut().document = Some(Document::new("current".to_owned(), "txt").into());
    app.changes.preview_pending = Some(4);
    let _ = app.update_changes(Event::PreviewLoaded(
        2,
        4,
        Ok(Some(Box::new(Document::new("stale".to_owned(), "txt")))),
    ));
    assert_eq!(app.preview().document.as_ref().unwrap().text, "current");
    assert!(app.changes.preview_pending.is_none());
    let _ = app.update_changes(Event::PreviewLoaded(
        2,
        5,
        Ok(Some(Box::new(Document::new("updated".to_owned(), "txt")))),
    ));
    assert_eq!(app.preview().document.as_ref().unwrap().text, "updated");
    assert_eq!(app.preview().scroll_y, 240.);
}

#[tokio::test]
async fn ordinary_editor_refresh_detects_external_edits_without_building_a_git_comparison() {
    use iced::futures::StreamExt;
    use iced_test::runtime::{Action, task};
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let path = root.join("draft.txt");
    std::fs::write(&path, "first").unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec![root.to_owned()]);
    let _ = app.open_file(path.clone());
    let id = app.preview().id;
    let _ = app.finish_preview(id, Ok(Document::new("first".into(), "txt")));
    for (text, changed) in [("first", false), ("second", true)] {
        std::fs::write(&path, text).unwrap();
        let mut events = task::into_stream(app.refresh_preview()).unwrap();
        let Some(Action::Output(Message::Worktree(Event::PreviewLoaded(
            generation,
            request,
            Ok(document),
        )))) = events.next().await
        else {
            panic!("Expected preview result")
        };
        assert_eq!(document.is_some(), changed);
        if let Some(ref document) = document {
            assert!(document.comparison.is_none());
        }
        let _ = app.update_changes(Event::PreviewLoaded(generation, request, Ok(document)));
        assert_eq!(app.editor_buffer().unwrap().document.text.as_str(), text);
    }
}

#[tokio::test]
async fn idle_git_watch_notifies_on_changes_and_skips_repeated_results() {
    use iced::futures::StreamExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    assert!(
        std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    let mut events = Box::pin(idle_status((4, 2, root.clone()), Duration::from_millis(10)));
    let next = |event| match event {
        Some(Message::Worktree(Event::Loaded(4, 2, Ok(status)))) => status,
        _ => panic!("Expected the current worktree snapshot"),
    };
    assert!(
        next(
            tokio::time::timeout(Duration::from_secs(5), events.next())
                .await
                .unwrap()
        )
        .files
        .is_empty()
    );
    let file = root.join("new.txt");
    std::fs::write(&file, "test").unwrap();
    assert!(
        next(
            tokio::time::timeout(Duration::from_secs(5), events.next())
                .await
                .unwrap()
        )
        .files
        .contains_key(&file)
    );
    assert!(
        tokio::time::timeout(Duration::from_millis(125), events.next())
            .await
            .is_err()
    );
    std::fs::remove_file(&file).unwrap();
    assert!(
        next(
            tokio::time::timeout(Duration::from_secs(5), events.next())
                .await
                .unwrap()
        )
        .files
        .is_empty()
    );
}

#[test]
fn folder_checkbox_includes_collapsed_children_and_leaves_siblings_alone() {
    use crate::app::commit::Event as C;
    use crate::domain::changes::FileStatus;
    use iced::mouse::{Button, Event as Mouse};

    for language in [Language::English, Language::Russian, Language::Spanish] {
        let (mut app, roots) = folder_test_app(true);
        app.i18n = Rc::new(I18n::new(language));
        let root = &roots[0];
        let top = root.join("src/top0.rs");
        let leaf = root.join("src/nested/deep/leaf0.rs");
        let sibling = root.join("src-other/sibling0.rs");
        Arc::make_mut(&mut app.changes.status)
            .files
            .get_mut(&root.join("src/nested/middle0.rs"))
            .unwrap()
            .status = FileStatus::Conflict;
        let _ = app.update(Message::Commit(C::Toggle(top.clone())));
        let _ = app.update(Message::Commit(C::Toggle(sibling.clone())));
        app.toggle_worktree_folder(Some(root.clone()), "src".into());
        for expected in [
            BTreeSet::from([top.clone(), leaf, sibling.clone()]),
            BTreeSet::from([sibling]),
        ] {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (1440., 920.),
                app.view(),
            );
            let label = ui.find("src").unwrap().visible_bounds().unwrap();
            ui.point_at((label.x - 33., label.center_y()));
            ui.simulate([
                iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
                iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
            ]);
            let messages = ui.into_messages().collect::<Vec<_>>();
            assert!(
                matches!(messages.as_slice(), [Message::Commit(C::Folder(_))]),
                "{messages:?}"
            );
            for message in messages {
                let _ = app.update(message);
            }
            assert_eq!(app.changes.commit.selected, expected);
            assert_visible_files(&app, &["top1.rs"], &["top0.rs"]);
        }
    }
}

#[test]
fn indented_file_checkbox_does_not_open_the_file() {
    use crate::app::commit::Event as C;
    use iced::mouse::{Button, Event as Mouse};
    let (app, roots) = folder_test_app(false);
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
    let label = ui.find("leaf0.rs").unwrap().visible_bounds().unwrap();
    ui.point_at((label.x - 33., label.center_y()));
    ui.simulate([
        iced::Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        iced::Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ]);
    assert!(matches!(ui.into_messages().collect::<Vec<_>>().as_slice(),
        [Message::Commit(C::Toggle(path))] if path == &roots[0].join("src/nested/deep/leaf0.rs")));
}

#[test]
fn arrows_follow_visible_rows_and_space_selects_without_opening() {
    use crate::app::commit::Event as C;
    use iced::keyboard::key::Named;
    let (mut app, roots) = folder_test_app(false);
    app.toggle_worktree_folder(None, "src/nested".into());
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
    ui.click("top0.rs").unwrap();
    ui.tap_key(Named::ArrowUp);
    ui.tap_key(Named::ArrowRight);
    ui.tap_key(Named::ArrowDown);
    ui.tap_key(Named::Space);
    ui.tap_key(Named::Enter);
    ui.tap_key(Named::ArrowDown);
    ui.tap_key(Named::ArrowLeft);
    let top = roots[0].join("src/top0.rs");
    let messages = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(messages.as_slice(), [
        Message::OpenWorkingChange(clicked),
        Message::ToggleWorktreeFolder {path: nested,..},
        Message::Commit(C::Toggle(selected)),
        Message::OpenWorkingChange(opened),
        Message::ToggleWorktreeFolder {path: sibling,..}
    ] if clicked == &top && nested == "src/nested" && selected == &top && opened == &top && sibling == "src-other"),
        "{messages:?}"
    );
}

#[test]
fn commit_controls_group_files_and_restrict_selection_to_one_repository() {
    use crate::app::commit::{Event as C, Panel};
    let (mut app, roots) = folder_test_app(true);
    let _ = app.update(Message::Commit(C::Expand(false)));
    assert_visible_files(&app, &[], &["top0.rs", "top1.rs"]);
    let _ = app.update(Message::Commit(C::Expand(true)));
    assert_visible_files(&app, &["top0.rs", "top1.rs"], &[]);
    let _ = app.update(Message::Commit(C::Toggle(roots[1].join("src/top1.rs"))));
    let _ = app.update(Message::Commit(C::Toggle(roots[0].join("src/top0.rs"))));
    assert_eq!(app.changes.commit.selected.len(), 1);
    assert_eq!(app.commit_root(), Some(roots[1].clone()));
    let _ = app.update(Message::Commit(C::Restore));
    assert!(!app.changes.commit.pending);
    let _ = app.update(Message::Commit(C::Directories));
    let _ = app.update(Message::Commit(C::Repositories));
    assert_visible_files(&app, &["repo/src/top0.rs"], &["top0.rs"]);
    let _ = app.update(Message::Commit(C::Amend));
    assert!(app.changes.commit.pending);
    let _ = app.update(Message::Commit(C::Loaded(
        app.generation,
        roots[1].clone(),
        true,
        Ok(vec![("a".repeat(40), "summary".into())]),
    )));
    assert!(!app.changes.commit.pending);
    assert_eq!(app.changes.commit.content.text().trim(), "summary");
    for locale in [Language::English, Language::Russian, Language::Spanish] {
        let (mut localized, _) = folder_test_app(false);
        localized.i18n = Rc::new(I18n::new(locale));
        localized.changes.commit.popup = Some((Panel::Settings, iced::Point::new(300., 400.)));
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (1440., 920.),
            localized.view(),
        );
        assert_eq!(
            ui.find(iced::widget::Id::new("working-changes-toolbar"))
                .unwrap()
                .bounds()
                .height,
            30.
        );
        drop(ui);
        localized.workspace.preferences.file_panel_width =
            crate::domain::workspace::Preferences::MIN_FILE_PANEL_WIDTH;
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (1440., 920.),
            localized.view(),
        );
        let group = ui.find(iced::widget::Id::new(Panel::Group.id())).unwrap();
        assert_eq!(group.visible_bounds().unwrap().height, 26.);
        let count = ui.find("0").unwrap();
        assert_eq!(count.visible_bounds().unwrap().width, count.bounds().width);

        assert!(
            ui.find(localized.i18n.text(crate::i18n::Key::CommitPush))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
    }
}

#[test]
fn commit_editor_dispatches_submit_only_with_command_enter() {
    use crate::app::commit::{Event as C, INPUT};
    use iced::keyboard::{self, Modifiers, key};
    let (app, _) = folder_test_app(false);
    for (modifiers, expected) in [
        (Modifiers::COMMAND, Some(false)),
        (Modifiers::COMMAND | Modifiers::SHIFT, Some(true)),
        (Modifiers::NONE, None),
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        ui.click(iced::widget::Id::new(INPUT)).unwrap();
        ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key::Named::Enter),
            modified_key: keyboard::Key::Named(key::Named::Enter),
            physical_key: key::Physical::Code(key::Code::Enter),
            location: keyboard::Location::Standard,
            modifiers,
            repeat: false,
            text: None,
        })]);
        let submitted = ui.into_messages().find_map(|m| {
            if let Message::Commit(C::Submit(push)) = m {
                Some(push)
            } else {
                None
            }
        });
        assert_eq!(submitted, expected);
    }
}

#[test]
fn commit_controls_open_anchored_menus_without_moving_tree_or_message() {
    use crate::app::commit::{INPUT, Panel};
    use iced::widget::Id;
    let (mut app, roots) = folder_test_app(false);
    app.changes
        .commit
        .selected
        .insert(roots[0].join("src/top0.rs"));
    for panel in [
        Panel::Group,
        Panel::Settings,
        Panel::Rollback,
        Panel::History,
    ] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        let tree = ui.find(Id::new("project-files-browser")).unwrap().bounds();
        let editor = ui.find(Id::new(INPUT)).unwrap().bounds();
        let bounds = ui.find(Id::new(panel.id())).unwrap().bounds();
        ui.click(Id::new(panel.id())).unwrap();
        for msg in ui.into_messages() {
            let _ = app.update(msg);
        }
        let (active, point) = app.changes.commit.popup.unwrap();
        assert_eq!(active, panel);
        assert_eq!(point.x, bounds.x);
        assert!(point.y >= bounds.y + bounds.height);
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        assert_eq!(
            ui.find(Id::new("project-files-browser")).unwrap().bounds(),
            tree
        );
        assert_eq!(ui.find(Id::new(INPUT)).unwrap().bounds(), editor);
        if panel == Panel::Settings {
            assert!(
                ui.find(Id::new("commit-author"))
                    .unwrap()
                    .visible_bounds()
                    .is_some()
            );
        }
        ui.click(Id::new("working-changes-toolbar")).unwrap();
        for msg in ui.into_messages() {
            let _ = app.update(msg);
        }
        assert!(app.changes.commit.popup.is_none());
    }
}

#[test]
fn git_activity_opens_once_per_conflict_and_tracks_the_selected_file() {
    use crate::domain::changes::{FileChange, FileStatus, InProgress, OperationKind};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let (mut app, roots) = folder_test_app(false);
        app.i18n = Rc::new(I18n::new(language));
        app.loaded = true;
        let root = &roots[0];
        let file = root.join("src").join("clash.rs");
        let mut status = Worktree::new(
            root,
            [(
                file.clone(),
                FileChange {
                    status: FileStatus::Conflict,
                    original: None,
                },
            )]
            .into(),
        );
        status.operations.insert(
            root.clone(),
            InProgress {
                kind: OperationKind::Rebase,
                step: Some((2, 3)),
                head: "a".repeat(40),
                blocked: true,
            },
        );
        let load = |app: &mut App, value: Worktree| {
            let _ = app.update_changes(Event::Loaded(
                app.generation,
                app.changes.request,
                Ok(Arc::new(value)),
            ));
        };
        load(&mut app, status.clone());
        assert!(app.operations_visible());
        let size = (1152., 720.);
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        assert!(
            ui.find(iced::widget::Id::new("git-activity"))
                .unwrap()
                .visible_bounds()
                .is_some()
        );
        let name = std::path::Path::new("src")
            .join("clash.rs")
            .display()
            .to_string();
        assert!(ui.find(name.as_str()).unwrap().visible_bounds().is_some());
        drop(ui);
        let _ = app.update(Message::DismissDialog);
        load(&mut app, status.clone());
        assert!(!app.operations_visible());
        let _ = app.update_changes(Event::Operations(true));
        let _ = app.update_changes(Event::Resume(root.clone(), false));
        assert!(app.operations_visible());
        let _ = app.update_changes(Event::Review(file.clone()));
        assert!(!app.operations_visible());
        assert_eq!(app.preview().path.as_ref(), Some(&file));
        assert!(app.preview().working_comparison());
        status.operations.clear();
        load(&mut app, Worktree::default());
        load(&mut app, status);
        assert!(app.operations_visible());
        load(&mut app, Worktree::default());
        assert!(!app.operations_visible());
    }
}

fn conflicted_app(language: Language) -> App {
    use crate::domain::{
        changes::{FileChange, FileStatus, InProgress, OperationKind},
        repository::Repository,
    };
    let (mut app, roots) = folder_test_app(false);
    app.loaded = true;
    app.i18n = Rc::new(I18n::new(language));
    app.file_panel_visible = false;
    app.workspace.preferences.show_spaces_sidebar = false;
    let root = &roots[0];
    app.repository = Some(
        Repository {
            root: root.clone(),
            branches: Vec::new(),
            commits: Vec::new(),
            next_history: None,
            remote: None,
            remotes: Vec::new(),
            head: "main".into(),
        }
        .into(),
    );
    let mut status = Worktree::new(
        root,
        (0..40)
            .map(|i| {
                (
                    root.join(format!("clash-{i:02}.rs")),
                    FileChange {
                        status: FileStatus::Conflict,
                        original: None,
                    },
                )
            })
            .collect(),
    );
    status.operations.insert(
        root.clone(),
        InProgress {
            kind: OperationKind::Rebase,
            step: Some((2, 3)),
            head: "a".repeat(40),
            blocked: true,
        },
    );
    app.changes.status = Arc::new(status);
    app
}

#[test]
fn git_activity_keyboard_reaches_conflicts_actions_and_footer_in_small_windows() {
    use iced::keyboard::{Key, Modifiers, key::Named::*};
    for language in [Language::English, Language::Spanish, Language::Russian] {
        let mut app = conflicted_app(language);
        let size = (1000., 430.);
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        let mut reverse = iced_test::simulator::press_key(Key::Named(F6), None);
        if let iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { modifiers, .. }) =
            &mut reverse
        {
            *modifiers = Modifiers::SHIFT;
        }
        ui.simulate([reverse.clone(), reverse.clone(), reverse]);
        ui.tap_key(Enter);
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [Message::Worktree(Event::Operations(true))]
            ),
            "{events:?}"
        );

        app.changes.operations_open = true;
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        for key in [
            F6, ArrowRight, Enter, F6, PageDown, Space, End, Enter, ArrowUp, Space,
        ] {
            ui.tap_key(key);
        }
        assert!(ui.find("clash-39.rs").unwrap().visible_bounds().is_some());
        for key in [F6, Enter, ArrowRight, Space, Escape] {
            ui.tap_key(key);
        }
        let events = ui.into_messages().collect::<Vec<_>>();
        let root = app.workspace.directory().unwrap();
        assert!(
            matches!(events.as_slice(), [
            Message::Worktree(Event::Resume(repo, true)),
            Message::Worktree(Event::Review(page)),
            Message::Worktree(Event::Review(last)),
            Message::Worktree(Event::Review(previous)),
            Message::Worktree(Event::RefreshManually),
            Message::DismissDialog,
            Message::DismissDialog,
        ] if repo == root && page > &root.join("clash-01.rs") && page < previous
            && last == &root.join("clash-39.rs") && previous == &root.join("clash-38.rs")),
            "{events:?}"
        );

        let status = Arc::make_mut(&mut app.changes.status);
        status.operations.get_mut(root).unwrap().blocked = false;
        status.conflicts.clear();
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view());
        for key in [Tab, Enter, ArrowRight, Space] {
            ui.tap_key(key);
        }
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(events.as_slice(), [
            Message::Worktree(Event::Resume(repo, false)),
            Message::Worktree(Event::Resume(other, true))
        ] if repo == root && other == root),
            "{events:?}"
        );
    }
}

#[tokio::test]
async fn worktree_refresh_reveals_the_original_file_then_the_nearest_row_and_refresh_button() {
    use crate::domain::changes::{FileChange, FileStatus};
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        widget::Id,
    };
    use iced_test::runtime::{UserInterface, user_interface};
    #[derive(Default)]
    struct Scroll(f32);
    impl Operation for Scroll {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self)
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _: iced::Rectangle,
            _: iced::Rectangle,
            offset: iced::Vector,
            _: &mut dyn operation::Scrollable,
        ) {
            if id == Some(&Id::new("project-files-browser")) {
                self.0 = offset.y;
            }
        }
    }
    let (mut app, roots) = folder_test_app(false);
    app.loaded = true;
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let size = iced::Size::new(1030., 580.);
    for (step, names, expected) in [
        (0, vec!["b.rs", "c.rs"], "file:b.rs"),
        (1, vec!["b.rs", "c.rs"], "file:b.rs"),
        (2, vec!["c.rs"], "file:c.rs"),
        (3, vec![], "commit-RefreshWorkingChanges"),
        (4, vec!["b.rs"], "commit-RefreshWorkingChanges"),
    ] {
        let mut status = Worktree {
            roots: roots.clone(),
            ..Default::default()
        };
        let added = if step == 1 || step == 2 { 80 } else { 0 };
        for path in names
            .iter()
            .map(|s| s.to_string())
            .chain((0..added).map(|i| format!("a{i:02}.rs")))
        {
            status.files.insert(
                roots[0].join(path),
                FileChange {
                    status: FileStatus::Modified,
                    original: None,
                },
            );
        }
        let _ = app.update_changes(Event::Loaded(
            app.generation,
            app.changes.request,
            Ok(Arc::new(status)),
        ));
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        if step == 0 {
            ui.operate(
                &renderer,
                &mut operation::focusable::focus(Id::new("file:b.rs")),
            );
        }
        let mut focused = operation::focusable::find_focused();
        ui.operate(&renderer, &mut operation::black_box(&mut focused));
        assert!(
            matches!(focused.finish(),operation::Outcome::Some(id) if id==Id::new(expected)),
            "{step} {expected}"
        );
        if step == 1 {
            let mut scroll = Scroll::default();
            ui.operate(&renderer, &mut scroll);
            assert!(scroll.0 > 0.);
        }
        cache = ui.into_cache();
    }
}

#[tokio::test]
async fn git_activity_starts_on_a_safe_control_and_returns_to_the_indicator() {
    use iced::{
        advanced::{
            renderer::Headless,
            widget::{Operation, operation},
        },
        futures::StreamExt,
        widget::Id,
    };
    use iced_test::runtime::{Action, UserInterface, task, user_interface};
    let mut app = conflicted_app(Language::English);
    app.changes.pending = true;
    let first = Id::from(conflict_id(app.changes.status.conflicts.first().unwrap()));
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let mut cache = user_interface::Cache::default();
    let size = iced::Size::new(1000., 430.);
    for (message, expected) in [
        (Message::Worktree(Event::Operations(true)), first),
        (Message::DismissDialog, Id::new("git-activity-trigger")),
        (
            Message::Worktree(Event::Operations(true)),
            Id::new("git-activity-close"),
        ),
    ] {
        let task = app.update(message);
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
        let mut stream = task::into_stream(task).unwrap();
        while let Some(action) = stream.next().await {
            if let Action::Widget(mut op) = action {
                ui.operate(&renderer, op.as_mut());
                while let operation::Outcome::Chain(mut next) = op.finish() {
                    ui.operate(&renderer, next.as_mut());
                    op = next;
                }
            }
        }
        let mut focused = operation::focusable::find_focused();
        ui.operate(&renderer, &mut operation::black_box(&mut focused));
        assert!(
            matches!(focused.finish(), operation::Outcome::Some(id) if id==expected),
            "{expected:?}"
        );
        cache = ui.into_cache();
        Arc::make_mut(&mut app.changes.status).conflicts.clear();
    }
}

#[test]
fn changes_toolbar_tree_and_commit_form_share_the_panel_cycle() {
    use crate::app::commit::{Event as C, Panel};
    use iced::keyboard::key::Named::*;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let (mut app, _) = folder_test_app(false);
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.preferences.show_spaces_sidebar = false;
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1440., 920.), app.view());
        for key in [
            F6, ArrowRight, Enter, End, Space, F6, Space, F6, Tab, Enter, Tab, Space, Tab, Space,
            Tab, Enter, Tab, Enter,
        ] {
            ui.tap_key(key);
        }
        let events = ui.into_messages().collect::<Vec<_>>();
        assert!(
            matches!(
                events.as_slice(),
                [
                    Message::Commit(C::Show(Panel::Group, _)),
                    Message::Commit(C::All),
                    Message::Commit(C::Folder(_)),
                    Message::Commit(C::Submit(false)),
                    Message::Commit(C::Submit(true)),
                    Message::Commit(C::Amend),
                    Message::Commit(C::Show(Panel::History, _)),
                    Message::Commit(C::Show(Panel::Settings, _)),
                ]
            ),
            "{events:?}"
        );
    }
}

#[test]
fn commit_popup_arrows_skip_text_input_and_reveal_history_rows() {
    use crate::app::commit::{Event as C, Panel};
    use iced::keyboard::key::Named::*;
    let (mut app, _) = folder_test_app(false);
    let point = iced::Point::new(250., 220.);
    app.changes.commit.popup = Some((Panel::Group, point));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    for key in [ArrowDown, Space, ArrowDown, Enter, End, Space, Escape] {
        ui.tap_key(key);
    }
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(
            events.as_slice(),
            [
                Message::Commit(C::Directories),
                Message::Commit(C::Repositories),
                Message::Commit(C::Ignored),
                Message::Commit(C::Close)
            ]
        ),
        "{events:?}"
    );

    app.changes.commit.popup = Some((Panel::Settings, point));
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.tap_key(Tab);
    ui.tap_key(ArrowDown);
    ui.typewrite("A");
    for key in [Tab, Space, ArrowDown, Enter, Escape] {
        ui.tap_key(key);
    }
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(events.as_slice(),[
        Message::Commit(C::Author(name)),Message::Commit(C::Sign),Message::Commit(C::Check),Message::Commit(C::Close)
    ] if name=="A"),
        "{events:?}"
    );

    app.changes.commit.popup = Some((Panel::History, point));
    app.changes.commit.history = (0..20)
        .map(|i| (format!("id{i}"), format!("subject {i}\nbody {i}")))
        .collect();
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
    ui.tap_key(End);
    assert!(ui.find("subject 19").unwrap().visible_bounds().is_some());
    ui.tap_key(Enter);
    let events = ui.into_messages().collect::<Vec<_>>();
    assert!(
        matches!(events.as_slice(), [Message::Commit(C::Use(19))]),
        "{events:?}"
    );
    for event in events {
        let _ = app.update(event);
    }
    assert!(app.changes.commit.popup.is_none());
    assert_eq!(
        app.changes.commit.content.text().trim(),
        "subject 19\nbody 19"
    );
}

#[test]
fn rollback_needs_explicit_confirmation_after_reviewing_the_file_list() {
    use crate::app::commit::{Event as C, Panel};
    use iced::keyboard::key::Named::*;
    let (mut app, _) = folder_test_app(false);
    let _ = app.update(Message::Commit(C::All));
    let _ = app.update(Message::Commit(C::Show(
        Panel::Rollback,
        iced::Point::new(250., 210.),
    )));
    for confirm in [false, true] {
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (1080., 720.), app.view());
        for key in [Enter, Space, Tab, End, Enter, Tab] {
            ui.tap_key(key);
        }
        if confirm {
            ui.tap_key(Tab);
        }
        ui.tap_key(Enter);
        let events = ui.into_messages().collect::<Vec<_>>();
        if confirm {
            assert!(
                matches!(events.as_slice(), [Message::Commit(C::Restore)]),
                "{events:?}"
            );
        } else {
            assert!(
                matches!(events.as_slice(), [Message::Commit(C::Close)]),
                "{events:?}"
            );
        }
        assert!(!app.changes.commit.pending);
    }
}
