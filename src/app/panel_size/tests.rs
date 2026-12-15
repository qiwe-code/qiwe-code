use super::*;
use crate::{
    domain::changes::Source,
    i18n::{I18n, Language},
    ui::code::Document,
};
use std::rc::Rc;

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.workspace
        .create_space("Work".into(), vec!["project".into()]);
    app.loaded = true;
    app
}

fn resize(app: &mut App, target: Target, grow: bool) {
    let message = app
        .resize_panel_message(target, grow)
        .expect("visible divider");
    let _ = app.update(message);
}

#[test]
fn hidden_panels_and_missing_projects_have_no_resize_actions() {
    let mut app = app();
    app.workspace.preferences.show_spaces_sidebar = false;
    app.file_panel_visible = false;
    assert!(
        Target::ALL
            .into_iter()
            .all(|target| app.resize_panel_message(target, true).is_none())
    );
    app.workspace.preferences.show_spaces_sidebar = true;
    app.file_panel_visible = true;
    app.workspace.selected_project = None;
    assert!(app.resize_panel_message(Target::Files, true).is_none());
    assert!(app.resize_panel_message(Target::Spaces, true).is_some());
    app.navigation = Navigation::Settings;
    assert!(app.resize_panel_message(Target::Spaces, true).is_none());
}

#[test]
fn side_panels_use_saved_widths_and_stop_at_each_limit() {
    for (target, min, max) in [
        (
            Target::Spaces,
            Preferences::MIN_SPACES_SIDEBAR_WIDTH,
            Preferences::MAX_SPACES_SIDEBAR_WIDTH,
        ),
        (
            Target::Files,
            Preferences::MIN_FILE_PANEL_WIDTH,
            Preferences::MAX_FILE_PANEL_WIDTH,
        ),
        (Target::Deployment, 220., 640.),
    ] {
        let mut app = app();
        app.workspace.preferences.spaces_sidebar_right = true;
        app.modules.deployment.open = true;
        let width = |prefs: &Preferences| match target {
            Target::Spaces => prefs.spaces_sidebar_width,
            Target::Files => prefs.file_panel_width,
            Target::Deployment => prefs.deployment_panel_width,
            _ => unreachable!(),
        };
        let initial = width(&app.workspace.preferences);
        resize(&mut app, target, true);
        assert_eq!(width(&app.workspace.preferences), initial + 32.);
        assert!(app.saving);
        for (grow, limit) in [(false, min), (true, max)] {
            for _ in 0..20 {
                let Some(message) = app.resize_panel_message(target, grow) else {
                    break;
                };
                let _ = app.update(message);
            }
            assert_eq!(width(&app.workspace.preferences), limit);
            assert!(app.resize_panel_message(target, grow).is_none());
            assert!(app.resize_panel_message(target, !grow).is_some());
        }
    }
}

#[test]
fn growing_the_open_bottom_panel_decreases_the_workspace_share_without_saving() {
    let mut app = app();
    app.modules.terminal.open = true;
    app.sync_panels();
    let workspace_share = |app: &App| {
        let Node::Split { ratio, .. } = *app.panes.layout() else {
            panic!("expected a bottom panel");
        };
        ratio
    };
    let initial = workspace_share(&app);
    resize(&mut app, Target::Bottom, true);
    assert!((workspace_share(&app) - (initial - 0.05)).abs() < f32::EPSILON);
    resize(&mut app, Target::Bottom, false);
    assert!((workspace_share(&app) - initial).abs() < f32::EPSILON);
    assert!(!app.saving);
}

#[test]
fn lower_file_tools_share_the_divider_and_only_the_visible_tool_can_resize() {
    let mut app = app();
    let tree_share = |app: &App| {
        let Node::Split { ratio, .. } = *app.outline.dock.panes.layout() else {
            panic!("expected a project tree with a second tool");
        };
        ratio
    };
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Bookmarks));
    let initial = tree_share(&app);
    resize(&mut app, Target::Bookmarks, true);
    let reduced = tree_share(&app);
    assert!(reduced < initial);
    assert!(app.resize_panel_message(Target::Structure, true).is_none());
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Structure));
    assert_eq!(tree_share(&app), reduced);
    assert!(app.resize_panel_message(Target::Bookmarks, true).is_none());
    resize(&mut app, Target::Structure, false);
    assert!((tree_share(&app) - initial).abs() < f32::EPSILON);
    let _ = app.update(Message::ToggleFilePanel(FilePanel::Structure));
    assert!(app.resize_panel_message(Target::Structure, false).is_none());
}

fn git_app() -> App {
    use crate::domain::repository::Repository;
    let mut app = app();
    app.repository = Some(
        Repository {
            root: "project".into(),
            branches: Vec::new(),
            commits: Vec::new(),
            next_history: None,
            remote: None,
            remotes: Vec::new(),
            head: "main".into(),
        }
        .into(),
    );
    app.workspace.preferences.show_git = true;
    app.sync_panels();
    app
}

fn column_widths(git: &crate::modules::git::State) -> (f32, f32) {
    let regions = git
        .git_panes
        .layout()
        .pane_regions(1., 50., iced::Size::new(1200., 400.));
    let mut widths = (0., 0.);
    for (id, panel) in git.git_panes.iter() {
        match panel {
            GitPanel::Branches => widths.0 = regions[id].width,
            GitPanel::Files => widths.1 = regions[id].width,
            GitPanel::Commits => {}
        }
    }
    widths
}

#[test]
fn git_column_actions_follow_their_dividers_when_branches_are_hidden() {
    let mut app = git_app();
    assert!(app.resize_panel_message(Target::GitFiles, true).is_none());
    let initial = column_widths(&app.modules.git);
    resize(&mut app, Target::GitBranches, true);
    assert!(column_widths(&app.modules.git).0 > initial.0);
    app.show_commit_files();
    let before = column_widths(&app.modules.git);
    resize(&mut app, Target::GitFiles, true);
    let after = column_widths(&app.modules.git);
    assert_eq!(after.0, before.0);
    assert!(after.1 > before.1);
    app.modules.git.toggle_branches();
    assert!(
        app.resize_panel_message(Target::GitBranches, true)
            .is_none()
    );
    let expanded = column_widths(&app.modules.git);
    resize(&mut app, Target::GitFiles, false);
    assert!(column_widths(&app.modules.git).1 < expanded.1);
    app.close_commit_files();
    assert!(app.resize_panel_message(Target::GitFiles, true).is_none());
}

#[test]
fn editor_and_extra_log_resizing_keep_the_primary_log_unchanged() {
    use crate::modules::git::log::Action;
    let mut app = git_app();
    let initial = column_widths(&app.modules.git);
    let _ = app.update_log(Action::New);
    let panel = app.logs.active;
    resize(&mut app, Target::GitBranches, true);
    let widened = column_widths(&app.logs.extra[&panel].git);
    assert!(widened.0 > initial.0);
    let _ = app.update_log(Action::Editor);
    let editor = app.preview().id;
    resize(&mut app, Target::GitBranches, false);
    assert!(column_widths(&app.logs.extra[&editor].git).0 < initial.0);
    assert_eq!(column_widths(&app.logs.extra[&panel].git), widened);
    assert_eq!(column_widths(&app.modules.git), initial);
    let _ = app.close_tab(editor);
    app.logs.extra.get_mut(&panel).unwrap().file = Some(Default::default());
    assert!(
        app.resize_panel_message(Target::GitBranches, true)
            .is_none()
    );
}

#[test]
fn only_side_by_side_comparisons_resize_and_save_the_before_share() {
    let mut app = app();
    let _ = app.open_working_change("project/file.txt".into());
    let id = app.preview().id;
    assert!(app.resize_panel_message(Target::DiffBefore, true).is_none());
    let _ = app.finish_preview(
        id,
        Ok(Document::from_source(
            Source {
                text: "new".into(),
                previous: Some("old".into()),
                ..Default::default()
            },
            "txt",
        )),
    );
    resize(&mut app, Target::DiffBefore, true);
    assert_eq!(app.workspace.preferences.diff_before_share, 0.55);
    assert!(app.saving);
    app.workspace.preferences.diff_before_share = 0.16;
    resize(&mut app, Target::DiffBefore, false);
    assert_eq!(
        app.workspace.preferences.diff_before_share,
        Preferences::MIN_DIFF_PANE_SHARE
    );
    assert!(
        app.resize_panel_message(Target::DiffBefore, false)
            .is_none()
    );
    app.workspace.preferences.diff_view = DiffView::Unified;
    assert!(app.resize_panel_message(Target::DiffBefore, true).is_none());
}
