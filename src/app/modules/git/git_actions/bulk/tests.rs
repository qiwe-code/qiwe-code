use super::*;
use crate::domain::git::{Error, Operation};
use crate::domain::repository::{Branch, project::BranchKey};
use crate::{
    app::git_actions,
    domain::repository::{ReferenceKind, Repository},
    i18n::{I18n, Language},
};
use std::rc::Rc;

fn app() -> App {
    let mut app = App::new(Rc::new(I18n::new(Language::English)));
    app.loaded = true;
    let branches = ["main", "one", "two"]
        .into_iter()
        .map(|name| Branch {
            name: name.into(),
            reference: format!("refs/heads/{name}"),
            current: name == "main",
            kind: ReferenceKind::Local,
        })
        .collect();
    app.repository = Some(
        Repository {
            root: "/project".into(),
            branches,
            commits: Vec::new(),
            next_history: None,
            remote: None,
            remotes: vec!["origin".into()],
            head: "main".into(),
        }
        .into(),
    );
    app.modules
        .git
        .branch_selection
        .selected
        .extend(["one", "two"].map(|name| BranchKey {
            root: "/project".into(),
            reference: format!("refs/heads/{name}"),
        }));
    app
}

#[test]
fn bulk_review_scrolls_by_keyboard_before_any_confirmation() {
    use iced::{keyboard::key::Named::*, widget::Id};
    let mut app = app();
    app.workspace
        .create_space("Team".into(), vec!["/project".into()]);
    app.workspace.preferences.show_git = true;
    app.sync_panels();
    let _ = app.update_bulk_git(Event::Choose(Action::Delete));
    let dialog = app.modules.git.git_actions.bulk.dialog.as_mut().unwrap();
    let template = dialog.targets[0].clone();
    dialog.targets = (0..25)
        .map(|i| {
            let mut target = template.clone();
            target.branch.name = format!("topic-{i}");
            target.key.reference = format!("refs/heads/topic-{i}");
            target
        })
        .collect();
    let mut ui =
        iced_test::Simulator::with_size(iced::Settings::default(), (1000., 450.), app.view());
    let last = Id::new("git-bulk-target-24");
    assert!(ui.find(last.clone()).unwrap().visible_bounds().is_none());
    for key in [Tab, PageDown, End, Enter, Space] {
        ui.tap_key(key);
    }
    assert!(ui.find(last).unwrap().visible_bounds().is_some());
    assert!(
        ui.find(Id::new("git-bulk-confirm"))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
    ui.tap_key(Home);
    assert!(
        ui.find(Id::new("git-bulk-target-0"))
            .unwrap()
            .visible_bounds()
            .is_some()
    );
    ui.tap_key(Escape);
    let events = ui
        .into_messages()
        .map(crate::app::modules::host_message)
        .collect::<Vec<_>>();
    assert!(
        matches!(
            events.as_slice(),
            [AppMessage::Git(git_actions::Message::Close)]
        ),
        "{events:?}"
    );
}

#[test]
fn batches_require_confirmation_and_keep_source_identity_and_destination_names() {
    let mut app = app();
    assert!(app.bulk_allowed(Action::Push));
    let task = app.update_git(git_actions::Message::Bulk(Event::Choose(Action::Push)));
    assert_eq!(task.units(), 0);
    assert!(!app.modules.git.git_actions.pending);
    let dialog = app.modules.git.git_actions.bulk.dialog.as_ref().unwrap();
    assert_eq!(dialog.targets.len(), 2);
    for target in &dialog.targets {
        match target.operation(Action::Push) {
            Operation::Push {
                source,
                remote,
                name,
            } => {
                assert_eq!(source, target.key.reference);
                assert_eq!(remote, "origin");
                assert_eq!(name, target.branch.name);
            }
            _ => panic!("Expected a branch push"),
        }
    }
    assert!(app.update_bulk_git(Event::Submit).units() > 0);
    assert!(app.modules.git.git_actions.pending);
    assert_eq!(app.update_bulk_git(Event::Submit).units(), 0);
}

#[test]
fn partial_failures_leave_only_failed_branches_for_an_explicit_retry() {
    let mut app = app();
    let _ = app.update_bulk_git(Event::Choose(Action::Delete));
    let targets = app
        .modules
        .git
        .git_actions
        .bulk
        .dialog
        .as_ref()
        .unwrap()
        .targets
        .clone();
    let _ = app.update_bulk_git(Event::Submit);
    let request = app.modules.git.git_actions.request;
    let generation = app.generation;
    let _ = app.update_bulk_git(Event::Finished(
        request,
        generation,
        vec![
            Outcome {
                target: targets[0].clone(),
                result: Ok(()),
            },
            Outcome {
                target: targets[1].clone(),
                result: Err(Error::BranchInWorktree),
            },
        ],
    ));
    assert!(!app.modules.git.git_actions.pending);
    let dialog = app.modules.git.git_actions.bulk.dialog.as_ref().unwrap();
    assert_eq!(dialog.targets.len(), 1);
    assert_eq!(dialog.targets[0].key, targets[1].key);
    assert_eq!(dialog.targets[0].error, Some(Error::BranchInWorktree));
    assert!(app.update_bulk_git(Event::Submit).units() > 0);
}

#[test]
fn current_branches_disable_batch_deletion_and_stale_completions_are_ignored() {
    let mut app = app();
    app.modules.git.branch_selection.selected.insert(BranchKey {
        root: "/project".into(),
        reference: "refs/heads/main".into(),
    });
    assert!(!app.bulk_allowed(Action::Delete));
    assert_eq!(
        app.update_bulk_git(Event::Choose(Action::Delete)).units(),
        0
    );
    assert!(app.modules.git.git_actions.bulk.dialog.is_none());
    app.modules
        .git
        .branch_selection
        .selected
        .retain(|key| key.reference != "refs/heads/main");
    let _ = app.update_bulk_git(Event::Choose(Action::Pull));
    let _ = app.update_bulk_git(Event::Submit);
    let request = app.modules.git.git_actions.request;
    let _ = app.update_bulk_git(Event::Finished(request + 1, app.generation, Vec::new()));
    assert!(app.modules.git.git_actions.pending);
    assert!(app.modules.git.git_actions.bulk.dialog.is_some());
    let _ = app.update_bulk_git(Event::Finished(request, app.generation + 1, Vec::new()));
    assert!(!app.modules.git.git_actions.pending);
    assert!(app.modules.git.git_actions.bulk.dialog.is_none());
}
