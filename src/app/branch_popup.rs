//! Keep header browsing separate from the history filter and the working tree.
use super::{App, Message, git_actions};
use crate::domain::{
    repository::project::{BranchKey, RepositorySet},
    workspace::BranchOptions,
};
use iced::{
    Point, Task,
    widget::{Id, operation, selector},
};
use std::{collections::BTreeSet, path::PathBuf};

pub(crate) const INPUT: &str = "header-branch-query";
pub(crate) const LIST: &str = "header-branch-list";

#[derive(Default)]
pub(crate) struct State {
    pub root: Option<PathBuf>,
    pub query: String,
    pub settings: Option<Point>,
    pub limit: usize,
    pub collapsed: BTreeSet<String>,
    pub recent: Vec<BranchKey>,
}

impl State {
    pub(super) fn observe(&mut self, repos: &RepositorySet) {
        for repo in &repos.repositories {
            if let Some(current) = repo.branches.iter().find(|b| b.current) {
                let key = BranchKey {
                    root: repo.root.clone(),
                    reference: current.reference.clone(),
                };
                self.recent.retain(|old| old != &key);
                self.recent.insert(0, key);
            }
        }
        self.recent.truncate(64);
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Open(PathBuf, Point),
    Query(String),
    Toggle(String),
    Settings(Option<Point>),
    More,
    Options(BranchOptions),
    Actions(BranchKey, String),
    Anchor(BranchKey, Option<iced::Rectangle>),
    Changes,
}

impl App {
    pub(super) fn update_branch_popup(&mut self, event: Event) -> Task<Message> {
        if self.modules.git.git_actions.has_dialog() {
            return Task::none();
        }
        if let Event::Open(root, point) = event {
            let Some(set) = &self.repository else {
                return Task::none();
            };
            if set.get(&root).is_none() {
                return Task::none();
            }
            self.tabs.menu = None;
            self.header_projects = None;
            self.space_menu = None;
            self.project_menu = None;
            self.files.menu = None;
            self.modules.git.git_actions.close_menu();
            self.modules.git.git_actions.bulk.menu = None;
            self.modules.git.branch_selection.selected.clear();
            self.repository_menu = Some(point);
            self.branch_popup.observe(set);
            self.branch_popup.root = Some(root);
            self.branch_popup.query.clear();
            self.branch_popup.limit = 100;
            self.branch_popup.settings = None;
            self.branch_popup.collapsed = BTreeSet::from(["remote".to_owned(), "tags".to_owned()]);
            return operation::focus(INPUT);
        }
        let Some(root) = self.branch_popup.root.as_ref().filter(|root| {
            self.repository_menu.is_some()
                && self
                    .repository
                    .as_ref()
                    .is_some_and(|set| set.get(root).is_some())
        }) else {
            return Task::none();
        };
        match event {
            Event::Query(query) => {
                self.branch_popup.query = query;
                self.branch_popup.limit = 100;
                self.branch_popup.settings = None;
                return operation::scroll_to(LIST, operation::AbsoluteOffset { x: 0., y: 0. });
            }
            Event::Toggle(group) => {
                if !self.branch_popup.collapsed.remove(&group) {
                    self.branch_popup.collapsed.insert(group);
                }
            }
            Event::More => self.branch_popup.limit += 100,
            Event::Settings(point) => {
                self.branch_popup.settings = point;
                if point.is_none() {
                    return operation::focus(INPUT);
                }
            }
            Event::Options(options) => {
                self.workspace.preferences.branch_popup = options;
                return self.save();
            }
            Event::Actions(key, id) if &key.root == root => {
                return selector::find(Id::from(id)).map(move |item| {
                    Message::BranchPopup(Event::Anchor(
                        key.clone(),
                        item.and_then(|i| i.visible_bounds()),
                    ))
                });
            }
            Event::Anchor(key, Some(bounds)) if &key.root == root => {
                return self.update(Message::Git(git_actions::Message::Menu(
                    key,
                    Point::new(bounds.x + bounds.width + 4., bounds.y),
                )));
            }
            Event::Changes => {
                self.repository_menu = None;
                return self.update(Message::Commit(super::commit::Event::Open));
            }
            _ => {}
        }
        Task::none()
    }
}
