//! Select displayed source text across virtual rows without including gutters.

use super::{Document, comparison::Side};
use crate::ui::theme::iced;
use crate::{
    app::{App, Message},
    ui::theme,
};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        text::{self, Paragraph},
        widget::{Operation, Tree, tree},
    },
    keyboard,
    widget::{rich_text, text as widget_text},
};
use std::{borrow::Cow, ops::Range};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lane {
    Unified,
    Before,
    After,
}

impl From<Side> for Lane {
    fn from(side: Side) -> Self {
        match side {
            Side::Before => Self::Before,
            Side::After => Self::After,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Position {
    pub row: usize,
    pub byte: usize,
}

#[derive(Debug, Clone)]
pub(crate) enum Action {
    Start(Lane, Position),
    Extend(Lane, Position),
    End,
    All(Lane),
    Line(Lane, usize, usize),
    Clear,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Selection {
    lane: Option<Lane>,
    anchor: Option<Position>,
    focus: Option<Position>,
    dragging: bool,
    highlighted_row: Option<usize>,
    fingerprint: Option<[u8; 32]>,
    pub revision: u64,
}

impl Selection {
    pub(crate) fn dragging(&self, lane: Lane) -> bool {
        self.dragging && self.lane == Some(lane)
    }

    pub(crate) fn lane(&self) -> Option<Lane> {
        self.lane
    }
    pub(crate) fn comparison_caret(
        &self,
        document: &Document,
    ) -> Option<(Side, iced::widget::text_editor::Position)> {
        if self.fingerprint != Some(document.fingerprint) {
            return None;
        }
        self.comparison_position(document, self.focus?)
    }

    fn comparison_position(
        &self,
        document: &Document,
        position: Position,
    ) -> Option<(Side, iced::widget::text_editor::Position)> {
        let comparison = document.comparison.as_ref()?;
        let (side, line, index) = match self.lane? {
            Lane::Unified => {
                let (side, line) = comparison.unified_side(position.row)?;
                (side, line, position.row)
            }
            lane => {
                let side = if lane == Lane::Before {
                    Side::Before
                } else {
                    Side::After
                };
                let cell = comparison.cell(side, position.row.checked_add(1)?)?;
                (side, cell.number, cell.index)
            }
        };
        let source = lane_source(document, self.lane?, index)?;
        Some((
            side,
            iced::widget::text_editor::Position {
                line: line.checked_sub(1)?,
                column: source_offset(source, position.byte, false),
            },
        ))
    }

    pub(crate) fn file_cursor(
        &self,
        document: &Document,
    ) -> Option<(Side, iced::widget::text_editor::Cursor)> {
        use iced::widget::text_editor as editor;
        if self.fingerprint != Some(document.fingerprint) {
            return None;
        }
        let locate = |position| {
            if document.comparison.is_some() {
                return self.comparison_position(document, position);
            }
            let line = document
                .line_info
                .get(position.row)?
                .number
                .checked_sub(1)?;
            let source = document.source_lines.get(position.row)?;
            Some((
                Side::After,
                editor::Position {
                    line,
                    column: source_offset(source, position.byte, false),
                },
            ))
        };
        let (side, position) = locate(self.focus?)?;
        let selection = self
            .anchor
            .and_then(locate)
            .and_then(|(other, anchor)| (other == side && anchor != position).then_some(anchor));
        Some((
            side,
            editor::Cursor {
                position,
                selection,
            },
        ))
    }

    /// Map the caret of a plain paged preview back to its position in the source file.
    pub(crate) fn source_caret(
        &self,
        document: &Document,
    ) -> Option<crate::domain::language::Position> {
        if self.fingerprint != Some(document.fingerprint) || self.lane != Some(Lane::Unified) {
            return None;
        }
        let position = self.focus?;
        let original = document.source_lines.get(position.row)?;
        let offset = source_offset(original, position.byte, false);
        Some(crate::domain::language::Position {
            line: document
                .line_info
                .get(position.row)?
                .number
                .checked_sub(1)?
                .try_into()
                .ok()?,
            character: original
                .get(..offset)?
                .encode_utf16()
                .count()
                .try_into()
                .ok()?,
        })
    }

    pub(crate) fn reveal_caret(&mut self, document: &Document, row: usize, source_byte: usize) {
        self.reveal_position(document, Lane::Unified, row, row, source_byte);
    }

    pub(crate) fn reveal_position(
        &mut self,
        document: &Document,
        lane: Lane,
        row: usize,
        index: usize,
        source_byte: usize,
    ) {
        let Some(prefix) =
            lane_source(document, lane, index).and_then(|line| line.get(..source_byte))
        else {
            return;
        };
        let byte = prefix.len() + 3 * prefix.bytes().filter(|byte| *byte == b'\t').count();
        let position = Position { row, byte };
        self.update(Action::Start(lane, position), document);
        self.update(Action::End, document);
        self.highlighted_row = Some(row);
    }

    pub(crate) fn highlights_line(&self, document: &Document, lane: Lane, row: usize) -> bool {
        self.fingerprint == Some(document.fingerprint)
            && self.lane == Some(lane)
            && self.highlighted_row == Some(row)
    }

    pub(crate) fn update(&mut self, action: Action, document: &Document) {
        if self.fingerprint != Some(document.fingerprint) {
            *self = Self {
                revision: self.revision.wrapping_add(1),
                ..Self::default()
            };
        }
        self.fingerprint = Some(document.fingerprint);
        if !matches!(action, Action::End) {
            self.highlighted_row = None;
        }
        match action {
            Action::Line(lane, row, length) => {
                self.lane = Some(lane);
                self.anchor = Some(Position { row, byte: 0 });
                self.focus = Some(Position { row, byte: length });
                self.dragging = false;
                self.highlighted_row = Some(row);
            }
            Action::Start(lane, position) => {
                self.lane = Some(lane);
                self.anchor = Some(position);
                self.focus = Some(position);
                self.dragging = true;
            }
            Action::Extend(lane, position) if self.dragging && self.lane == Some(lane) => {
                if self.focus == Some(position) {
                    return;
                }
                self.focus = Some(position);
            }
            Action::End => self.dragging = false,
            Action::All(lane) => {
                let rows = indices(document, lane);
                if let Some(index) = rows.last() {
                    self.lane = Some(lane);
                    self.anchor = Some(Position { row: 0, byte: 0 });
                    self.focus = Some(Position {
                        row: rows.len() - 1,
                        byte: line_text(document, lane, *index).len(),
                    });
                    self.dragging = false;
                }
            }
            Action::Clear => {
                self.anchor = None;
                self.focus = None;
                self.dragging = false;
            }
            _ => return,
        }
        self.revision = self.revision.wrapping_add(1);
    }

    fn range(&self, lane: Lane, row: usize, length: usize) -> Option<Range<usize>> {
        if self.lane != Some(lane) {
            return None;
        }
        let (anchor, focus) = (self.anchor?, self.focus?);
        let (start, end) = (anchor.min(focus), anchor.max(focus));
        if row < start.row || row > end.row {
            return None;
        }
        Some(
            (if row == start.row {
                start.byte.min(length)
            } else {
                0
            })..(if row == end.row {
                end.byte.min(length)
            } else {
                length
            }),
        )
    }

    pub(crate) fn has_text(&self, document: &Document) -> bool {
        self.fingerprint == Some(document.fingerprint)
            && self.anchor.is_some()
            && self.focus.is_some()
            && self.anchor != self.focus
    }

    pub(crate) fn copy(&self, document: &Document) -> Option<String> {
        let (anchor, focus) = (self.anchor?, self.focus?);
        if anchor == focus {
            return None;
        }
        let lane = self.lane?;
        let mut result = Vec::new();
        for (row, index) in indices(document, lane).into_iter().enumerate() {
            let text = line_text(document, lane, index);
            if let Some(range) = self.range(lane, row, text.len()) {
                let original = lane_source(document, lane, index)?;
                let start = source_offset(original, range.start, false);
                let end = source_offset(original, range.end, true);
                result.push(original.get(start..end)?.to_owned());
            }
        }
        Some(result.join("\n"))
    }
}

fn source_offset(original: &str, visual: usize, end: bool) -> usize {
    let mut displayed = 0;
    for (offset, character) in original.char_indices() {
        if visual <= displayed {
            return offset;
        }
        let width = if character == '\t' {
            4
        } else {
            character.len_utf8()
        };
        if visual < displayed + width {
            return if end {
                offset + character.len_utf8()
            } else {
                offset
            };
        }
        displayed += width;
    }
    original.len()
}

fn indices(document: &Document, lane: Lane) -> Vec<usize> {
    match lane {
        Lane::Unified => (0..document.lines.len()).collect(),
        Lane::Before | Lane::After => document
            .comparison
            .as_ref()
            .map(|comparison| {
                let side = usize::from(lane == Lane::After);
                comparison
                    .rows
                    .iter()
                    .filter_map(|row| row.cells[side].as_ref().map(|cell| cell.index))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub(crate) fn lane_source(document: &Document, lane: Lane, index: usize) -> Option<&str> {
    if lane == Lane::Before
        && let Some(line) = document.comparison.as_ref()?.originals.get(&index)
    {
        return Some(&line.source);
    }
    document.source_lines.get(index).map(AsRef::as_ref)
}

fn line_text(document: &Document, lane: Lane, index: usize) -> Cow<'_, str> {
    if lane == Lane::Before
        && let Some(line) = document
            .comparison
            .as_ref()
            .and_then(|c| c.originals.get(&index))
    {
        return Cow::Owned(line.source.replace('\t', "    "));
    }
    Cow::Borrowed(document.display_line(index))
}

pub(crate) fn line<'a>(
    app: &'a App,
    document: &'a Document,
    index: usize,
    lane: Lane,
    row: usize,
    spans: Vec<iced::widget::text::Span<'a>>,
    size: f32,
) -> Element<'a, Message> {
    let mut selection = app.preview().selection.clone();
    if selection.fingerprint != Some(document.fingerprint) {
        selection = Selection::default();
    }
    let value = line_text(document, lane, index);
    let range = selection.range(lane, row, value.len());
    let selection_color = theme::CODE_SELECTION.resolve(&app.theme());
    let mut spans = spans;
    if let Some(search) = app.file_search() {
        let number = document.line_info[index].number;
        let hits = &search.results.hits;
        let first = hits.partition_point(|hit| hit.found.line < number);
        let ranges = hits[first..]
            .iter()
            .take_while(|hit| hit.found.line == number)
            .map(|hit| hit.found.byte_column..hit.found.end_byte_column);
        let mut color = selection_color;
        color.a = 0.3;
        spans = highlight_spans(spans, ranges, color);
    }
    let highlighted = highlight_spans(spans, range, selection_color);
    let content = rich_text::<(), Message, _, _>(highlighted)
        .font(theme::selected_code_font(
            app.workspace.preferences.code_font,
        ))
        .size(size)
        .line_height(f32::from(app.workspace.preferences.code_line_height) / 100.)
        .wrapping(widget_text::Wrapping::None)
        .into();
    Element::new(Selectable {
        content,
        value,
        document,
        selection,
        lane,
        row,
        id: app.preview().id,
        size,
        font: theme::selected_code_font(app.workspace.preferences.code_font),
        line_height: f32::from(app.workspace.preferences.code_line_height) / 100.,
        shortcuts: &app.workspace.preferences.shortcuts,
    })
}

/// Search returns non-overlapping ranges in source order. A match can cross syntax spans.
fn highlight_spans(
    spans: Vec<iced::widget::text::Span<'_>>,
    ranges: impl IntoIterator<Item = Range<usize>>,
    background: iced::Color,
) -> Vec<iced::widget::text::Span<'_>> {
    let mut ranges = ranges
        .into_iter()
        .filter(|range| !range.is_empty())
        .peekable();
    if ranges.peek().is_none() {
        return spans;
    }
    let mut highlighted = Vec::with_capacity(spans.len() + 2);
    let mut offset = 0;
    for span in spans {
        let end = offset + span.text.len();
        let mut cursor = offset;
        while let Some(range) = ranges.peek() {
            if range.start >= end {
                break;
            }
            if range.end <= cursor {
                ranges.next();
                continue;
            }
            let start = range.start.max(cursor);
            let stop = range.end.min(end);
            // A stale search result can point inside a new UTF-8 character.
            if !span.text.is_char_boundary(start - offset)
                || !span.text.is_char_boundary(stop - offset)
            {
                ranges.next();
                continue;
            }
            if cursor < start {
                highlighted.push(fragment(&span, cursor - offset..start - offset));
            }
            highlighted.push(fragment(&span, start - offset..stop - offset).background(background));
            cursor = stop;
            if cursor == end {
                break;
            }
        }
        if cursor == offset {
            highlighted.push(span);
        } else if cursor < end {
            highlighted.push(fragment(&span, cursor - offset..end - offset));
        }
        offset = end;
    }
    highlighted
}

fn fragment<'a>(
    span: &iced::widget::text::Span<'a>,
    range: Range<usize>,
) -> iced::widget::text::Span<'a> {
    let mut part = span.clone();
    part.text = match &span.text {
        Cow::Borrowed(text) => Cow::Borrowed(&text[range]),
        Cow::Owned(text) => Cow::Owned(text[range].to_owned()),
    };
    part
}

type TextParagraph = <Renderer as text::Renderer>::Paragraph;

struct Selectable<'a> {
    content: Element<'a, Message>,
    value: Cow<'a, str>,
    document: &'a Document,
    selection: Selection,
    lane: Lane,
    row: usize,
    id: u64,
    size: f32,
    font: iced::Font,
    line_height: f32,
    shortcuts: &'a crate::domain::shortcuts::Shortcuts,
}

impl Widget<Message, Theme, Renderer> for Selectable<'_> {
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<text::paragraph::Plain<TextParagraph>>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(text::paragraph::Plain::<TextParagraph>::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = Size::new(limits.max().width, child.size().height);
        layout::Node::with_children(size, vec![child])
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout.children().next().unwrap(),
            cursor,
            viewport,
        );
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if shell.is_event_captured() {
            return;
        }
        let needs_position = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => true,
            Event::Mouse(mouse::Event::CursorMoved { .. }) => self.selection.dragging,
            _ => false,
        };
        let over = cursor.position().filter(|point| {
            needs_position && layout.bounds().contains(*point) && viewport.contains(*point)
        });
        let position = over.map(|point| {
            let local = Point::new((point.x - layout.bounds().x).max(0.), self.size * 0.8);
            let paragraph = tree
                .state
                .downcast_mut::<text::paragraph::Plain<TextParagraph>>();
            // Shape the pointer lookup only when selection needs a character position.
            paragraph.update(text::Text {
                content: &self.value,
                bounds: layout.bounds().size(),
                size: self.size.into(),
                line_height: text::LineHeight::Relative(self.line_height),
                font: self.font,
                align_x: text::Alignment::Default,
                align_y: iced::alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping: text::Wrapping::None,
            });
            let mut byte = paragraph
                .raw()
                .hit_test(local)
                .map_or(self.value.len(), |hit| hit.cursor())
                .min(self.value.len());
            while !self.value.is_char_boundary(byte) {
                byte = byte.saturating_sub(1);
            }
            Position {
                row: self.row,
                byte,
            }
        });
        let action = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                position.map(|position| Action::Start(self.lane, position))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.selection.dragging => {
                position.map(|position| Action::Extend(self.lane, position))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if self.selection.dragging =>
            {
                Some(Action::End)
            }
            Event::Window(iced::window::Event::Unfocused) if self.selection.dragging => {
                Some(Action::End)
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key,
                physical_key,
                modifiers,
                ..
            }) if self.selection.anchor.is_some() && self.selection.lane == Some(self.lane) => {
                use crate::domain::shortcuts::Command;
                let matches = |command| {
                    crate::ui::shortcuts::matches(
                        &self.shortcuts.binding(command),
                        key,
                        *physical_key,
                        *modifiers,
                    )
                };
                if matches(Command::Copy) {
                    if let Some(text) = self.selection.copy(self.document) {
                        clipboard.write(iced::advanced::clipboard::Kind::Standard, text);
                        shell.capture_event();
                    }
                    None
                } else if matches(Command::SelectAll) {
                    Some(Action::All(self.lane))
                } else if *key == keyboard::Key::Named(keyboard::key::Named::Escape) {
                    Some(Action::Clear)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(action) = action {
            shell.publish(Message::CodeSelection(self.id, action));
            shell.capture_event();
        }
    }
    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) && cursor.is_over(*viewport) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

#[cfg(test)]
mod tests;
