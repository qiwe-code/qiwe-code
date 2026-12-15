//! Keep successful code jumps in a bounded history for the active project.

use super::{Event, Target, definition::Definition};
use crate::{
    app::{App, Message},
    domain::{Failure, language::Position, workspace::MarkdownViewMode},
    ui::code::comparison::Side,
};
use iced::{Task, widget::text_editor};
use std::path::PathBuf;

#[cfg(test)]
mod tests;

#[derive(Clone)]
struct Location {
    path: PathBuf,
    position: Position,
    view: Option<Viewport>,
}

#[derive(Clone, Copy, PartialEq)]
enum Viewport {
    Declaration,
    Editor(usize),
    Preview(f32, f32),
    Comparison { tab: u64, side: Side },
    Revision { tab: u64 },
}

#[derive(Clone, Copy)]
enum Move {
    Jump,
    Back,
    Forward,
}

pub(super) struct Pending {
    generation: u64,
    tab: u64,
    origin: Option<Location>,
    target: Location,
    movement: Move,
    page_request: Option<u64>,
}

#[derive(Default)]
pub(super) struct History {
    generation: u64,
    back: Vec<Location>,
    forward: Vec<Location>,
}

impl History {
    fn record(&mut self, pending: Pending) {
        if self.generation != pending.generation {
            *self = History {
                generation: pending.generation,
                ..Default::default()
            };
        }
        let stack = match pending.movement {
            Move::Jump => {
                self.forward.clear();
                &mut self.back
            }
            Move::Back => {
                self.back.pop();
                &mut self.forward
            }
            Move::Forward => {
                self.forward.pop();
                &mut self.back
            }
        };
        if let Some(origin) = pending.origin
            && (origin.path != pending.target.path
                || origin.position != pending.target.position
                || (matches!(
                    origin.view,
                    Some(Viewport::Comparison { .. } | Viewport::Revision { .. })
                ) || matches!(
                    pending.target.view,
                    Some(Viewport::Comparison { .. } | Viewport::Revision { .. })
                )) && origin.view != pending.target.view)
        {
            if stack.len() >= 128 {
                stack.remove(0);
            }
            stack.push(origin);
        }
    }
}

impl App {
    fn is_file_preview(&self) -> bool {
        let preview = self.preview();
        preview.image.is_some()
            || preview.error == Some(Failure::Binary)
            || (self.markdown_view_mode() == Some(MarkdownViewMode::Preview)
                && preview
                    .document
                    .as_ref()
                    .is_some_and(|doc| doc.page.is_none()))
    }

    pub(super) fn editor_caret_position(&self) -> Option<Position> {
        let buffer = self.editor_buffer()?;
        let cursor = buffer.content.cursor().position;
        let line = buffer.content.line(cursor.line)?;
        Some(Position {
            line: cursor.line.try_into().ok()?,
            character: line
                .text
                .get(..cursor.column)?
                .encode_utf16()
                .count()
                .try_into()
                .ok()?,
        })
    }

    fn current_location(&self) -> Option<Location> {
        let Some(buffer) = self.editor_buffer() else {
            let preview = self.preview();
            if preview.commit_comparison() {
                let document = preview.document.as_ref()?;
                if document.comparison.is_none() {
                    return Some(Location {
                        path: preview.path.clone()?,
                        position: preview.selection.source_caret(document)?,
                        view: Some(Viewport::Revision { tab: preview.id }),
                    });
                }
                let (side, caret) = preview.selection.comparison_caret(document)?;
                let cell = document
                    .comparison
                    .as_ref()?
                    .cell(side, caret.line.checked_add(1)?)?;
                let line = document.source_lines.get(cell.index)?;
                return Some(Location {
                    path: preview.path.clone()?,
                    position: Position {
                        line: caret.line.try_into().ok()?,
                        character: line
                            .get(..caret.column)?
                            .encode_utf16()
                            .count()
                            .try_into()
                            .ok()?,
                    },
                    view: Some(Viewport::Comparison {
                        tab: preview.id,
                        side,
                    }),
                });
            }
            let (position, view) = if self.is_file_preview() {
                (
                    Position {
                        line: 0,
                        character: 0,
                    },
                    None,
                )
            } else if let Some(document) = &preview.document
                && document.page.is_some()
            {
                let position = preview.selection.source_caret(document).or_else(|| {
                    let row_height = f32::from(self.workspace.preferences.code_size)
                        * f32::from(self.workspace.preferences.code_line_height)
                        / 100.;
                    let row = (preview.scroll_y / row_height.max(1.)) as usize;
                    let line = document
                        .line_info
                        .get(row)
                        .or_else(|| document.line_info.last())?;
                    Some(Position {
                        line: line.number.checked_sub(1)?.try_into().ok()?,
                        character: 0,
                    })
                })?;
                (
                    position,
                    Some(Viewport::Preview(preview.scroll_x, preview.scroll_y)),
                )
            } else {
                return None;
            };
            return Some(Location {
                path: preview.working_paths()?.1.to_owned(),
                position,
                view,
            });
        };
        let Target::Local(path) = &buffer.target else {
            return None;
        };
        Some(Location {
            path: path.clone(),
            position: self.editor_caret_position()?,
            view: Some(Viewport::Editor(
                buffer
                    .content
                    .with_editor(|editor| editor.buffer().scroll().line),
            )),
        })
    }

    pub(super) fn jump_within_comparison(
        &mut self,
        definition: Definition,
        side: Side,
    ) -> Task<Message> {
        self.open_location(
            Location {
                path: definition.path,
                position: definition.range.start,
                view: Some(Viewport::Comparison {
                    tab: self.preview().id,
                    side,
                }),
            },
            Move::Jump,
        )
    }

    pub(super) fn open_historical_definition(
        &mut self,
        target: super::definition::HistoricalTarget,
    ) -> Task<Message> {
        if self.preview().id != target.tab {
            return Task::none();
        }
        let origin = self.current_location();
        let path = target.root.join(&target.path);
        let open = self.open_git_revision(target.root, target.path, target.revision);
        let tab = self.preview().id;
        if self.preview().path.as_ref() != Some(&path) || !self.preview().commit_comparison() {
            return open;
        }
        self.editor.definition_target = Some(Pending {
            generation: self.generation,
            tab,
            origin,
            target: Location {
                path,
                position: target.position,
                view: Some(Viewport::Revision { tab }),
            },
            movement: Move::Jump,
            page_request: None,
        });
        Task::batch([open, self.reveal_definition()])
    }

    pub(super) fn jump_to_definition(&mut self, definition: Definition) -> Task<Message> {
        self.open_location(
            Location {
                path: definition.path,
                position: definition.range.start,
                view: Some(Viewport::Declaration),
            },
            Move::Jump,
        )
    }

    pub(in crate::app) fn jump_to_symbol(
        &mut self,
        path: PathBuf,
        position: Position,
    ) -> Task<Message> {
        self.open_location(
            Location {
                path,
                position,
                view: None,
            },
            Move::Jump,
        )
    }

    pub(in crate::app) fn has_history(&self, forward: bool) -> bool {
        let history = &self.editor.history;
        self.generation == history.generation
            && if forward {
                !history.forward.is_empty()
            } else {
                !history.back.is_empty()
            }
    }

    pub(super) fn navigate_history(&mut self, forward: bool) -> Task<Message> {
        let history = &self.editor.history;
        if self.generation != history.generation {
            return Task::none();
        }
        let (locations, movement) = if forward {
            (&history.forward, Move::Forward)
        } else {
            (&history.back, Move::Back)
        };
        let Some(location) = locations.last().cloned() else {
            return Task::none();
        };
        self.open_location(location, movement)
    }

    fn open_location(&mut self, target: Location, movement: Move) -> Task<Message> {
        let origin = self.current_location();
        let task = if let Some(Viewport::Comparison { tab, .. } | Viewport::Revision { tab }) =
            target.view
        {
            if !self.tabs.files.iter().any(|preview| preview.id == tab) {
                return Task::none();
            }
            if self.preview().id == tab {
                Task::none()
            } else {
                self.select_tab(tab)
            }
        } else if target.path.is_absolute()
            && self
                .workspace
                .directory()
                .is_none_or(|root| !target.path.starts_with(root))
        {
            self.open_standalone_file(target.path.clone())
        } else {
            self.open_file(target.path.clone())
        };
        self.editor.definition_target = Some(Pending {
            generation: self.generation,
            tab: self.preview().id,
            origin,
            target,
            movement,
            page_request: None,
        });
        Task::batch([task, self.reveal_definition()])
    }

    pub(crate) fn reveal_definition(&mut self) -> Task<Message> {
        let Some(pending) = self.editor.definition_target.take() else {
            return Task::none();
        };
        if self.generation != pending.generation || self.preview().id != pending.tab {
            return Task::none();
        }
        if let Some(Viewport::Comparison { side, .. }) = pending.target.view {
            if self.preview().loading {
                self.editor.definition_target = Some(pending);
            } else if self.reveal_source_location(
                pending.target.position.line as usize + 1,
                3,
                Some((side, pending.target.position.character)),
            ) {
                self.editor.history.record(pending);
                return self.restore_preview_scroll();
            }
            return Task::none();
        }
        if matches!(pending.target.view, Some(Viewport::Revision { .. })) {
            if self.preview().loading {
                self.editor.definition_target = Some(pending);
                return Task::none();
            }
            if self
                .preview()
                .document
                .as_ref()
                .is_some_and(|document| document.page.is_some())
            {
                return self.reveal_paged_definition(pending);
            }
            let position = pending.target.position;
            if self.reveal_source_line(position.line as usize + 1) {
                let preview = self.preview_mut();
                if let Some(document) = preview.document.as_ref()
                    && let Some(row) = document
                        .line_info
                        .iter()
                        .position(|line| line.number == position.line as usize + 1)
                    && let Some(byte) = crate::domain::language::byte_offset(
                        &document.source_lines[row],
                        Position {
                            line: 0,
                            character: position.character,
                        },
                    )
                {
                    preview.selection.reveal_caret(document, row, byte);
                }
                self.editor.history.record(pending);
                return self.restore_preview_scroll();
            }
            return Task::none();
        }
        let file_preview = self.is_file_preview();
        // A bookmark can target a different Markdown file that only just finished loading.
        let show_source = pending.target.view.is_none()
            && self.markdown_view_mode() == Some(MarkdownViewMode::Preview);
        let visible_editor = show_source || self.editor_buffer().is_some();
        let preview = self.preview_mut();
        let Some(buffer) = preview.editor.as_mut().filter(|_| visible_editor) else {
            if preview.loading || pending.page_request.is_some() {
                self.editor.definition_target = Some(pending);
            } else if file_preview && preview.path.as_ref() == Some(&pending.target.path) {
                self.editor.history.record(pending);
            } else if preview.error.is_none()
                && preview.path.as_ref() == Some(&pending.target.path)
                && preview
                    .document
                    .as_ref()
                    .is_some_and(|document| document.page.is_some())
            {
                return self.reveal_paged_definition(pending);
            }
            return Task::none();
        };
        if !matches!(&buffer.target, Target::Local(path) if *path == pending.target.path) {
            return Task::none();
        }
        let position = pending.target.position;
        let Some(offset) = crate::domain::language::byte_offset(&buffer.document.text, position)
        else {
            return Task::none();
        };
        let column = buffer.document.text[..offset]
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .len();
        let cursor = text_editor::Cursor {
            position: text_editor::Position {
                line: position.line as usize,
                column,
            },
            selection: None,
        };
        if matches!(pending.target.view, Some(Viewport::Declaration)) {
            let visible_here = pending.origin.as_ref().is_some_and(|origin| {
                origin.path == pending.target.path
                    && matches!(origin.view, Some(Viewport::Editor(_)))
                    && buffer.content.with_editor(|editor| {
                        let text = editor.buffer();
                        text.layout_runs().any(|run| {
                            run.line_i == cursor.position.line
                                && run.line_top >= 0.
                                && text
                                    .size()
                                    .1
                                    .is_none_or(|height| run.line_top + run.line_height <= height)
                        })
                    })
            });
            if visible_here {
                buffer.content.move_to(cursor);
            } else {
                buffer.content.reveal_cursor_at_top(cursor);
            }
        } else {
            buffer.content.move_to(cursor);
            if let Some(Viewport::Editor(top)) = pending.target.view {
                buffer
                    .content
                    .restore_top_line(top, |editor| editor.buffer().scroll().line);
            }
        }
        let tab = pending.tab;
        self.editor.history.record(pending);
        if show_source {
            return self.set_markdown_view_mode(tab, MarkdownViewMode::Split);
        }
        iced::widget::operation::focus(format!("text-editor-{tab}"))
    }

    fn reveal_paged_definition(&mut self, mut pending: Pending) -> Task<Message> {
        let position = pending.target.position;
        let line = position.line as usize + 1;
        let document = self
            .preview()
            .document
            .as_ref()
            .cloned()
            .expect("loaded text preview");
        let row = document.paged_line_index(line);
        if let Some(row) = row {
            let Some(offset) = crate::domain::language::byte_offset(
                &document.source_lines[row],
                Position {
                    line: 0,
                    character: position.character,
                },
            ) else {
                return Task::none();
            };
            let revealed = if matches!(pending.target.view, Some(Viewport::Declaration)) {
                self.reveal_source_line_with_context(line, 0)
            } else {
                self.reveal_source_line(line)
            };
            if revealed {
                let preview = self.preview_mut();
                preview.selection.reveal_caret(&document, row, offset);
                if let Some(Viewport::Preview(x, y)) = pending.target.view {
                    preview.scroll_x = x;
                    preview.scroll_y = y;
                }
                self.editor.history.record(pending);
                return self.restore_preview_scroll();
            }
            return Task::none();
        }
        self.file_request += 1;
        let request = self.file_request;
        let tab = pending.tab;
        pending.page_request = Some(request);
        self.editor.definition_target = Some(pending);
        self.load_line_preview(tab, line, move |result| {
            Message::Editor(Event::DefinitionPage(request, result))
        })
    }

    pub(super) fn receive_definition_page(
        &mut self,
        request: u64,
        result: Result<Option<crate::app::line_navigation::LoadedPage>, crate::domain::Failure>,
    ) -> Task<Message> {
        let Some(mut pending) = self
            .editor
            .definition_target
            .take_if(|pending| pending.page_request == Some(request))
        else {
            return Task::none();
        };
        if pending.generation != self.generation || pending.tab != self.preview().id {
            return Task::none();
        }
        let Ok(Some(page)) = result else {
            return Task::none();
        };
        let task = self.accept_line_preview(*page.document, page.history);
        pending.tab = self.preview().id;
        pending.page_request = None;
        self.editor.definition_target = Some(pending);
        Task::batch([task, self.reveal_definition()])
    }

    pub(super) fn step_definition(&mut self, next: bool) -> Task<Message> {
        let count = self.editor.definitions.len();
        if count == 0 {
            return Task::none();
        }
        let step = if next { 1 } else { count - 1 };
        self.select_definition((self.editor.definition_selected + step) % count)
    }

    pub(super) fn select_definition(&mut self, index: usize) -> Task<Message> {
        let count = self.editor.definitions.len();
        if index >= count {
            return Task::none();
        }
        self.editor.definition_selected = index;
        iced::widget::operation::snap_to(
            "definition-locations",
            iced::widget::operation::RelativeOffset {
                x: None,
                y: Some(
                    self.editor.definition_selected as f32 / count.saturating_sub(1).max(1) as f32,
                ),
            },
        )
    }
}
