use super::*;
use crate::{
    domain::workspace::{FileEntry, Project, Space},
    i18n::{I18n, Language},
};
use std::{collections::BTreeMap, path::PathBuf, rc::Rc};

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace.spaces = vec![Space {
        name: "Work".into(),
        collapsed: false,
        projects: vec![
            Project {
                name: "Alpha".into(),
                directory: PathBuf::from("/tmp/alpha"),
                pinned: false,
                all_projects_order: None,
            },
            Project {
                name: "Beta".into(),
                directory: PathBuf::from("/tmp/beta"),
                pinned: false,
                all_projects_order: None,
            },
        ],
        archived_projects: Vec::new(),
        deployments: Vec::new(),
    }];
    app.workspace.select_project(0, 0);
    let root = PathBuf::from("/tmp/alpha");
    let file = |path: PathBuf, name: &str| FileEntry {
        path,
        name: name.into(),
        directory: false,
    };
    app.tree = BTreeMap::from([
        (
            root.clone(),
            vec![
                file(root.join("main.rs"), "main.rs"),
                file(root.join("lib.rs"), "lib.rs"),
                FileEntry {
                    path: root.join("src"),
                    name: "src".into(),
                    directory: true,
                },
            ],
        ),
        (
            root.join("src"),
            vec![
                file(root.join("src/app.rs"), "app.rs"),
                file(root.join("src/mod.rs"), "mod.rs"),
            ],
        ),
    ]);
    app
}

#[test]
fn opening_empty_search_defers_file_collection_and_respects_other_dialogs() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    assert!(app.search_everywhere.dialog.is_some());
    assert!(app.search_everywhere.files.is_none());
    app.search_everywhere.dialog = None;

    app.navigation = Navigation::Settings;
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    assert!(app.search_everywhere.dialog.is_none());
    app.navigation = Navigation::Files;

    app.line_navigation = Some(crate::app::line_navigation::Dialog {
        id: 0,
        request: 0,
        value: String::new(),
        error: None,
        loading: false,
    });
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    assert!(app.search_everywhere.dialog.is_none());
}

#[test]
fn queries_rank_files_and_projects_into_rows() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let _ = app.update_search_everywhere(Event::Changed("app".into()));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(
        dialog.rows,
        vec![Row::File {
            name: "app.rs".into(),
            directory: "src".into(),
            path: PathBuf::from("/tmp/alpha/src/app.rs"),
        }]
    );

    let _ = app.update_search_everywhere(Event::Changed("al".into()));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(
        dialog.rows,
        vec![Row::Project {
            space: 0,
            project: 0
        }]
    );

    let _ = app.update_search_everywhere(Event::Changed("zz".into()));
    assert!(
        app.search_everywhere
            .dialog
            .as_ref()
            .unwrap()
            .rows
            .is_empty()
    );
}

#[test]
fn scope_cycling_and_direct_changes_rebuild_rows() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let _ = app.update_search_everywhere(Event::Changed("al".into()));
    let _ = app.update_search_everywhere(Event::CycleScope(false));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(dialog.scope, Scope::Files);
    assert!(dialog.rows.is_empty());

    let _ = app.update_search_everywhere(Event::ChangeScope(Scope::Projects));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(dialog.scope, Scope::Projects);
    assert_eq!(dialog.rows.len(), 1);
}

#[test]
fn selection_moves_and_wraps_through_rows() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let _ = app.update_search_everywhere(Event::Changed("rs".into()));
    let length = app.search_everywhere.dialog.as_ref().unwrap().rows.len();
    assert!(length >= 2);
    let _ = app.update_search_everywhere(Event::Moved(false));
    assert_eq!(
        app.search_everywhere.dialog.as_ref().unwrap().selection,
        length - 1
    );
    for _ in 0..=length {
        let _ = app.update_search_everywhere(Event::Moved(true));
    }
    assert_eq!(app.search_everywhere.dialog.as_ref().unwrap().selection, 0);
}

#[test]
fn activating_a_file_row_closes_the_dialog_and_opens_the_file() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::Files));
    let _ = app.update_search_everywhere(Event::Changed("app".into()));
    let _ = app.update_search_everywhere(Event::Activate(0));
    assert!(app.search_everywhere.dialog.is_none());
    assert_eq!(app.tabs.files.len(), 1);
    assert_eq!(
        app.files.selected_path,
        Some(PathBuf::from("/tmp/alpha/src/app.rs"))
    );
}

#[test]
fn activating_a_project_row_switches_the_project() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let _ = app.update_search_everywhere(Event::Changed("be".into()));
    let _ = app.update_search_everywhere(Event::Activate(0));
    assert!(app.search_everywhere.dialog.is_none());
    assert_eq!(app.workspace.selected_space, Some(0));
    assert_eq!(app.workspace.selected_project, Some(1));
}

#[test]
fn tree_changes_refresh_candidates_on_the_next_query() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let root = PathBuf::from("/tmp/alpha");
    app.tree.insert(
        root.join("docs"),
        vec![FileEntry {
            path: root.join("docs/guide.md"),
            name: "guide.md".into(),
            directory: false,
        }],
    );
    app.search_everywhere.tree_changed();
    let _ = app.update_search_everywhere(Event::Changed("guide".into()));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(dialog.rows.len(), 1);
    assert!(matches!(&dialog.rows[0], Row::File { name, .. } if name == "guide.md"));
}

#[test]
fn visible_windows_center_the_selected_row() {
    let length = 30;
    assert_eq!(visible_window(length, 0), 0..theme::SEARCH_WINDOW_ROWS);
    assert_eq!(visible_window(length, 15), 12..20);
    assert_eq!(visible_window(length, 29), 22..30);
    assert_eq!(visible_window(3, 2), 0..3);
}

#[test]
fn project_queries_skip_the_file_cache_and_switching_scope_uses_the_latest_tree() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::Projects));
    let _ = app.update_search_everywhere(Event::Changed("al".into()));
    assert!(app.search_everywhere.files.is_none());
    let _ = app.update_search_everywhere(Event::ChangeScope(Scope::Files));
    assert_eq!(app.search_everywhere.files.as_ref().unwrap().len(), 4);
    app.tree.clear();
    app.search_everywhere.tree_changed();
    let _ = app.update_search_everywhere(Event::Changed("app".into()));
    assert!(
        app.search_everywhere
            .dialog
            .as_ref()
            .unwrap()
            .rows
            .is_empty()
    );
}

#[tokio::test]
async fn recent_search_keeps_closed_files_and_filters_visited_lines_by_project() {
    let mut app = app();
    let path = PathBuf::from("/tmp/alpha/main.rs");
    let _ = app.open_file(path.clone());
    let tab = app.preview().id;
    let _ = app.finish_preview(
        tab,
        Ok(crate::ui::code::Document::new(
            "one\ntwo\nthree\n".into(),
            "rs",
        )),
    );
    let _ = app.update_search_everywhere(Event::Open(Scope::Files));
    let _ = app.update_search_everywhere(Event::Changed("main.rs:2".into()));
    let _ = app.update_search_everywhere(Event::Selected);
    assert_eq!(
        app.preview()
            .editor
            .as_ref()
            .unwrap()
            .content
            .cursor()
            .position
            .line,
        1
    );
    let _ = app.update_editor(crate::app::editor::Event::Action(
        tab,
        iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('X')),
    ));
    let _ = app.update_search_everywhere(Event::Open(Scope::Locations(true)));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert!(
        matches!(dialog.rows.as_slice(),[Row::Visit(v)] if v.position.line==1 && v.lines[1]=="Xtwo")
    );
    let _ = app.update_search_everywhere(Event::Cancel);
    let _ = app.update_editor(crate::app::editor::Event::Undo(tab, false));
    let _ = app.close_tab(tab);
    assert!(app.preview().path.is_none());
    let _ = app.update_search_everywhere(Event::Open(Scope::Recent));
    assert!(
        matches!(app.search_everywhere.dialog.as_ref().unwrap().rows.as_slice(),[Row::File{path:p,..}] if p==&path)
    );
    let _ = app.update_search_everywhere(Event::Cancel);
    app.workspace.select_project(0, 1);
    let _ = app.update_search_everywhere(Event::Open(Scope::Recent));
    assert!(
        app.search_everywhere
            .dialog
            .as_ref()
            .unwrap()
            .rows
            .is_empty()
    );
}

#[test]
fn navigation_visits_spaces_before_switching_projects() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::Navigation(None)));
    assert_eq!(
        app.search_everywhere.dialog.as_ref().unwrap().rows,
        [Row::Space(0)]
    );
    let _ = app.update_search_everywhere(Event::Selected);
    assert_eq!(app.search_everywhere.dialog.as_ref().unwrap().rows.len(), 2);
    let _ = app.update_search_everywhere(Event::Parent);
    assert_eq!(
        app.search_everywhere.dialog.as_ref().unwrap().scope,
        Scope::Navigation(None)
    );
    let _ = app.update_search_everywhere(Event::Selected);
    let _ = app.update_search_everywhere(Event::Moved(true));
    let _ = app.update_search_everywhere(Event::Selected);
    assert_eq!(app.workspace.selected_project, Some(1));
    assert!(app.search_everywhere.dialog.is_none());
}

#[test]
fn workspace_actions_follow_the_sidebar_and_hide_inactive_git_operations() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.loaded = true;
        for visible in [true, false] {
            app.workspace.preferences.show_spaces_sidebar = visible;
            let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
            let rows = &app.search_everywhere.dialog.as_ref().unwrap().rows;
            assert!(rows.contains(&Row::Workspace(WorkspaceAction::CopyPath)));
            assert!(rows.contains(&Row::Workspace(WorkspaceAction::Settings)));
            assert!(!rows.contains(&Row::Workspace(WorkspaceAction::GitActivity)));
            let title = app.i18n.text(if visible {
                crate::i18n::Key::HideSpacesSidebar
            } else {
                crate::i18n::Key::ShowSpacesSidebar
            });
            let _ = app.update_search_everywhere(Event::Changed(title));
            assert_eq!(
                app.search_everywhere.dialog.as_ref().unwrap().rows.first(),
                Some(&Row::Workspace(WorkspaceAction::Spaces))
            );
            let _ = app.update_search_everywhere(Event::Selected);
            assert_eq!(app.workspace.preferences.show_spaces_sidebar, !visible);
            assert!(app.search_everywhere.dialog.is_none());
        }
    }
}

#[test]
fn actions_rank_localized_labels_without_loading_files_and_use_the_regular_handler() {
    for (language, query) in [
        (Language::English, "project files"),
        (Language::Russian, "файлы проекта"),
        (Language::Spanish, "ARCHIVOS DEL PROYECTO"),
    ] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        let dialog = app.search_everywhere.dialog.as_ref().unwrap();
        assert!(dialog.rows.contains(&Row::Command(Command::GoToFile)));
        assert!(!dialog.rows.contains(&Row::Command(Command::SaveFile)));
        assert!(
            !dialog
                .rows
                .contains(&Row::Command(Command::DeploymentUpload))
        );
        assert!(!dialog.rows.contains(&Row::Command(Command::Pipelines)));
        let _ = app.update_search_everywhere(Event::Changed(query.into()));
        assert_eq!(
            app.search_everywhere.dialog.as_ref().unwrap().rows,
            [Row::Command(Command::ProjectFiles)]
        );
        assert!(app.search_everywhere.files.is_none());
        app.file_panel_visible = false;
        let _ = app.update_search_everywhere(Event::Selected);
        assert!(app.search_everywhere.dialog.is_none());
        assert!(app.file_panel_visible);
        assert_eq!(app.file_panel, crate::domain::workspace::FilePanel::Project);
    }
}

#[test]
fn history_opens_from_the_localized_action_without_retaining_search() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        let _ = app.update_search_everywhere(Event::Changed(
            app.i18n.text(crate::i18n::Key::NotificationHistory),
        ));
        let _ = app.update_search_everywhere(Event::Selected);
        assert!(app.search_everywhere.dialog.is_none());
        assert!(app.notifications.open);
    }
}

#[test]
fn action_opens_a_fresh_file_search_without_leaking_its_query() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
    let _ = app.update_search_everywhere(Event::Changed(app.i18n.text(crate::i18n::Key::GoToFile)));
    let _ = app.update_search_everywhere(Event::Selected);
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(dialog.scope, Scope::Files);
    assert!(dialog.query.is_empty());
}

#[test]
fn reverse_tab_from_all_opens_actions_and_preserves_the_query() {
    let mut app = app();
    let _ = app.update_search_everywhere(Event::Open(Scope::All));
    let _ = app.update_search_everywhere(Event::Changed("project files".into()));
    let _ = app.update_search_everywhere(Event::CycleScope(true));
    let dialog = app.search_everywhere.dialog.as_ref().unwrap();
    assert_eq!(dialog.scope, Scope::Actions);
    assert_eq!(dialog.rows, [Row::Command(Command::ProjectFiles)]);
    let _ = app.update_search_everywhere(Event::CycleScope(false));
    assert_eq!(
        app.search_everywhere.dialog.as_ref().unwrap().scope,
        Scope::All
    );
}

#[tokio::test]
async fn cancelling_search_restores_the_original_tree_focus_after_switching_scopes() {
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
    app.loaded = true;
    app.file_panel_visible = true;
    app.navigation = Navigation::Files;
    let mut renderer =
        iced_test::renderer::Renderer::new(crate::ui::theme::font(), 16.into(), Some("tiny-skia"))
            .await
            .unwrap();
    let size = iced::Size::new(1080., 720.);
    let original = Id::from("project:/tmp/alpha/main.rs".to_owned());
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
        (Event::Open(Scope::All), Id::new(INPUT_ID)),
        (Event::ChangeScope(Scope::Actions), Id::new(INPUT_ID)),
        (Event::Cancel, original),
    ] {
        let task = app.update_search_everywhere(event);
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(app.view(), size, cache, &mut renderer);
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
                    Action::Output(message) => messages.push(message),
                    _ => {}
                }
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

#[test]
fn action_search_opens_commit_editor_and_only_offers_rollback_for_selected_changes() {
    use crate::{domain::workspace::FilePanel, i18n::Key};
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.i18n = Rc::new(I18n::new(language));
        app.file_panel_visible = false;
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        let _ = app.update_search_everywhere(Event::Changed(app.i18n.text(Key::CommitEditor)));
        assert_eq!(
            app.search_everywhere.dialog.as_ref().unwrap().rows.first(),
            Some(&Row::CommitEditor)
        );
        let _ = app.update_search_everywhere(Event::Selected);
        assert!(app.file_panel_visible);
        assert_eq!(app.file_panel, FilePanel::Changes);
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        let rows = &app.search_everywhere.dialog.as_ref().unwrap().rows;
        assert!(rows.contains(&Row::Command(Command::CommitGroup)));
        assert!(!rows.contains(&Row::Command(Command::CommitRollback)));
        app.changes.commit.selected.insert("one.rs".into());
        let _ = app.update_search_everywhere(Event::Changed(app.i18n.text(Key::CommitRollback)));
        assert!(
            app.search_everywhere
                .dialog
                .as_ref()
                .unwrap()
                .rows
                .contains(&Row::Command(Command::CommitRollback))
        );
    }
}

#[test]
fn resize_results_keep_focus_and_selection_at_the_limit_until_dismissed() {
    use crate::app::panel_size::Target;
    use crate::domain::workspace::Preferences;
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = app();
        app.loaded = true;
        app.i18n = Rc::new(I18n::new(language));
        app.workspace.preferences.show_spaces_sidebar = true;
        app.workspace.preferences.spaces_sidebar_width = Preferences::MAX_SPACES_SIDEBAR_WIDTH - 4.;
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        let rows = &app.search_everywhere.dialog.as_ref().unwrap().rows;
        assert!(rows.contains(&Row::Command(Command::FocusToolbar)));
        assert!(!rows.contains(&Row::Workspace(WorkspaceAction::Resize(
            Target::Deployment,
            true
        ))));
        let _ = app.update_search_everywhere(Event::Page(true));
        assert_eq!(
            app.search_everywhere.dialog.as_ref().unwrap().selection,
            theme::SEARCH_WINDOW_ROWS
        );
        let _ = app.update_search_everywhere(Event::Page(false));
        assert_eq!(app.search_everywhere.dialog.as_ref().unwrap().selection, 0);
        let grow = WorkspaceAction::Resize(Target::Spaces, true);
        let query = app.i18n.text(grow.title(&app));
        let _ = app.update_search_everywhere(Event::Changed(query.clone()));
        for _ in 0..2 {
            let _ = app.update(Message::SearchEverywhere(Event::RepeatResize));
            let dialog = app.search_everywhere.dialog.as_ref().unwrap();
            assert_eq!(dialog.query, query);
            assert_eq!(dialog.rows[dialog.selection], Row::Workspace(grow));
            assert_eq!(
                app.workspace.preferences.spaces_sidebar_width,
                Preferences::MAX_SPACES_SIDEBAR_WIDTH
            );
        }
        let _ = app.update_search_everywhere(Event::Cancel);
        let _ = app.update_search_everywhere(Event::Open(Scope::Actions));
        assert!(
            !app.search_everywhere
                .dialog
                .as_ref()
                .unwrap()
                .rows
                .contains(&Row::Workspace(grow))
        );
        let shrink = WorkspaceAction::Resize(Target::Spaces, false);
        let _ = app.update_search_everywhere(Event::Changed(app.i18n.text(shrink.title(&app))));
        let _ = app.update_search_everywhere(Event::Selected);
        assert!(app.search_everywhere.dialog.is_none());
        assert!(
            app.workspace.preferences.spaces_sidebar_width < Preferences::MAX_SPACES_SIDEBAR_WIDTH
        );
    }
}
