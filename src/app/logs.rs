//! Independent read state for panel logs, editor logs and file histories.
use super::{App, Message, Navigation};
use crate::{
    domain::{
        Failure,
        repository::{ChangedFile, project::RepositorySet},
    },
    i18n::{FluentArgs, Key},
    infrastructure::repository::{self, FileRevision},
    modules::git::{self, log::Action},
};
use iced::{Point, Task, widget::operation};
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[derive(Default)]
pub(crate) struct State {
    pub active: u64,
    serial: usize,
    pub labels: Vec<(u64, String)>,
    pub extra: BTreeMap<u64, Log>,
    pub menu: Option<Point>,
    pub tools: Option<(u64, Point, usize)>,
    pub options: Option<(u64, Point)>,
    pub revert: Option<(PathBuf, crate::domain::repository::Commit, String)>,
    pub popup: Option<(Popup, Point)>,
}

#[derive(Default)]
pub(crate) struct Log {
    pub git: git::State,
    pub repo: Option<RepositorySet>,
    pub loading: bool,
    pub error: Option<Failure>,
    request: u64,
    pub file: Option<FileLog>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Popup {
    Branches,
    Options,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum OptionKey {
    Author,
    Date,
    Hash,
    Signature,
    Time,
    Details,
    Preview,
    Below,
    Affected,
}
#[derive(Default)]
pub(crate) struct FileLog {
    pub root: PathBuf,
    pub path: String,
    pub reference: String,
    pub rows: Vec<FileRevision>,
    pub query: String,
    matches: Option<Vec<usize>>,
    pub offset: f32,
    pub selected: Option<usize>,
    pub options: std::collections::BTreeSet<OptionKey>,
    pub files: Vec<ChangedFile>,
    pub patch: String,
    pub busy: bool,
    pub error: Option<Failure>,
    request: u64,
}
#[derive(Clone, Debug)]
pub(crate) enum Event {
    Popup(Option<(Popup, Point)>),
    Toggle(OptionKey),
    Refresh,
    Branch(String),
    Loaded(u64, u64, Result<Vec<FileRevision>, Failure>),
    Select(usize),
    Scroll(f32),
    Search(String),
    Focus(usize, f32),
    Preview(u64, u64, Result<(Vec<ChangedFile>, String), Failure>),
    Diff(Option<usize>),
}

impl FileLog {
    fn filter_rows(&mut self) {
        let query = self.query.trim().to_lowercase();
        self.matches = (!query.is_empty()).then(|| {
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(index, row)| {
                    let c = &row.commit;
                    [
                        &c.subject,
                        &c.author,
                        &c.date,
                        &c.id,
                        &row.committed,
                        &row.path,
                    ]
                    .iter()
                    .any(|value| value.to_lowercase().contains(&query))
                    .then_some(index)
                })
                .collect()
        });
    }

    pub(crate) fn result_count(&self) -> usize {
        self.matches.as_ref().map_or(self.rows.len(), Vec::len)
    }

    pub(crate) fn result_index(&self, position: usize) -> Option<usize> {
        if let Some(matches) = &self.matches {
            matches.get(position).copied()
        } else {
            (position < self.rows.len()).then_some(position)
        }
    }

    pub(crate) fn row_id(id: u64, index: usize) -> String {
        format!("file-revision-{id}-{index}")
    }
}

impl App {
    pub(crate) fn history_target(&self) -> Option<(PathBuf, String)> {
        let path = self
            .files
            .selected_path
            .as_ref()
            .or(self.preview().path.as_ref())?;
        if path
            .parent()
            .and_then(|p| self.tree.get(p))
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|entry| entry.path == *path && entry.directory)
            })
        {
            return None;
        }
        let root = self
            .repository
            .as_ref()?
            .repositories
            .iter()
            .map(|r| &r.root)
            .filter(|root| path.starts_with(root))
            .max_by_key(|r| r.components().count())?;
        let relative = path.strip_prefix(root).ok()?.to_str()?;
        if relative.is_empty() {
            return None;
        }
        Some((
            root.clone(),
            relative.replace(std::path::MAIN_SEPARATOR, "/"),
        ))
    }
    pub(super) fn update_log(&mut self, action: Action) -> Task<Message> {
        if matches!(action, Action::History)
            && (self.navigation == Navigation::Settings
                || !self.panel_available(crate::modules::ModuleId::Git)
                || self.history_target().is_none()
                || self.logs.revert.is_some()
                || self.modules.git.git_actions.has_dialog())
        {
            return Task::none();
        }
        if let Action::Panel(id, event @ (Panel::Metadata(..) | Panel::Patch(..))) = action {
            return self.files_panel(id, event);
        }
        self.logs.tools = None;
        self.logs.options = None;
        self.logs.menu = None;
        self.logs.popup = None;
        match action {
            Action::Tools(id, p, n) => self.logs.tools = Some((id, p, n)),
            Action::Tool(id, event) => {
                let msg = super::modules::git_event(*event);
                return if id == 0 {
                    self.update(msg)
                } else {
                    self.update_log_event(id, msg)
                };
            }
            Action::Panel(id, event) => return self.files_panel(id, event),
            Action::CancelRevert => self.logs.revert = None,
            Action::ApplyRevert => return self.revert_file(),
            Action::Reverted(generation, request, ok) => {
                let actions = &mut self.modules.git.git_actions;
                if generation == self.generation && actions.request == request {
                    actions.pending = false;
                    if ok {
                        self.notifications.success(Key::GitFileReverted, None);
                        return self.load_directory();
                    }
                    self.notifications.error(Key::GitFileConflict, None);
                }
            }
            Action::Menu(point) => self.logs.menu = point,
            Action::Select(id) => {
                if id == 0 || self.logs.labels.iter().any(|(key, _)| *key == id) {
                    self.logs.active = id;
                    if let Some(file) = self.logs.extra.get(&id).and_then(|log| log.file.as_ref()) {
                        return operation::scroll_to(
                            "file-history-list",
                            operation::AbsoluteOffset {
                                x: 0.,
                                y: file.offset,
                            },
                        );
                    }
                    let state = self
                        .logs
                        .extra
                        .get(&id)
                        .map_or(&self.modules.git, |log| &log.git);
                    return operation::scroll_to(
                        state.widget_id("commit-history"),
                        operation::AbsoluteOffset {
                            x: 0.,
                            y: state.history_scroll_y,
                        },
                    );
                }
            }
            Action::Close(id) => {
                if let Some(index) = self.logs.labels.iter().position(|(k, _)| *k == id) {
                    self.logs.labels.remove(index);
                    self.logs.extra.remove(&id);
                    if id == self.logs.active {
                        let previous = self.logs.labels[..index].last().map_or(0, |(key, _)| *key);
                        return self.update_log(Action::Select(previous));
                    }
                }
            }
            Action::New | Action::Editor | Action::History | Action::HistoryAt(..) => {
                self.file_request += 1;
                let id = self.file_request;
                let mut log = Log::default();
                log.git.log_id = id;
                let history = matches!(action, Action::History | Action::HistoryAt(..));
                let editor = matches!(action, Action::Editor);
                if editor && !self.add_log_preview(id) {
                    return Task::none();
                }
                let label = if history {
                    let (root, path, reference) =
                        if let Action::HistoryAt(root, path, reference) = action {
                            (root, path, reference)
                        } else {
                            let Some((root, path)) = self.history_target() else {
                                return Task::none();
                            };
                            (root, path, "HEAD".into())
                        };
                    let mut args = FluentArgs::new();
                    args.set("file", path.rsplit('/').next().unwrap_or_default());
                    let title = self.i18n.format(Key::GitHistoryTitle, &args);
                    log.file = Some(FileLog {
                        root,
                        path,
                        reference,
                        options: [OptionKey::Author, OptionKey::Date, OptionKey::Preview].into(),
                        ..Default::default()
                    });
                    title
                } else {
                    let current = self
                        .logs
                        .extra
                        .get(&self.logs.active)
                        .filter(|l| l.file.is_none());
                    let state = current.map_or(&self.modules.git, |l| &l.git);
                    log.git.branch = state.branch.clone();
                    log.git.expanded_branch_folders = state.expanded_branch_folders.clone();
                    log.repo = current.map_or(&self.repository, |l| &l.repo).clone();
                    if !editor {
                        self.logs.serial += 1;
                    }
                    format!("{} {}", self.i18n.text(Key::Log), self.logs.serial + 1)
                };
                let reload = log.repo.is_none();
                self.logs.extra.insert(id, log);
                let mut tasks = Vec::new();
                if editor {
                    self.navigation = Navigation::Files;
                    tasks.push(self.select_tab(id));
                } else {
                    self.logs.labels.push((id, label));
                    tasks.push(self.update_log(Action::Select(id)));
                    tasks.push(operation::snap_to(
                        "git-log-tabs",
                        operation::RelativeOffset {
                            x: Some(1.),
                            y: None,
                        },
                    ));
                }
                if history {
                    let git = crate::modules::ModuleId::Git;
                    if !self.module_open(git) {
                        tasks.push(self.update(Message::TogglePanel(super::Panel::Module(git))));
                    }
                    self.focused_panel = super::Panel::Module(git);
                    tasks.push(self.update_file_history(Event::Refresh));
                    tasks.push(operation::focus("file-history-search"));
                } else if reload {
                    tasks.push(self.update_log_event(id, Message::Refresh));
                }
                return Task::batch(tasks);
            }
        }
        Task::none()
    }

    // Reuse the primary log's read handlers. Every asynchronous reply carries its owning tab ID.
    pub(super) fn update_log_event(&mut self, id: u64, msg: Message) -> Task<Message> {
        if !self.logs.extra.contains_key(&id) {
            return Task::none();
        }
        use git::actions::{
            Message as Git,
            history::{Action as Read, Event as History},
        };
        match msg {
            Message::Git(Git::History(ref event))
                if matches!(
                    event.as_ref(),
                    History::Choose(_, Read::Tip)
                        | History::Inspected(_, _, Read::Tip, _)
                        | History::Finished(..)
                        | History::CommitLoaded(..)
                ) => {}
            Message::Module(super::modules::Event::Git(event)) => {
                return self.update_log_event(id, super::modules::git_event(event));
            }
            Message::Log(action) => return self.update_log(action),
            Message::Git(_) | Message::Explain(..) | Message::CopyCommitId(_) => {
                return self.update(msg);
            }
            Message::ResizeGit(_)
            | Message::LogFilter(_)
            | Message::Search(_)
            | Message::ToggleBranchFolder(_)
            | Message::BranchSelection(_)
            | Message::AllRepositories
            | Message::SelectBranch(_)
            | Message::SelectCommit(_)
            | Message::ToggleCommitFolder(_)
            | Message::ChangesLoaded(..)
            | Message::HistoryLoaded(..)
            | Message::FocusHistory { .. }
            | Message::HistoryScrolled { .. }
            | Message::LoadMoreHistory
            | Message::RepositoryLoaded(..)
            | Message::Refresh
            | Message::OpenCommitFile(_) => {}
            _ => return self.update(msg),
        }
        let mut log = self.logs.extra.remove(&id).unwrap();
        let exchange = |app: &mut App, log: &mut Log| {
            std::mem::swap(&mut app.modules.git, &mut log.git);
            std::mem::swap(&mut app.repository, &mut log.repo);
            std::mem::swap(&mut app.repo_request, &mut log.request);
            std::mem::swap(&mut app.loading, &mut log.loading);
            std::mem::swap(&mut app.repository_error, &mut log.error);
        };
        exchange(self, &mut log);
        let task = match msg {
            Message::Refresh => {
                self.close_commit_files();
                self.load_repository()
            }
            Message::RepositoryLoaded(_, request, result) => {
                if request == self.repo_request {
                    self.loading = false;
                    match result {
                        Ok(repo) => {
                            self.repository = Some(repo);
                            self.repository_error = None;
                        }
                        Err(error) => self.repository_error = Some(error),
                    }
                }
                let more = if self.modules.git.filtering() && self.repository_error.is_none() {
                    self.load_more_history()
                } else {
                    Task::none()
                };
                Task::batch([more, self.refresh_highlights()])
            }
            other => self.update(other),
        };
        exchange(self, &mut log);
        if self.logs.labels.iter().any(|(key, _)| *key == id)
            || self.tabs.files.iter().any(|p| p.git_log && p.id == id)
        {
            self.logs.extra.insert(id, log);
        }
        task.map(move |event| match event {
            Message::RepositoryLoaded(..)
            | Message::HistoryLoaded(..)
            | Message::ChangesLoaded(..)
            | Message::Git(Git::History(_))
            | Message::LogFilter(..)
            | Message::BranchSelection(..) => Message::LogEvent(id, Box::new(event)),
            other => other,
        })
    }

    pub(super) fn update_file_history(&mut self, event: Event) -> Task<Message> {
        if !matches!(event, Event::Loaded(..) | Event::Preview(..)) {
            self.logs.popup = None;
        }
        let id = match &event {
            Event::Loaded(id, ..) | Event::Preview(id, ..) => *id,
            _ => self.logs.active,
        };
        let Some(file) = self
            .logs
            .extra
            .get_mut(&id)
            .and_then(|log| log.file.as_mut())
        else {
            return Task::none();
        };
        match event {
            Event::Popup(point) => self.logs.popup = point,
            Event::Toggle(option) => {
                if !file.options.remove(&option) {
                    file.options.insert(option);
                    if option == OptionKey::Signature
                        && file.rows.first().is_none_or(|row| row.signature.is_empty())
                    {
                        return self.update_file_history(Event::Refresh);
                    }
                }
            }
            Event::Refresh | Event::Branch(_) => {
                if let Event::Branch(branch) = event {
                    file.reference = branch;
                }
                file.offset = 0.;
                file.rows.clear();
                file.matches = None;
                file.selected = None;
                file.patch.clear();
                file.files.clear();
                file.busy = true;
                file.error = None;
                file.request += 1;
                let request = file.request;
                let reset = operation::scroll_to(
                    "file-history-list",
                    operation::AbsoluteOffset { x: 0., y: 0. },
                );
                return Task::batch([
                    reset,
                    Task::perform(
                        repository::file_history(
                            file.root.clone(),
                            file.path.clone(),
                            file.reference.clone(),
                            file.options.contains(&OptionKey::Signature),
                        ),
                        move |result| Message::FileHistory(Event::Loaded(id, request, result)),
                    ),
                ]);
            }
            Event::Loaded(_, request, result) if request == file.request => {
                file.busy = false;
                match result {
                    Ok(rows) => {
                        file.rows = rows;
                        file.filter_rows();
                        if let Some(index) = file.result_index(0) {
                            return Self::load_file_patch(id, file, index);
                        }
                    }
                    Err(e) => file.error = Some(e),
                }
            }
            Event::Search(query) => {
                file.query = query;
                file.filter_rows();
                file.offset = 0.;
                return operation::scroll_to(
                    "file-history-list",
                    operation::AbsoluteOffset { x: 0., y: 0. },
                );
            }
            Event::Focus(index, offset) if index < file.rows.len() => {
                file.offset = offset;
                return Task::batch([
                    operation::scroll_to(
                        "file-history-list",
                        operation::AbsoluteOffset { x: 0., y: offset },
                    ),
                    operation::focus(FileLog::row_id(id, index)),
                ]);
            }
            Event::Scroll(y) => file.offset = y,
            Event::Select(index) => return Self::load_file_patch(id, file, index),
            Event::Preview(_, request, result) if request == file.request => {
                file.busy = false;
                match result {
                    Ok((files, patch)) => {
                        file.files = files;
                        file.patch = patch;
                    }
                    Err(e) => file.error = Some(e),
                }
            }
            Event::Diff(index) => {
                let Some(row) = file.selected.and_then(|i| file.rows.get(i)) else {
                    return Task::none();
                };
                let Some(change) = index.map_or_else(
                    || file.files.iter().find(|c| c.path == row.path),
                    |i| file.files.get(i),
                ) else {
                    return Task::none();
                };
                let args = (
                    file.root.clone(),
                    row.commit.clone(),
                    change.clone(),
                    Arc::from(file.files.clone()),
                );
                self.navigation = Navigation::Files;
                return self.open_commit_sibling(args.0, args.1, args.2, args.3);
            }
            _ => {}
        }
        Task::none()
    }

    fn load_file_patch(id: u64, file: &mut FileLog, index: usize) -> Task<Message> {
        let Some(row) = file.rows.get(index).cloned() else {
            return Task::none();
        };
        file.selected = Some(index);
        file.files.clear();
        file.patch.clear();
        file.busy = true;
        file.error = None;
        file.request += 1;
        let request = file.request;
        let root = file.root.clone();
        Task::perform(
            async move {
                tokio::try_join!(
                    repository::changed_files(root.clone(), row.commit.clone()),
                    repository::file_patch(root, row)
                )
            },
            move |result| Message::FileHistory(Event::Preview(id, request, result)),
        )
    }
}

use git::log::Panel;
impl App {
    fn files_panel(&mut self, id: u64, event: Panel) -> Task<Message> {
        let state = if id == 0 {
            &mut self.modules.git
        } else if let Some(log) = self.logs.extra.get_mut(&id) {
            &mut log.git
        } else {
            return Task::none();
        };
        let files = &mut state.files;
        match event {
            Panel::Menu(p) => self.logs.options = Some((id, p)),
            Panel::Group => files.flat = !files.flat,
            Panel::Details => files.hide_details = !files.hide_details,
            Panel::Preview => {
                files.preview = !files.preview;
                return Self::load_commit_patch(self.generation, state);
            }
            Panel::Select(index) => {
                files.selected = Some(index);
                return Self::load_commit_patch(self.generation, state);
            }
            Panel::Expand(expand) => {
                state.collapsed_commit_folders.clear();
                if !expand {
                    for file in &state.changed_files {
                        for (i, _) in file.path.match_indices('/').take(32) {
                            state
                                .collapsed_commit_folders
                                .insert(file.path[..i].to_owned());
                        }
                    }
                }
            }
            Panel::History | Panel::Revert => {
                let (Some(key), Some(commit), Some(file)) = (
                    &state.selected_commit,
                    &files.commit,
                    files.selected.and_then(|i| state.changed_files.get(i)),
                ) else {
                    return Task::none();
                };
                let target = (key.root.clone(), commit.clone(), file.path.clone());
                if matches!(event, Panel::History) {
                    return self.update_log(Action::HistoryAt(target.0, target.2, target.1.id));
                }
                self.logs.revert = Some(target);
            }
            Panel::Metadata(g, r, email, branches) => {
                if g == self.generation && r == state.commit_request {
                    files.email = email;
                    files.branches = branches;
                }
            }
            Panel::Patch(g, r, index, result) => {
                if g == self.generation
                    && r == state.commit_request
                    && files.selected == Some(index)
                    && files.preview
                {
                    files.patch = result.unwrap_or_else(|_| self.i18n.text(Key::HistoryLoadFailed));
                }
            }
        }
        Task::none()
    }
    pub(super) fn load_commit_patch(g: u64, state: &mut git::State) -> Task<Message> {
        let files = &mut state.files;
        files.patch.clear();
        let (true, Some(key), Some(commit), Some(index)) = (
            files.preview,
            &state.selected_commit,
            &files.commit,
            files.selected,
        ) else {
            return Task::none();
        };
        let Some(file) = state.changed_files.get(index) else {
            return Task::none();
        };
        let (id, r) = (state.log_id, state.commit_request);
        Task::perform(
            repository::commit_patch(
                key.root.clone(),
                commit.clone(),
                file.path.clone(),
                file.original.clone(),
            ),
            move |result| Message::Log(Action::Panel(id, Panel::Patch(g, r, index, result))),
        )
    }
    fn revert_file(&mut self) -> Task<Message> {
        let Some((root, commit, path)) = self.logs.revert.take() else {
            return Task::none();
        };
        let actions = &mut self.modules.git.git_actions;
        let local = root.join(&path);
        if actions.pending
            || self
                .tabs
                .files
                .iter()
                .filter_map(|tab| tab.editor.as_ref())
                .any(|b| {
                    b.protected()
                        && matches!(&b.target,super::editor::Target::Local(p) if p==&local)
                })
        {
            self.notifications.error(Key::GitFileConflict, None);
            return Task::none();
        }
        actions.pending = true;
        actions.request += 1;
        let (g, r) = (self.generation, actions.request);
        Task::perform(
            git::transport::revert_file(root, commit, path),
            move |result| Message::Log(Action::Reverted(g, r, result.is_ok())),
        )
    }
}
