use crate::app::{App, Message};
pub(crate) use crate::modules::git::selection::*;
use iced::{Task, keyboard};

impl App {
    pub(in crate::app) fn update_branch_selection(&mut self, event: Event) -> Task<Message> {
        let git = &mut self.modules.git;
        let pane = &mut git.pane;
        match event {
            Event::Settings(point) => pane.settings = point,
            Event::CollapsePane => git.toggle_branches(),
            Event::Group => pane.flat = !pane.flat,
            Event::Navigate(value) => {
                pane.settings = None;
                pane.navigate = value;
                pane.focused = None;
            }
            Event::Tags => {
                pane.settings = None;
                pane.hide_tags = !pane.hide_tags;
            }
            Event::Search(value) => {
                pane.folded_results.clear();
                pane.search = value;
            }
            Event::Expand(expand) => {
                if let Some(repos) = &self.repository {
                    git.expand_branches(repos, expand);
                }
            }
            Event::Favorite(key) => {
                if !pane.favorites.remove(&key) {
                    pane.favorites.insert(key);
                }
            }
            Event::Mine => {
                pane.folded_results.clear();
                pane.request += 1;
                if pane.mine.take().is_none()
                    && let Some(repos) = &self.repository
                {
                    let roots = repos
                        .repositories
                        .iter()
                        .map(|repo| repo.root.clone())
                        .collect();
                    let generation = self.generation;
                    let request = pane.request;
                    pane.mine = Some(Default::default());
                    return Task::perform(
                        crate::modules::git::transport::mine(roots),
                        move |keys| {
                            Message::BranchSelection(Event::Authors(generation, request, keys))
                        },
                    );
                }
            }
            Event::Authors(generation, request, keys)
                if self.generation == generation && request == pane.request =>
            {
                pane.mine = Some(keys)
            }
            Event::Modifiers(id, modifiers) if self.window_id == Some(id) => {
                self.modules.git.branch_selection.modifiers = modifiers
            }
            Event::Unfocused(id) if self.window_id == Some(id) => {
                self.modules.git.branch_selection.modifiers = keyboard::Modifiers::empty();
                self.modules.git.branch_selection.selected.clear();
                self.modules.git.git_actions.bulk.menu = None;
            }
            Event::Clear => {
                self.modules.git.branch_selection.selected.clear();
                self.modules.git.git_actions.bulk.menu = None;
            }
            _ if git.git_actions.pending
                || git.git_actions.has_dialog()
                || self.space_draft.is_some()
                || self.auth_dialog.is_some()
                || self.line_navigation.is_some() => {}
            Event::Tip(key) => {
                use crate::modules::git::actions::{
                    Message as Git,
                    history::{Action, Event as History, Target},
                };
                git.branch_selection.selected.clear();
                pane.focused = Some(key.clone());
                return self.update(Message::Git(Git::History(Box::new(History::Choose(
                    Target::Branch(key),
                    Action::Tip,
                )))));
            }
            Event::Toggle(target) => {
                if let Some(repo) = &self.repository {
                    let keys = target.keys(repo);
                    if self.modules.git.branch_selection.covers(&keys) {
                        for key in keys {
                            self.modules.git.branch_selection.selected.remove(&key);
                        }
                    } else {
                        self.modules.git.branch_selection.selected.extend(keys);
                    }
                    self.modules.git.git_actions.close_menu();
                    self.modules.git.git_actions.bulk.menu = None;
                }
            }
            Event::Menu(target, point) => {
                let matches = self.repository.as_ref().is_some_and(|repo| {
                    target
                        .keys(repo)
                        .iter()
                        .any(|key| self.modules.git.branch_selection.selected.contains(key))
                });
                self.modules.git.git_actions.close_menu();
                self.modules.git.git_actions.bulk.menu = matches.then_some(point);
                if !matches {
                    self.modules.git.branch_selection.selected.clear();
                }
            }
            _ => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
