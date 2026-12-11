//! Retain the displayed source identity while language services inspect an editor buffer or page.

use super::{App, Target};
use crate::{
    domain::language::{Position, byte_offset},
    i18n::Key,
    ui::code::{Document, comparison::Side},
};
use iced::widget::text_editor;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Debug, Clone)]
pub(crate) enum Snapshot {
    Editor(Arc<String>),
    Revision(Arc<Document>),
    Comparison {
        document: Arc<Document>,
        side: Side,
    },
    Page {
        document: Arc<Document>,
        root: PathBuf,
    },
}

impl Snapshot {
    pub(super) fn current(app: &App) -> Option<(Self, PathBuf)> {
        if let Some(buffer) = app.editor_buffer() {
            let Target::Local(path) = &buffer.target else {
                return None;
            };
            return Some((Self::Editor(buffer.document.text.clone()), path.clone()));
        }
        let preview = app.preview();
        let document = preview.document.as_ref()?;
        if preview.commit_comparison() {
            if document.comparison.is_none() && document.page.is_none() {
                return Some((Self::Revision(document.clone()), preview.path.clone()?));
            }
            let (side, _) = preview.selection.comparison_caret(document)?;
            return Some((
                Self::Comparison {
                    document: document.clone(),
                    side,
                },
                preview.path.clone()?,
            ));
        }
        document.page?;
        let (root, path) = preview.working_paths()?;
        Some((
            Self::Page {
                document: document.clone(),
                root: root.to_owned(),
            },
            path.to_owned(),
        ))
    }

    pub(super) fn matches(&self, app: &App) -> bool {
        match self {
            Self::Editor(text) => app
                .editor_buffer()
                .is_some_and(|b| Arc::ptr_eq(text, &b.document.text)),
            Self::Page { document, .. }
            | Self::Comparison { document, .. }
            | Self::Revision(document) => app
                .preview()
                .document
                .as_ref()
                .is_some_and(|d| Arc::ptr_eq(d, document)),
        }
    }

    pub(super) fn line(&self, app: &App, line: usize) -> Option<String> {
        match self {
            Self::Editor(_) => Some(app.editor_buffer()?.content.line(line)?.text.to_string()),
            Self::Revision(document) => Some(document.source_lines.get(line)?.to_string()),
            Self::Comparison { document, side } => {
                let cell = document
                    .comparison
                    .as_ref()?
                    .cell(*side, line.checked_add(1)?)?;
                Some(document.source_lines.get(cell.index)?.to_string())
            }
            Self::Page { document, .. } => Some(
                document
                    .source_lines
                    .get(document.paged_line_index(line.checked_add(1)?)?)?
                    .to_string(),
            ),
        }
    }

    pub(super) fn caret(&self, app: &App) -> Option<text_editor::Position> {
        match self {
            Self::Editor(_) => Some(app.editor_buffer()?.content.cursor().position),
            Self::Revision(document) => app
                .preview()
                .selection
                .file_cursor(document)
                .map(|(_, cursor)| cursor.position),
            Self::Comparison { document, side } => app
                .preview()
                .selection
                .comparison_caret(document)
                .filter(|(current, _)| current == side)
                .map(|(_, position)| position),
            Self::Page { document, .. } => {
                let pos = app.preview().selection.source_caret(document)?;
                let line = pos.line as usize;
                let row = document.paged_line_index(line + 1)?;
                let column = byte_offset(
                    document.source_lines.get(row)?,
                    Position {
                        line: 0,
                        character: pos.character,
                    },
                )?;
                Some(text_editor::Position { line, column })
            }
        }
    }

    pub(super) async fn load(&self, path: &Path) -> Result<Arc<String>, Key> {
        match self {
            Self::Editor(text) => Ok(text.clone()),
            Self::Revision(document) => Ok(Arc::new(document.text.clone())),
            Self::Comparison {
                document,
                side: Side::Before,
            } => document
                .comparison
                .as_ref()
                .map(|comparison| comparison.before_text.clone())
                .ok_or(Key::EditorLanguageUnavailable),
            Self::Comparison {
                document,
                side: Side::After,
            } => Ok(Arc::new(document.text.clone())),
            Self::Page { document, root } => {
                let version = document
                    .page
                    .and_then(|page| page.version)
                    .ok_or(Key::EditorLanguageUnavailable)?;
                crate::infrastructure::workspace::pages::read_for_language(
                    root.to_owned(),
                    path.to_owned(),
                    version,
                )
                .await
                .map(Arc::new)
                .map_err(|_| Key::EditorLanguageUnavailable)
            }
        }
    }

    pub(super) fn comparison_side(&self) -> Option<Side> {
        match self {
            Self::Comparison { side, .. } => Some(*side),
            Self::Revision(_) => Some(Side::After),
            _ => None,
        }
    }

    /// A page can start in the middle of a single long source line.
    pub(super) fn absolute_position(&self, text: &str, mut pos: Position) -> Option<Position> {
        if let Self::Page { document, .. } = self {
            let cursor = document.page?.cursor;
            if cursor.offset != 0 && pos.line as usize + 1 == cursor.line {
                let before = text.get(..usize::try_from(cursor.offset).ok()?)?;
                let prefix = before.rsplit('\n').next()?.encode_utf16().count();
                pos.character = pos.character.checked_add(u32::try_from(prefix).ok()?)?;
            }
        }
        Some(pos)
    }
}
