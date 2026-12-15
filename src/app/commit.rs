//! Manage the working tree selection and commit form independently of the history viewer.
use super::{App, Message, git_actions};
use crate::{
    domain::{
        changes::{FileStatus, Worktree},
        repository::project::BranchKey,
        workspace::FilePanel,
    },
    i18n::Key,
    modules::git::transport::commit::{self, Draft, Problem},
};
use iced::{
    Task,
    widget::{operation, text_editor},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub(crate) const INPUT: &str = "commit-message";

#[derive(Default)]
pub(crate) struct State {
    focus_requested: bool,
    pub selected: BTreeSet<PathBuf>,
    pub flat: bool,
    pub combined: bool,
    pub ignored: bool,
    pub popup: Option<(Panel, iced::Point)>,
    pub content: text_editor::Content,
    pub author: String,
    pub sign: bool,
    pub check: bool,
    pub amend: Option<(PathBuf, String, String)>,
    pub history: Vec<(String, String)>,
    pub pending: bool,
    pub notice: Option<Key>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Panel {
    Group,
    Settings,
    Rollback,
    History,
}

impl Panel {
    pub(crate) fn trigger(self) -> &'static str {
        match self {
            Self::Group => "commit-group-trigger",
            Self::Settings => "commit-settings-trigger",
            Self::Rollback => "commit-rollback-trigger",
            Self::History => "commit-history-trigger",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Group => "commit-group",
            Self::Settings => "commit-options",
            Self::Rollback => "commit-rollback",
            Self::History => "commit-history",
        }
    }
}

impl State {
    pub(crate) fn showing(&self, panel: Panel) -> bool {
        self.popup.is_some_and(|(open, _)| open == panel)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    Open,
    Toggle(PathBuf),
    Folder(std::sync::Arc<[PathBuf]>),
    All,
    Expand(bool),
    Directories,
    Repositories,
    Ignored,
    Panel(Panel),
    Show(Panel, iced::Point),
    Close,
    Edit(text_editor::Action),
    Author(String),
    Sign,
    Check,
    Amend,
    Loaded(u64, PathBuf, bool, Result<Vec<(String, String)>, Problem>),
    Use(usize),
    Submit(bool),
    Restore,
    Done(u64, PathBuf, bool, bool, Result<(), Problem>),
}
pub(crate) fn owner<'a>(status: &'a Worktree, path: &Path) -> Option<&'a PathBuf> {
    status
        .roots
        .iter()
        .filter(|r| path.starts_with(r))
        .max_by_key(|r| r.components().count())
}

impl App {
    pub(crate) fn commit_root(&self) -> Option<PathBuf> {
        let form = &self.changes.commit;
        let status = &self.changes.status;
        form.selected
            .first()
            .and_then(|p| owner(status, p))
            .or_else(|| form.amend.as_ref().map(|a| &a.0))
            .or_else(|| self.repository.as_ref().map(|r| &r.active_root))
            .or(status.roots.first())
            .cloned()
    }

    fn commit_paths(&self, root: &Path, restore: bool) -> Result<Vec<PathBuf>, Key> {
        let status = &self.changes.status;
        let mut paths = Vec::new();
        for path in &self.changes.commit.selected {
            let change = status.files.get(path).ok_or(Key::CommitChanged)?;
            if owner(status, path).map(PathBuf::as_path) != Some(root) {
                return Err(Key::CommitOneRepo);
            }
            if matches!(change.status, FileStatus::Ignored | FileStatus::Conflict)
                || (restore && change.original.is_some())
                || (restore && !matches!(change.status, FileStatus::Modified | FileStatus::Deleted))
            {
                return Err(Key::CommitUnsafe);
            }
            paths.push(path.clone());
            if change.status == FileStatus::Renamed
                && let Some(old) = &change.original
            {
                paths.push(old.clone());
            }
        }
        if self.tabs.files.iter().any(|tab| {
            tab.path.as_ref().is_some_and(|p| paths.contains(p))
                && tab
                    .editor
                    .as_ref()
                    .is_some_and(super::editor::Buffer::protected)
        }) {
            return Err(Key::CommitSave);
        }
        Ok(paths)
    }

    /// A panel switch displays the outgoing tree until the first slide finishes.
    pub(super) fn focus_commit_when_visible(&mut self, task: Task<Message>) -> Task<Message> {
        if !self.changes.commit.focus_requested {
            return task;
        }
        if !self.file_panel_visible
            || self.file_panel != FilePanel::Changes
            || self.navigation == super::Navigation::Settings
            || self.changes.commit.popup.is_some()
            || self.search_everywhere.dialog.is_some()
            || self.editor.pending.is_some()
            || self.text_search.project.is_some()
            || self.line_navigation.is_some()
            || self.auth_dialog.is_some()
            || self.project_add.is_some()
            || self.space_draft.is_some()
            || self.notifications.open
            || self.update_prompt_visible()
            || self.modules.git.git_actions.has_dialog()
        {
            self.changes.commit.focus_requested = false;
            return task;
        }
        if self.file_panel_slide().0 != FilePanel::Changes {
            return task;
        }
        self.changes.commit.focus_requested = false;
        Task::batch([task, operation::focus(INPUT)])
    }

    pub(super) fn update_commit(&mut self, event: Event) -> Task<Message> {
        let generation = self.generation;
        let root = self.commit_root();
        let status = &self.changes.status;
        let form = &mut self.changes.commit;
        if matches!(event, Event::Close) {
            if let Some((panel, _)) = form.popup.take() {
                return operation::focus(panel.trigger());
            }
            return Task::none();
        }
        if form.pending && !matches!(event, Event::Done(..) | Event::Loaded(..)) {
            return Task::none();
        }
        form.notice = None;
        match event {
            Event::Open => {
                self.file_panel_visible = true;
                self.file_panel = FilePanel::Changes;
                form.popup = None;
                form.focus_requested = true;
            }
            Event::Toggle(path) => {
                if form.showing(Panel::Rollback) {
                    form.popup = None;
                }
                if !form.selected.remove(&path) && status.files.contains_key(&path) {
                    if root.as_ref() != owner(status, &path)
                        && (!form.selected.is_empty() || form.amend.is_some())
                    {
                        form.notice = Some(Key::CommitOneRepo);
                    } else {
                        form.selected.insert(path);
                    }
                }
            }
            Event::Folder(paths) => {
                form.popup = None;
                let Some(first) = paths.first() else {
                    return Task::none();
                };
                let target = owner(status, first);
                if paths.iter().any(|path| {
                    !status.files.get(path).is_some_and(|change| {
                        !matches!(change.status, FileStatus::Ignored | FileStatus::Conflict)
                    })
                }) {
                    form.notice = Some(Key::CommitChanged);
                } else if (target != root.as_ref()
                    && (!form.selected.is_empty() || form.amend.is_some()))
                    || paths.iter().any(|path| owner(status, path) != target)
                {
                    form.notice = Some(Key::CommitOneRepo);
                } else if paths.iter().all(|path| form.selected.contains(path)) {
                    for path in paths.iter() {
                        form.selected.remove(path);
                    }
                } else {
                    form.selected.extend(paths.iter().cloned());
                }
            }
            Event::All => {
                form.popup = None;
                if form.selected.is_empty() {
                    form.selected.extend(
                        status
                            .files
                            .iter()
                            .filter(|(p, c)| {
                                owner(status, p) == root.as_ref()
                                    && !matches!(
                                        c.status,
                                        FileStatus::Conflict | FileStatus::Ignored
                                    )
                            })
                            .map(|(p, _)| p.clone()),
                    );
                } else {
                    form.selected.clear()
                }
            }
            Event::Expand(expand) => {
                self.collapsed_worktree_folders.clear();
                if !expand {
                    let grouped = !form.combined
                        && (status.roots.len() > 1
                            || status
                                .roots
                                .first()
                                .is_some_and(|r| Some(r) != self.workspace.directory()));
                    if grouped {
                        for root in status.roots.clone() {
                            self.toggle_worktree_folder(Some(root), String::new());
                        }
                    } else {
                        self.toggle_worktree_folder(None, String::new());
                        self.collapsed_worktree_folders.remove("");
                    }
                }
            }
            Event::Directories => form.flat = !form.flat,
            Event::Repositories => form.combined = !form.combined,
            Event::Ignored => form.ignored = !form.ignored,
            Event::Close => {}
            Event::Panel(panel) if form.showing(panel) => form.popup = None,
            Event::Panel(panel) => {
                return iced::widget::selector::find(iced::widget::Id::new(panel.id())).map(
                    move |item| {
                        let Some(bounds) = item.and_then(|i| i.visible_bounds()) else {
                            return Message::Commit(Event::Close);
                        };
                        Message::Commit(Event::Show(
                            panel,
                            iced::Point::new(bounds.x, bounds.y + bounds.height + 4.),
                        ))
                    },
                );
            }
            Event::Show(panel, _)
                if !self.file_panel_visible
                    || self.file_panel != FilePanel::Changes
                    || form.showing(panel) =>
            {
                form.popup = None
            }
            Event::Amend if form.amend.is_some() => {
                if let Some((_, _, before)) = form.amend.take() {
                    form.content = text_editor::Content::with_text(&before);
                }
            }
            Event::Amend | Event::Show(Panel::History, _) => {
                let Some(root) = root else {
                    form.notice = Some(Key::CommitOneRepo);
                    return Task::none();
                };
                let amend = matches!(event, Event::Amend);
                form.pending = true;
                form.popup = if let Event::Show(panel, point) = event {
                    Some((panel, point))
                } else {
                    None
                };
                return Task::perform(
                    async move {
                        let result = commit::history(&root).await;
                        (root, result)
                    },
                    move |(root, result)| {
                        Message::Commit(Event::Loaded(generation, root, amend, result))
                    },
                );
            }
            Event::Loaded(id, root, amend, result) if id == generation => {
                form.pending = false;
                if let Ok(history) = result
                    && let Some((hash, message)) = history.first()
                {
                    if amend {
                        let old = form.content.text();
                        if old.trim().is_empty() {
                            form.content = text_editor::Content::with_text(message);
                        }
                        form.amend = Some((root, hash.clone(), old));
                        return operation::focus(INPUT);
                    }
                    form.history = history;
                } else {
                    form.popup = None;
                    form.notice = Some(Key::CommitNoHistory)
                }
            }
            Event::Show(panel, point) => {
                form.popup = Some((panel, point));
                if panel == Panel::Settings {
                    return operation::focus("commit-author");
                }
            }
            Event::Use(index) => {
                if let Some((_, message)) = form.history.get(index) {
                    form.content = text_editor::Content::with_text(message);
                }
                form.popup = None;
                return operation::focus(INPUT);
            }
            Event::Edit(action) => form.content.perform(action),
            Event::Author(author) => form.author = author,
            Event::Sign => form.sign = !form.sign,
            Event::Check => form.check = !form.check,
            Event::Submit(_) | Event::Restore => {
                let restore = matches!(event, Event::Restore);
                let push = matches!(event, Event::Submit(true));
                if (restore && !form.showing(Panel::Rollback))
                    || (!restore && form.popup.is_some())
                    || self.modules.git.git_actions.pending
                    || self.modules.git.git_actions.has_dialog()
                {
                    return Task::none();
                }
                let Some(root) = root else {
                    form.notice = Some(Key::CommitOneRepo);
                    return Task::none();
                };
                if form.selected.is_empty() && (restore || form.amend.is_none()) {
                    form.notice = Some(Key::CommitSelect);
                    return Task::none();
                }
                if !restore && form.content.text().trim().is_empty() {
                    form.notice = Some(Key::CommitEmpty);
                    return Task::none();
                }
                if form.amend.as_ref().is_some_and(|a| a.0 != root) {
                    form.notice = Some(Key::CommitOneRepo);
                    return Task::none();
                }
                let paths = match self.commit_paths(&root, restore) {
                    Ok(paths) => paths,
                    Err(key) => {
                        self.changes.commit.notice = Some(key);
                        return Task::none();
                    }
                };
                let form = &mut self.changes.commit;
                let draft = (!restore).then(|| Draft {
                    message: form.content.text(),
                    author: form.author.clone(),
                    sign: form.sign,
                    check: form.check,
                    amend: form.amend.as_ref().map(|a| a.1.clone()),
                });
                form.pending = true;
                form.popup = None;
                return Task::perform(
                    async move {
                        let result = commit::apply(&root, &paths, draft).await;
                        (root, result)
                    },
                    move |(root, result)| {
                        Message::Commit(Event::Done(generation, root, push, restore, result))
                    },
                );
            }
            Event::Done(id, root, push, restore, result) if id == generation => {
                form.pending = false;
                if let Err(problem) = result {
                    form.notice = Some(match problem {
                        Problem::Failed => Key::CommitFailed,
                        Problem::Changed => Key::CommitChanged,
                        Problem::Unsafe => Key::CommitUnsafe,
                        Problem::Whitespace => Key::CommitWhitespace,
                    });
                    return self.refresh_changes_after_file_operation();
                }
                form.selected.clear();
                if !restore {
                    form.amend = None;
                    form.content = text_editor::Content::new();
                }
                form.notice = Some(if restore {
                    Key::CommitRestored
                } else {
                    Key::CommitSuccess
                });
                let mut tasks = Vec::new();
                if push {
                    if let Some(branch) = self
                        .repository
                        .as_ref()
                        .and_then(|r| r.get(&root))
                        .and_then(|r| r.branches.iter().find(|b| b.current))
                    {
                        let key = BranchKey {
                            root,
                            reference: branch.reference.clone(),
                        };
                        tasks.push(self.update(Message::Git(git_actions::Message::Choose(
                            git_actions::Action::Push,
                            key,
                        ))));
                    } else {
                        form.notice = Some(Key::CommitNoPush)
                    }
                }
                tasks.extend([
                    self.load_repository(),
                    self.refresh_changes_after_file_operation(),
                    self.refresh_preview(),
                ]);
                return Task::batch(tasks);
            }
            _ => {}
        }
        Task::none()
    }
}
