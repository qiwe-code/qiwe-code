//! Bundled git state and public integration boundary.

use crate::domain::{
    Failure,
    repository::{
        ChangedFile,
        project::{BranchKey, CommitKey},
    },
};
use actions as git_actions;
use iced::widget::pane_grid;
use selection as branch_selection;
use std::collections::BTreeSet;
pub(crate) mod actions;
pub(crate) mod filter;
pub(crate) mod log;
pub(crate) mod selection;
pub(crate) mod transport;

#[derive(Debug, Clone, Copy)]
pub(crate) enum GitPanel {
    Branches,
    Commits,
    Files,
}

pub(crate) fn git_panes() -> pane_grid::State<GitPanel> {
    let (mut panes, branches) = pane_grid::State::new(GitPanel::Branches);
    let (_, left) = panes
        .split(pane_grid::Axis::Vertical, branches, GitPanel::Commits)
        .unwrap();
    panes.resize(left, 0.18);
    panes
}

pub(crate) struct State {
    pub pane: selection::Pane,
    pub log_id: u64,
    pub git_panes: pane_grid::State<GitPanel>,
    pub history_loading: bool,
    pub history_error: Option<Failure>,
    pub history_scroll_y: f32,
    pub git_actions: git_actions::State,
    pub branch: Option<BranchKey>,
    pub branch_selection: branch_selection::State,
    pub branch_attention: Option<u64>,
    pub branch_attention_request: u64,
    pub filter: filter::State,
    pub query: String,
    pub selected_commit: Option<CommitKey>,
    pub files: log::Files,
    pub changed_files: Vec<ChangedFile>,
    pub collapsed_commit_folders: BTreeSet<String>,
    pub expanded_branch_folders: BTreeSet<String>,
    pub changes_loading: bool,
    pub changes_error: Option<Failure>,
    pub copied_commit: Option<String>,
    pub copy_request: u64,
    pub commit_request: u64,
}
impl Default for State {
    fn default() -> Self {
        Self {
            pane: Default::default(),
            log_id: 0,
            git_panes: git_panes(),
            history_loading: false,
            history_error: None,
            history_scroll_y: 0.,
            git_actions: git_actions::State::default(),
            branch: None,
            branch_selection: branch_selection::State::default(),
            branch_attention: None,
            branch_attention_request: 0,
            filter: Default::default(),
            query: String::new(),
            selected_commit: None,
            files: Default::default(),
            changed_files: Vec::new(),
            collapsed_commit_folders: BTreeSet::new(),
            expanded_branch_folders: BTreeSet::from(["false".to_owned()]),
            changes_loading: false,
            changes_error: None,
            copied_commit: None,
            copy_request: 0,
            commit_request: 0,
        }
    }
}

mod view;
impl State {
    pub(crate) fn filtering(&self) -> bool {
        !self.query.is_empty() || self.filter.user.is_some() || self.filter.date.is_some()
    }
    pub(crate) fn history_row_id(&self, index: usize) -> String {
        format!("commit:{}:{index}", self.log_id)
    }
    pub(crate) fn widget_id(&self, name: &'static str) -> iced::widget::Id {
        if self.log_id == 0 {
            iced::widget::Id::new(name)
        } else {
            iced::widget::Id::from(format!("{name}-{}", self.log_id))
        }
    }
}

pub(crate) use view::{Event, View, activity, log_tabs, overlay, patch_view, tools, view};
