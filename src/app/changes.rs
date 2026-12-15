//! Refresh Git decorations without interrupting navigation or source scrolling.

use super::{App, Message};
use crate::{
    domain::{Failure, changes::Worktree},
    infrastructure::repository,
    ui::code::{Document, syntax_for},
};
use iced::{Subscription, Task};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc, time::Duration};

#[derive(Default)]
pub(crate) struct State {
    pub status: Arc<Worktree>,
    pub commit: super::commit::State,
    pub error: Option<Failure>,
    pub loaded: bool,
    pub operations_open: bool,
    pending: bool,
    disabled: bool,
    request: u64,
    pub(super) preview_pending: Option<u64>,
    pub(super) baseline: Arc<tokio::sync::Mutex<repository::BaselineCache>>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Operations(bool),
    Review(PathBuf),
    Resume(PathBuf, bool),
    Refresh,
    RefreshManually,
    Loaded(u64, u64, Result<Arc<Worktree>, Failure>),
    PreviewLoaded(u64, u64, Result<Option<Box<Document>>, Failure>),
}

pub(crate) fn conflict_id(path: &std::path::Path) -> String {
    format!("git-conflict-{path:?}")
}

fn idle_status(
    (generation, request, root): (u64, u64, PathBuf),
    interval: Duration,
) -> impl iced::futures::Stream<Item = Message> {
    iced::futures::stream::unfold((root, None), move |(root, previous)| async move {
        loop {
            tokio::time::sleep(interval).await;
            let result = repository::working_status(root.clone()).await.map(Arc::new);
            if previous.as_ref() != Some(&result) {
                let message = Message::Worktree(Event::Loaded(generation, request, result.clone()));
                return Some((message, (root, Some(result))));
            }
        }
    })
}

impl App {
    fn focus_operations(&self) -> Task<Message> {
        use iced::advanced::widget::{
            operate,
            operation::{self, focusable},
        };
        if !self.operations_visible() {
            return Task::none();
        }
        let first = self
            .changes
            .status
            .conflicts
            .first()
            .map_or_else(|| "git-activity-close".to_owned(), |path| conflict_id(path));
        let controls = operation::scope("git-activity-dialog".into(), focusable::count());
        operate(controls).then(move |count| {
            if count.total > 0 && count.focused.is_none() {
                crate::ui::focus::focus_and_reveal(first.clone())
            } else {
                Task::none()
            }
        })
    }

    pub(crate) fn operations_visible(&self) -> bool {
        self.changes.operations_open
            && self.module_enabled(crate::modules::ModuleId::Git)
            && self.navigation != super::Navigation::Settings
            && self.editor.pending.is_none()
            && self.files.operations.draft.is_none()
            && self.auth_dialog.is_none()
            && self.line_navigation.is_none()
            && self.search_everywhere.dialog.is_none()
            && self.text_search.project.is_none()
            && self.space_draft.is_none()
            && self.project_add.is_none()
            && !self.modules.git.git_actions.has_dialog()
            && !self.modules.docker.has_dialog()
            && !self.modules.deployment.has_dialog()
            && !self.update_prompt_visible()
    }

    pub(super) fn toggle_worktree_folder(&mut self, repository: Option<PathBuf>, path: String) {
        let prefix = repository
            .as_ref()
            .map(|root| format!("repo:{}:", root.display()))
            .unwrap_or_default();
        let key = format!("{prefix}{path}");
        if self.collapsed_worktree_folders.remove(&key) {
            return;
        }
        self.collapsed_worktree_folders.insert(key);
        let Some(root) = repository.as_ref().or_else(|| self.workspace.directory()) else {
            return;
        };
        let descendant_prefix = format!("{path}/");
        for file in self
            .changes
            .status
            .files
            .keys()
            .chain(self.changes.status.ignored.iter())
        {
            if repository.is_some()
                && self
                    .changes
                    .status
                    .roots
                    .iter()
                    .filter(|candidate| file.starts_with(candidate))
                    .max_by_key(|candidate| candidate.components().count())
                    != Some(root)
            {
                continue;
            }
            let Ok(relative) = file.strip_prefix(root) else {
                continue;
            };
            for folder in relative
                .ancestors()
                .skip(1)
                .filter(|folder| !folder.as_os_str().is_empty())
            {
                let folder = folder
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                if path.is_empty() || folder == path || folder.starts_with(&descendant_prefix) {
                    self.collapsed_worktree_folders
                        .insert(format!("{prefix}{folder}"));
                }
            }
        }
    }

    pub(super) fn change_subscription(&self) -> Subscription<Message> {
        let Some(root) = self.workspace.directory() else {
            return Subscription::none();
        };
        if !self.module_enabled(crate::modules::ModuleId::Git)
            || !self.loaded
            || self.changes.disabled
        {
            return Subscription::none();
        }
        if self.preview().working_paths().is_some()
            && self
                .preview()
                .document
                .as_ref()
                .is_none_or(|doc| doc.page.is_none())
        {
            return iced::time::every(Duration::from_secs(3))
                .map(|_| Message::Worktree(Event::Refresh));
        }
        if self.changes.pending {
            return Subscription::none();
        }
        Subscription::run_with(
            (self.generation, self.changes.request, root.clone()),
            |key| idle_status(key.clone(), Duration::from_secs(3)),
        )
    }

    pub(super) fn refresh_changes_after_file_operation(&mut self) -> Task<Message> {
        self.changes.pending = false;
        self.changes.preview_pending = None;
        self.refresh_changes()
    }

    pub(super) fn refresh_changes(&mut self) -> Task<Message> {
        if !self.module_enabled(crate::modules::ModuleId::Git) {
            return Task::none();
        }
        if self.changes.pending {
            return Task::none();
        }
        let Some(root) = self.workspace.directory().cloned() else {
            return Task::none();
        };
        self.changes.pending = true;
        self.changes.request += 1;
        let (generation, request) = (self.generation, self.changes.request);
        Task::perform(repository::working_status(root), move |result| {
            Message::Worktree(Event::Loaded(generation, request, result.map(Arc::new)))
        })
    }

    pub(super) fn update_changes(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Operations(open) => {
                self.changes.operations_open = open && self.changes.status.has_activity();
                self.repository_menu = None;
                if open {
                    return Task::batch([self.focus_operations(), self.refresh_changes()]);
                }
                if self.changes.status.has_activity() {
                    return crate::ui::focus::focus_and_reveal("git-activity-trigger");
                }
            }
            Event::Review(path)
                if self.operations_visible() && self.changes.status.conflicts.contains(&path) =>
            {
                self.changes.operations_open = false;
                return self.update(Message::OpenWorkingChange(path));
            }
            Event::Resume(root, abort)
                if self.operations_visible() && !self.modules.git.git_actions.pending =>
            {
                use crate::modules::git::actions::{
                    Message as Git,
                    history::{Action, Event as History, Target},
                };
                let Some(op) = self.changes.status.operations.get(&root) else {
                    return Task::none();
                };
                if op.head.is_empty() || op.kind.command().is_none() || (!abort && op.blocked) {
                    return Task::none();
                }
                let target = Target::Commit(crate::domain::repository::project::CommitKey {
                    root,
                    id: op.head.clone(),
                });
                self.changes.operations_open = false;
                return self.update(Message::Git(Git::History(Box::new(History::Choose(
                    target,
                    if abort {
                        Action::Abort
                    } else {
                        Action::Continue
                    },
                )))));
            }
            Event::Refresh => return self.refresh_changes(),
            Event::RefreshManually => {
                self.changes.disabled = false;
                return self.refresh_changes();
            }
            Event::Loaded(generation, request, result)
                if generation == self.generation && request == self.changes.request =>
            {
                self.changes.pending = false;
                self.changes.loaded = true;
                self.changes.error = result.as_ref().err().copied();
                let was_visible = self.operations_visible();
                match result {
                    Ok(status) => {
                        if let Some(root) = self.workspace.directory().cloned() {
                            self.remember_project_changes(root, &status);
                        }
                        if !self.changes.commit.pending {
                            self.changes
                                .commit
                                .selected
                                .retain(|path| status.files.contains_key(path));
                        }
                        let previous = std::mem::replace(&mut self.changes.status, status);
                        let current = &self.changes.status;
                        let changed = previous.operations != current.operations;
                        if !current.has_activity() {
                            self.changes.operations_open = false;
                        } else if !current.conflicts.is_empty()
                            && (changed || !current.conflicts.is_subset(&previous.conflicts))
                        {
                            self.changes.operations_open = true;
                        }
                        let focus = if !current.has_activity() && was_visible {
                            self.focus_active_editor()
                        } else if changed || previous.conflicts != current.conflicts {
                            self.focus_operations()
                        } else {
                            Task::none()
                        };
                        let history = if changed && !self.loading {
                            self.load_repository_with_scroll_reset(false)
                        } else {
                            Task::none()
                        };
                        let mut folders = BTreeSet::new();
                        for path in previous
                            .files
                            .keys()
                            .chain(self.changes.status.files.keys())
                        {
                            if previous.files.get(path) != self.changes.status.files.get(path) {
                                let original = self
                                    .changes
                                    .status
                                    .files
                                    .get(path)
                                    .or_else(|| previous.files.get(path))
                                    .and_then(|change| change.original.as_ref());
                                for path in std::iter::once(path).chain(original) {
                                    folders.extend(
                                        path.ancestors()
                                            .skip(1)
                                            .filter(|parent| self.tree.contains_key(*parent))
                                            .map(std::path::Path::to_owned),
                                    );
                                }
                            }
                        }
                        let refresh =
                            Task::batch(folders.into_iter().map(|path| self.refresh_folder(path)));
                        return Task::batch([
                            focus,
                            history,
                            refresh,
                            self.refresh_preview(),
                            self.refresh_editor_marks(),
                        ]);
                    }
                    Err(error @ (Failure::NotRepository | Failure::MissingTool)) => {
                        if error == Failure::NotRepository
                            && let Some(root) = self.workspace.directory().cloned()
                        {
                            self.remember_project_changes(root, &Worktree::default());
                        }
                        self.changes.operations_open = false;
                        self.changes.status = Arc::default();
                        self.changes.disabled = true;
                        if was_visible {
                            return self.focus_active_editor();
                        }
                    }
                    Err(_) => {}
                }
            }
            Event::PreviewLoaded(generation, request, result) if generation == self.generation => {
                if self.changes.preview_pending == Some(request) {
                    self.changes.preview_pending = None;
                }
                match result {
                    Ok(Some(document)) => return self.finish_preview(request, Ok(*document)),
                    Err(Failure::TooLarge) => return self.reload_large_preview(request),
                    result => {
                        if let Some(preview) = self.preview_for_request(request) {
                            preview.error = result.err();
                        }
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn refresh_preview(&mut self) -> Task<Message> {
        if !self.module_enabled(crate::modules::ModuleId::Git) {
            return Task::none();
        }
        if self
            .preview()
            .editor
            .as_ref()
            .is_some_and(super::editor::Buffer::protected)
            || self.preview().loading
            || self
                .preview()
                .document
                .as_ref()
                .is_some_and(|document| document.page.is_some())
            || self.preview().revision.is_some()
            || self.changes.preview_pending.is_some()
        {
            return Task::none();
        }
        let preview = self.preview();
        let (Some((root, path)), Some(document)) =
            (preview.working_paths(), preview.document.as_ref())
        else {
            return Task::none();
        };
        let (generation, request) = (self.generation, self.preview().id);
        let fingerprint = document.fingerprint;
        let (root, path) = (root.to_owned(), path.to_owned());
        let compare = preview.working_comparison();
        self.changes.preview_pending = Some(request);
        let snapshot = if compare {
            repository::working_snapshot(&self.changes.status, &path)
        } else {
            None
        };
        let baseline = Arc::clone(&self.changes.baseline);
        Task::perform(
            async move {
                let extension = syntax_for(&path);
                let source = if !compare {
                    crate::domain::changes::Source {
                        text: crate::infrastructure::workspace::read(root, path).await?,
                        ..Default::default()
                    }
                } else if let Some(snapshot) = snapshot {
                    repository::working_file_cached(root, path, snapshot, baseline).await?
                } else {
                    repository::working_file(root, path).await?
                };
                if Document::fingerprint(&source) == fingerprint {
                    return Ok(None);
                }
                tokio::task::spawn_blocking(move || {
                    if !compare && source.text.len() <= crate::domain::editor::LIMIT {
                        Document::plain(source.text)
                    } else {
                        Document::from_source(source, &extension)
                    }
                })
                .await
                .map(Some)
                .map_err(|_| Failure::Read)
            },
            move |result| {
                Message::Worktree(Event::PreviewLoaded(
                    generation,
                    request,
                    result.map(|document| document.map(Box::new)),
                ))
            },
        )
    }
}

#[cfg(test)]
mod tests;

impl State {
    pub(crate) fn suspend(&mut self) {
        let request = self.request + 1;
        *self = Self {
            request,
            ..Self::default()
        };
    }
}
