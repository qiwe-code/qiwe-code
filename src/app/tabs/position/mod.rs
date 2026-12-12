//! Carry a comparison caret or selection to the editable working file.

use super::{App, Message, Side};
use crate::{
    domain::workspace::DiffView,
    ui::code::{
        folding::{Row, SideRow},
        selection::Lane,
    },
};
use iced::{
    Task,
    widget::{
        operation,
        text_editor::{Cursor, Position},
    },
};
use similar::{DiffTag, TextDiff};
use std::{sync::Arc, time::Duration};

#[derive(Debug, Clone)]
pub(super) struct Anchor {
    text: Arc<String>,
    cursor: Cursor,
}

#[derive(Debug, Clone)]
pub(crate) struct Destination {
    id: u64,
    text: Arc<String>,
    previous: Cursor,
    cursor: Cursor,
}

impl App {
    pub(super) fn working_source_anchor(&self) -> Option<Anchor> {
        let tab = self.preview();
        let document = tab.document.as_ref();
        let selection = document.and_then(|document| tab.selection.file_cursor(document));
        let previous_selection = self.is_editable_comparison()
            && tab.selection.lane() == Some(Lane::Before)
            && selection.is_some_and(|(side, _)| side == Side::Before);
        if let Some(buffer) = self.editor_buffer()
            && !previous_selection
        {
            return Some(Anchor {
                text: buffer.document.text.clone(),
                cursor: buffer.content.cursor(),
            });
        }
        let document = document?;
        let location = selection.or_else(|| {
            let height = f32::from(self.workspace.preferences.code_size)
                * f32::from(self.workspace.preferences.code_line_height)
                / 100.;
            let split = self.workspace.preferences.diff_view == DiffView::SideBySide;
            let (side, line) = if split && let Some(comparison) = &document.comparison {
                let row = (tab.side_offset(Side::After).1 / height.max(1.)) as usize;
                let SideRow::Line(pair) = tab
                    .folding
                    .side_row(row.min(tab.folding.side_len(comparison).checked_sub(1)?))
                else {
                    return None;
                };
                let pair = comparison.rows.get(pair)?;
                [Side::After, Side::Before].into_iter().find_map(|side| {
                    pair.cells[side.index()]
                        .as_ref()
                        .map(|cell| (side, cell.number))
                })?
            } else {
                let row = (tab.scroll_y / height.max(1.)) as usize;
                let Row::Line(index) = tab
                    .folding
                    .row(row.min(tab.folding.len(document).checked_sub(1)?))
                else {
                    return None;
                };
                document
                    .comparison
                    .as_ref()
                    .and_then(|comparison| comparison.unified_side(index))
                    .or_else(|| {
                        document
                            .line_info
                            .get(index)
                            .map(|line| (Side::After, line.number))
                    })?
            };
            Some((
                side,
                Cursor {
                    position: Position {
                        line: line.checked_sub(1)?,
                        column: 0,
                    },
                    selection: None,
                },
            ))
        })?;
        let text = if location.0 == Side::Before {
            document.comparison.as_ref()?.before_text.clone()
        } else {
            Arc::new(document.text.clone())
        };
        Some(Anchor {
            text,
            cursor: location.1,
        })
    }

    pub(super) fn reveal_working_position(&mut self) -> Task<Message> {
        let tab = self.preview_mut();
        if tab.loading {
            return Task::none();
        }
        let Some(anchor) = tab.f4_position.take() else {
            return Task::none();
        };
        let Some(buffer) = &tab.editor else {
            let _ = self.reveal_source_line(anchor.cursor.position.line + 1);
            return self.restore_preview_scroll();
        };
        let id = tab.id;
        let text = buffer.document.text.clone();
        let previous = buffer.content.cursor();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || {
                    let cursor = map_cursor(&anchor.text, &text, anchor.cursor);
                    Destination {
                        id,
                        text,
                        previous,
                        cursor,
                    }
                })
                .await
                .ok()
            },
            |result| result.map(Message::WorkingPosition),
        )
        .and_then(Task::done)
    }

    pub(in crate::app) fn apply_working_position(
        &mut self,
        destination: Destination,
    ) -> Task<Message> {
        let tab = self.preview_mut();
        if tab.id != destination.id
            || !tab.editor.as_ref().is_some_and(|buffer| {
                Arc::ptr_eq(&buffer.document.text, &destination.text)
                    && buffer.content.cursor() == destination.previous
            })
        {
            return Task::none();
        }
        if let Some(buffer) = &mut tab.editor {
            buffer.content.reveal_cursor_at_top(destination.cursor);
        }
        operation::focus(format!("text-editor-{}", destination.id))
    }
}

pub(in crate::app) fn map_source_position(
    old: &str,
    new: &str,
    position: crate::domain::language::Position,
) -> Option<crate::domain::language::Position> {
    use crate::domain::language::{Position as SourcePosition, byte_offset};
    let line = old.lines().nth(position.line as usize)?;
    let column = byte_offset(
        line,
        SourcePosition {
            line: 0,
            character: position.character,
        },
    )?;
    let cursor = map_cursor(
        old,
        new,
        Cursor {
            position: Position {
                line: position.line as usize,
                column,
            },
            selection: None,
        },
    )
    .position;
    let text = new.lines().nth(cursor.line).unwrap_or_default();
    Some(SourcePosition {
        line: cursor.line.try_into().ok()?,
        character: text
            .get(..cursor.column)?
            .encode_utf16()
            .count()
            .try_into()
            .ok()?,
    })
}

fn map_cursor(old: &str, new: &str, cursor: Cursor) -> Cursor {
    if old == new {
        return cursor;
    }
    let diff = TextDiff::configure()
        .timeout(Duration::from_millis(100))
        .diff_lines(old, new);
    let last = new.bytes().filter(|&byte| byte == b'\n').count();
    let map = |point: Position| {
        let line = diff
            .ops()
            .iter()
            .find_map(|op| {
                let old = op.old_range();
                if !old.contains(&point.line) {
                    return None;
                }
                let new = op.new_range();
                Some(if op.tag() == DiffTag::Delete {
                    new.start
                } else {
                    new.start + (point.line - old.start).min(new.len().saturating_sub(1))
                })
            })
            .unwrap_or(last)
            .min(last);
        let target = new.lines().nth(line).unwrap_or_default();
        let mut column = point.column.min(target.len());
        while !target.is_char_boundary(column) {
            column -= 1;
        }
        Position { line, column }
    };
    let position = map(cursor.position);
    Cursor {
        position,
        selection: cursor.selection.map(map).filter(|point| *point != position),
    }
}

#[cfg(test)]
mod tests;
