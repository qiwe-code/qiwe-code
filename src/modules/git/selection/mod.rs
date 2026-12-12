//! Select branch identities independently from the history filter.

use crate::domain::repository::{
    ReferenceKind,
    project::{BranchKey, RepositorySet},
};
use iced::{Point, keyboard, window};
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Default)]
pub(crate) struct State {
    pub selected: BTreeSet<BranchKey>,
    pub modifiers: keyboard::Modifiers,
}

#[derive(Debug, Clone)]
pub(crate) enum Target {
    Branch(BranchKey),
    Group {
        root: PathBuf,
        kind: Option<ReferenceKind>,
        prefix: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Modifiers(window::Id, keyboard::Modifiers),
    Unfocused(window::Id),
    Toggle(Target),
    Menu(Target, Point),
    Clear,
    Tip(BranchKey),
    CollapsePane,
    Search(String),
    Expand(bool),
    Group,
    Favorite(BranchKey),
    Settings(Option<Point>),
    Navigate(bool),
    Tags,
    Mine,
    Authors(u64, u64, BTreeSet<BranchKey>),
}

impl Target {
    pub(crate) fn keys(&self, repositories: &RepositorySet) -> Vec<BranchKey> {
        let root = match self {
            Self::Branch(key) => &key.root,
            Self::Group { root, .. } => root,
        };
        let Some(repo) = repositories.get(root) else {
            return Vec::new();
        };
        repo.branches
            .iter()
            .filter(|branch| {
                branch.kind != ReferenceKind::Tag
                    && match self {
                        Self::Branch(key) => key.reference == branch.reference,
                        Self::Group { kind, prefix, .. } => {
                            kind.is_none_or(|kind| branch.kind == kind)
                                && prefix.as_ref().is_none_or(|prefix| {
                                    !branch.current && branch.name.starts_with(prefix)
                                })
                        }
                    }
            })
            .map(|branch| BranchKey {
                root: root.clone(),
                reference: branch.reference.clone(),
            })
            .collect()
    }
}

impl State {
    pub(crate) fn command(&self) -> bool {
        self.modifiers.contains(keyboard::Modifiers::COMMAND)
    }

    pub(crate) fn covers(&self, keys: &[BranchKey]) -> bool {
        !keys.is_empty() && keys.iter().all(|key| self.selected.contains(key))
    }

    pub(crate) fn prune(&mut self, repositories: &RepositorySet) {
        self.selected.retain(|key| {
            repositories.get(&key.root).is_some_and(|repo| {
                repo.branches.iter().any(|branch| {
                    branch.reference == key.reference && branch.kind != ReferenceKind::Tag
                })
            })
        });
    }
}

#[derive(Default)]
pub(crate) struct Pane {
    pub hidden_ratio: Option<f32>,
    pub search: String,
    pub folded_results: BTreeSet<String>,
    pub flat: bool,
    pub hide_tags: bool,
    pub navigate: bool,
    pub settings: Option<Point>,
    pub favorites: BTreeSet<BranchKey>,
    pub focused: Option<BranchKey>,
    pub mine: Option<BTreeSet<BranchKey>>,
    pub request: u64,
}

impl Pane {
    pub(crate) fn filtering(&self) -> bool {
        !self.search.trim().is_empty() || self.mine.is_some()
    }
}

impl super::State {
    pub(crate) fn folder_toggles(&mut self) -> &mut BTreeSet<String> {
        if self.pane.filtering() {
            &mut self.pane.folded_results
        } else {
            &mut self.expanded_branch_folders
        }
    }
    pub(crate) fn toggle_branches(&mut self) {
        use super::GitPanel;
        use iced::widget::pane_grid::{Axis, Edge, Node};
        let grid = &mut self.git_panes;
        if let Some(ratio) = self.pane.hidden_ratio {
            let commits = grid
                .iter()
                .find_map(|(id, p)| matches!(p, GitPanel::Commits).then_some(*id));
            if let Some((pane, _)) =
                commits.and_then(|id| grid.split(Axis::Vertical, id, GitPanel::Branches))
            {
                grid.move_to_edge(pane, Edge::Left);
                if let Node::Split { id, .. } = grid.layout() {
                    grid.resize(*id, ratio);
                }
                self.pane.hidden_ratio = None;
            }
        } else {
            let branch = grid
                .iter()
                .find_map(|(id, p)| matches!(p, GitPanel::Branches).then_some(*id));
            if let (Some(id), Node::Split { ratio, .. }) = (branch, grid.layout()) {
                self.pane.hidden_ratio = Some(*ratio);
                grid.close(id);
            }
        }
    }

    pub(crate) fn expand_branches(&mut self, repos: &RepositorySet, expand: bool) {
        let filtering = self.pane.filtering();
        let groups = self.folder_toggles();
        groups.clear();
        if filtering == expand {
            return;
        }
        for repo in &repos.repositories {
            let multiple = repos.repositories.len() > 1;
            if multiple {
                groups.insert(format!("repo:{}", repo.root.display()));
            }
            for branch in &repo.branches {
                let kind = match branch.kind {
                    ReferenceKind::Local => "false",
                    ReferenceKind::Remote => "true",
                    ReferenceKind::Tag => "tags",
                };
                let mut group = if multiple {
                    format!("{}:{kind}", repo.root.display())
                } else {
                    kind.to_owned()
                };
                groups.insert(group.clone());
                if let Some((path, _)) = branch.name.rsplit_once('/') {
                    for folder in path.split('/') {
                        group.push('/');
                        group.push_str(folder);
                        groups.insert(group.clone());
                    }
                }
            }
        }
    }
}
