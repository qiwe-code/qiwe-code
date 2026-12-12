//! Navigate and edit individual changes within a source comparison.

use super::{App, Document, Message, Preview, Side, syntax_for};
use crate::{
    app::editor,
    domain::{Failure, changes::Source, editor::hunks::line_bytes},
    i18n::Key,
    infrastructure::repository,
    ui::code::comparison::{Hunk, Options, SpacePolicy},
};
use iced::{
    Task,
    widget::text_editor::{Cursor, Position},
};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Step(bool),
    File(usize),
    Files(Option<iced::Point>),
    Folder(String),
    View(crate::domain::workspace::DiffView),
    Sync,
    Configure(Options),
    Configured(u64, Arc<Document>, Arc<Document>),
    Resolve(u64),
    Resolved(u64, Arc<String>, Result<Option<String>, Failure>),
    Restore(u64, [u8; 32], usize),
    Stage(u64, [u8; 32], usize),
    MarkResolved(u64),
    Staged(u64, u64, bool, Result<(), Failure>),
    Recompute(u64, u64),
    Compared(u64, Arc<String>, Arc<Document>),
}

impl Preview {
    pub(crate) fn side_offset(&self, side: Side) -> (f32, f32) {
        if side == Side::After
            && let Some(offset) = self.independent_after
        {
            return offset;
        }
        (self.diff_scroll_x, self.diff_scroll_y)
    }

    pub(crate) fn commit_index(&self) -> Option<usize> {
        let super::Source::Commit { file, .. } = self.source.as_ref()? else {
            return None;
        };
        self.commit_files
            .iter()
            .position(|item| item.path == file.path)
    }

    fn exact_hunks(&self) -> bool {
        self.diff_options.spaces == SpacePolicy::Exact
            && self
                .document
                .as_ref()
                .and_then(|d| d.comparison.as_ref())
                .is_some_and(|c| c.options == self.diff_options)
    }

    pub(in crate::app) fn select_hunk_at(
        &mut self,
        lane: crate::ui::code::selection::Lane,
        row: usize,
    ) {
        if let Some(comparison) = self
            .document
            .as_ref()
            .and_then(|document| document.comparison.as_ref())
            && let Some(index) = comparison.hunk_at(lane, row)
        {
            self.selected_hunk = Some(index);
        }
    }

    pub(crate) fn can_stage_hunk(&self) -> bool {
        self.working_comparison()
            && self.exact_hunks()
            && !self.loading
            && self.error.is_none()
            && !self.stage_pending
            && self.editor.as_ref().is_none_or(|buffer| {
                !buffer.protected()
                    && self
                        .document
                        .as_ref()
                        .is_some_and(|document| &document.text == buffer.document.text.as_ref())
            })
    }

    pub(crate) fn can_restore_hunk(&self) -> bool {
        self.can_edit_comparison()
            && self.exact_hunks()
            && !self.stage_pending
            && self.editor.as_ref().is_none_or(|buffer| {
                self.document
                    .as_ref()
                    .is_some_and(|document| &document.text == buffer.document.text.as_ref())
            })
    }

    fn change(&self, fingerprint: [u8; 32], index: usize) -> Option<(&Document, &Hunk)> {
        let document = self
            .document
            .as_deref()
            .filter(|doc| doc.fingerprint == fingerprint)?;
        let hunk = document.comparison.as_ref()?.hunks.get(index)?;
        Some((document, hunk))
    }
}

impl App {
    pub(in crate::app) fn open_commit_sibling(
        &mut self,
        root: std::path::PathBuf,
        commit: super::Commit,
        file: super::ChangedFile,
        files: Arc<[super::ChangedFile]>,
    ) -> Task<Message> {
        let path = root.join(&file.path);
        let task = self.open_source(super::Source::Commit {
            root,
            commit: Box::new(commit),
            file,
        });
        if self.preview().path.as_ref() == Some(&path) && self.preview().commit_comparison() {
            self.preview_mut().commit_files = files;
        }
        task
    }

    fn configure_diff(&mut self, options: Options) -> Task<Message> {
        let tab = self.preview_mut();
        let Some(doc) = tab.document.as_ref().filter(|_| !tab.loading) else {
            return Task::none();
        };
        let Some(comparison) = doc.comparison.as_ref() else {
            return Task::none();
        };
        tab.diff_options = options;
        if let Some(buffer) = &tab.editor
            && *buffer.document.text != doc.text
        {
            let (id, revision) = (tab.id, buffer.autosave);
            return self.recompute_comparison(id, revision);
        }
        if comparison.options == options {
            return Task::none();
        }
        let current = doc.clone();
        let id = tab.id;
        let extension = tab.path.as_deref().map(syntax_for).unwrap_or_default();
        let before = comparison.before_text.clone();
        let deleted = comparison.deleted;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let source = Source {
                        text: current.text.clone(),
                        previous: Some((*before).clone()),
                        deleted,
                        ..Default::default()
                    };
                    let next = Document::new(current.text.clone(), &extension)
                        .compare_with(source, &extension, true, options);
                    (current, Arc::new(next))
                })
                .await
                .ok()
            },
            move |result| {
                result.map(|(old, new)| Message::Comparison(Event::Configured(id, old, new)))
            },
        )
        .and_then(Task::done)
    }

    pub(in crate::app) fn update_comparison(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::File(index) => {
                let tab = self.preview_mut();
                tab.commit_menu = None;
                let Some(super::Source::Commit { root, commit, .. }) = &tab.source else {
                    return Task::none();
                };
                let Some(file) = tab.commit_files.get(index) else {
                    return Task::none();
                };
                let root = root.clone();
                let commit = (**commit).clone();
                let file = file.clone();
                let files = tab.commit_files.clone();
                self.open_commit_sibling(root, commit, file, files)
            }
            Event::Files(point) => {
                self.preview_mut().commit_menu = point;
                Task::none()
            }
            Event::Folder(path) => {
                let folders = &mut self.preview_mut().commit_folders;
                if !folders.remove(&path) {
                    folders.insert(path);
                }
                Task::none()
            }
            Event::View(mode) => {
                if mode == self.workspace.preferences.diff_view {
                    return Task::none();
                }
                self.toggle_diff_view(self.preview().id)
            }
            Event::Sync => {
                let tab = self.preview_mut();
                if tab.independent_after.take().is_none() {
                    tab.independent_after = Some((tab.diff_scroll_x, tab.diff_scroll_y));
                }
                let id = tab.id;
                Task::batch([
                    self.scroll_working_comparison(id),
                    self.restore_preview_scroll(),
                ])
            }
            Event::Configure(options) => self.configure_diff(options),
            Event::Configured(id, old, new) => {
                let collapse = self.workspace.preferences.collapse_unchanged;
                if let Some(tab) = self.preview_for_request(id)
                    && tab
                        .document
                        .as_ref()
                        .is_some_and(|doc| Arc::ptr_eq(doc, &old))
                    && new
                        .comparison
                        .as_ref()
                        .is_some_and(|c| c.options == tab.diff_options)
                {
                    tab.selection = Default::default();
                    tab.selected_hunk = None;
                    tab.folding.collapsed = collapse;
                    tab.folding.refresh(&new);
                    tab.document = Some(new);
                    if self.preview().id == id {
                        return Task::batch([
                            self.scroll_working_comparison(id),
                            self.restore_preview_scroll(),
                        ]);
                    }
                }
                Task::none()
            }
            Event::Resolve(id) => self.resolve_conflicts(id),
            Event::Resolved(id, snapshot, result) => {
                let tab = self.preview();
                if tab.id != id
                    || !self.has_git_conflict()
                    || !tab.can_edit_comparison()
                    || self.editor.pending.is_some()
                    || !tab
                        .editor
                        .as_ref()
                        .is_some_and(|b| Arc::ptr_eq(&snapshot, &b.document.text))
                {
                    return Task::none();
                }
                match result {
                    Ok(Some(text)) if text.len() > crate::domain::editor::LIMIT => {
                        self.notifications.error(Key::EditorTooLarge, None)
                    }
                    Ok(Some(text)) => {
                        let key = if text.lines().any(|line| line.starts_with("<<<<<<<")) {
                            Key::DiffPartial
                        } else {
                            Key::DiffResolved
                        };
                        let task = self.update_editor(editor::Event::Replace(id, text));
                        if self
                            .preview()
                            .editor
                            .as_ref()
                            .is_some_and(|buffer| !Arc::ptr_eq(&snapshot, &buffer.document.text))
                        {
                            self.notifications.success(key, None);
                        }
                        return task;
                    }
                    Ok(None) | Err(_) => self.notifications.error(Key::DiffManual, None),
                }
                Task::none()
            }
            Event::Step(next) => self.step_change(next),
            Event::Restore(id, fingerprint, index) => self.restore_change(id, fingerprint, index),
            Event::Stage(id, fingerprint, index) => self.stage_change(id, fingerprint, index),
            Event::MarkResolved(id) => {
                let tab = self.preview();
                if id != tab.id
                    || !self.has_git_conflict()
                    || !tab.can_edit_comparison()
                    || tab.stage_pending
                    || !self.module_enabled(crate::modules::ModuleId::Git)
                {
                    return Task::none();
                }
                let (Some((directory, path)), Some(buffer)) = (
                    tab.working_paths(),
                    tab.editor
                        .as_ref()
                        .filter(|b| !b.protected() && b.error.is_none()),
                ) else {
                    return Task::none();
                };
                let stage = repository::mark_resolved(
                    directory.to_owned(),
                    path.to_owned(),
                    buffer.document.text.clone(),
                );
                self.preview_mut().stage_pending = true;
                let generation = self.generation;
                Task::perform(stage, move |result| {
                    Message::Comparison(Event::Staged(generation, id, true, result))
                })
            }
            Event::Staged(generation, id, resolution, result) => {
                if let Some(tab) = self.preview_for_request(id) {
                    tab.stage_pending = false;
                } else if let Some(tab) = self
                    .tabs
                    .stash
                    .iter_mut()
                    .flat_map(|(_, project)| project.files.iter_mut())
                    .find(|tab| tab.id == id)
                {
                    tab.stage_pending = false;
                }
                if generation != self.generation {
                    return Task::none();
                }
                match result {
                    Ok(()) => {
                        self.notifications.success(
                            if resolution {
                                Key::GitMarkedResolved
                            } else {
                                Key::DiffStaged
                            },
                            None,
                        );
                        self.refresh_changes_after_file_operation()
                    }
                    Err(_) => {
                        self.notifications.error(
                            if resolution {
                                Key::GitResolveFailed
                            } else {
                                Key::DiffStageFailed
                            },
                            None,
                        );
                        Task::none()
                    }
                }
            }
            Event::Recompute(id, revision) => self.recompute_comparison(id, revision),
            Event::Compared(id, text, document) => {
                if let Some(tab) = self.preview_for_request(id)
                    && document
                        .comparison
                        .as_ref()
                        .is_some_and(|c| c.options == tab.diff_options)
                    && tab
                        .editor
                        .as_ref()
                        .is_some_and(|buffer| Arc::ptr_eq(&buffer.document.text, &text))
                    && tab
                        .document
                        .as_ref()
                        .and_then(|doc| doc.comparison.as_ref())
                        .zip(document.comparison.as_ref())
                        .is_some_and(|(current, next)| {
                            Arc::ptr_eq(&current.before_text, &next.before_text)
                                || current.before_text == next.before_text
                        })
                {
                    tab.folding.refresh(&document);
                    tab.selected_hunk = tab.selected_hunk.filter(|index| {
                        document
                            .comparison
                            .as_ref()
                            .is_some_and(|comparison| *index < comparison.hunks.len())
                    });
                    tab.document = Some(document);
                    return self.scroll_working_comparison(id);
                }
                Task::none()
            }
        }
    }

    fn step_change(&mut self, next: bool) -> Task<Message> {
        let tab = self.preview();
        let Some(comparison) = tab
            .document
            .as_ref()
            .and_then(|document| document.comparison.as_ref())
        else {
            return Task::none();
        };
        let count = comparison.hunks.len();
        if count == 0 {
            return Task::none();
        }
        let index = match tab.selected_hunk.filter(|index| *index < count) {
            Some(index) => (index + if next { 1 } else { count - 1 }) % count,
            None if next => 0,
            None => count - 1,
        };
        let hunk = &comparison.hunks[index];
        let new = hunk.source_lines(Side::After);
        let (side, row) = if new.is_empty() {
            (Side::Before, hunk.source_lines(Side::Before).start)
        } else {
            (Side::After, new.start)
        };
        let editable = self.is_editable_comparison();
        let context = if editable { 0 } else { 3 };
        if !self.reveal_source_location(row + 1, context, Some((side, 0))) {
            return Task::none();
        }
        let tab = self.preview_mut();
        tab.selected_hunk = Some(index);
        if let Some(buffer) = tab.editor.as_mut().filter(|_| editable) {
            let line = new.start.min(buffer.content.line_count().saturating_sub(1));
            buffer.content.reveal_cursor_at_top(Cursor {
                position: Position { line, column: 0 },
                selection: None,
            });
        }
        Task::batch([self.restore_preview_scroll(), self.focus_active_editor()])
    }

    pub(crate) fn has_git_conflict(&self) -> bool {
        let tab = self.preview();
        tab.working_comparison()
            && tab.path.as_ref().is_some_and(|path| {
                self.changes.status.status(path, false)
                    == Some(crate::domain::changes::FileStatus::Conflict)
            })
    }

    fn resolve_conflicts(&self, id: u64) -> Task<Message> {
        let tab = self.preview();
        if tab.id != id
            || !self.has_git_conflict()
            || !tab.can_edit_comparison()
            || tab.stage_pending
        {
            return Task::none();
        }
        let (Some((directory, path)), Some(buffer)) = (tab.working_paths(), &tab.editor) else {
            return Task::none();
        };
        let versions = repository::conflict_versions(directory.to_owned(), path.to_owned());
        let text = buffer.document.text.clone();
        Task::perform(
            async move {
                let snapshot = text.clone();
                let result = match versions.await {
                    Ok(stages) => tokio::task::spawn_blocking(move || {
                        crate::domain::editor::conflicts::resolve(&text, &stages)
                    })
                    .await
                    .map_err(|_| Failure::Read),
                    Err(error) => Err(error),
                };
                Event::Resolved(id, snapshot, result)
            },
            Message::Comparison,
        )
    }

    fn restore_change(&mut self, id: u64, fingerprint: [u8; 32], index: usize) -> Task<Message> {
        let tab = self.preview();
        if tab.id != id || !tab.can_restore_hunk() {
            return Task::none();
        }
        let Some((document, hunk)) = tab.change(fingerprint, index) else {
            return Task::none();
        };
        let Some(comparison) = document.comparison.as_ref() else {
            return Task::none();
        };
        let before = &comparison.before_text;
        let Some(old) = line_bytes(before, hunk.source_lines(Side::Before)) else {
            return Task::none();
        };
        let Some(new) = line_bytes(&document.text, hunk.source_lines(Side::After)) else {
            return Task::none();
        };
        let mut text = document.text.clone();
        text.replace_range(new, &before[old]);
        if text.len() > crate::domain::editor::LIMIT {
            self.notifications.error(Key::EditorTooLarge, None);
            return Task::none();
        }
        self.update_editor(editor::Event::Replace(id, text))
    }

    fn stage_change(&mut self, id: u64, fingerprint: [u8; 32], index: usize) -> Task<Message> {
        let tab = self.preview();
        if tab.id != id
            || !tab.can_stage_hunk()
            || !self.module_enabled(crate::modules::ModuleId::Git)
        {
            return Task::none();
        }
        let Some((document, hunk)) = tab.change(fingerprint, index) else {
            return Task::none();
        };
        let Some(comparison) = document.comparison.as_ref() else {
            return Task::none();
        };
        let Some((directory, path)) = tab.working_paths() else {
            return Task::none();
        };
        let change = repository::StageChange {
            directory: directory.to_owned(),
            path: path.to_owned(),
            before: comparison.before_text.clone(),
            working: (!comparison.deleted).then(|| document.text.clone()),
            old: hunk.source_lines(Side::Before),
            new: hunk.source_lines(Side::After),
        };
        self.preview_mut().stage_pending = true;
        let generation = self.generation;
        Task::perform(repository::stage_change(change), move |result| {
            Message::Comparison(Event::Staged(generation, id, false, result))
        })
    }

    fn recompute_comparison(&mut self, id: u64, revision: u64) -> Task<Message> {
        let Some(tab) = self
            .preview_for_request(id)
            .filter(|tab| tab.working_comparison())
        else {
            return Task::none();
        };
        let Some(buffer) = tab
            .editor
            .as_ref()
            .filter(|buffer| buffer.autosave == revision)
        else {
            return Task::none();
        };
        let Some(document) = tab
            .document
            .as_ref()
            .filter(|doc| &doc.text != buffer.document.text.as_ref())
        else {
            return Task::none();
        };
        let Some(comparison) = document.comparison.as_ref() else {
            return Task::none();
        };
        let options = tab.diff_options;
        let before = comparison.before_text.clone();
        let text = buffer.document.text.clone();
        let extension = tab.path.as_deref().map(syntax_for).unwrap_or_default();
        Task::perform(
            async move {
                let snapshot = text.clone();
                tokio::task::spawn_blocking(move || {
                    let document = Document::new(snapshot.as_str().to_owned(), &extension);
                    let source = Source {
                        text: snapshot.as_str().to_owned(),
                        previous: Some(before.as_str().to_owned()),
                        ..Source::default()
                    };
                    let document = document.compare_with(source, &extension, true, options);
                    (text, Arc::new(document))
                })
                .await
                .ok()
            },
            move |result| {
                result.map(|(text, document)| {
                    Message::Comparison(Event::Compared(id, text, document))
                })
            },
        )
        .and_then(Task::done)
    }
}
