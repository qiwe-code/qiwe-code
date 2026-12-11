//! Navigate and edit individual changes within a source comparison.

use super::{App, Document, Message, Preview, Side, syntax_for};
use crate::{
    app::editor,
    domain::{Failure, changes::Source, editor::hunks::line_bytes},
    i18n::Key,
    infrastructure::repository,
    ui::code::comparison::Hunk,
};
use iced::{
    Task,
    widget::text_editor::{Cursor, Position},
};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Step(bool),
    Restore(u64, [u8; 32], usize),
    Stage(u64, [u8; 32], usize),
    Staged(u64, u64, Result<(), Failure>),
    Recompute(u64, u64),
    Compared(u64, Arc<String>, Arc<Document>),
}

impl Preview {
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
    pub(in crate::app) fn update_comparison(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Step(next) => self.step_change(next),
            Event::Restore(id, fingerprint, index) => self.restore_change(id, fingerprint, index),
            Event::Stage(id, fingerprint, index) => self.stage_change(id, fingerprint, index),
            Event::Staged(generation, id, result) => {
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
                        self.notifications.success(Key::DiffStaged, None);
                        self.refresh_changes_after_file_operation()
                    }
                    Err(_) => {
                        self.notifications.error(Key::DiffStageFailed, None);
                        Task::none()
                    }
                }
            }
            Event::Recompute(id, revision) => self.recompute_comparison(id, revision),
            Event::Compared(id, text, document) => {
                if let Some(tab) = self.preview_for_request(id)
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
            Message::Comparison(Event::Staged(generation, id, result))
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
                    let document = document.with_explicit_comparison(source, &extension);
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
