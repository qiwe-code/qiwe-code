//! Paint changes over visible runs without replacing the editable document.
use super::TEXT_PADDING;
use crate::ui::{
    code::{
        LineChange,
        comparison::{Comparison, Side},
    },
    theme::{self, iced},
};
use iced::{
    Point, Rectangle, Renderer, Size, Theme, mouse,
    widget::{canvas, text_editor},
};

pub(super) struct Changes<'a> {
    pub content: &'a text_editor::Content,
    pub diff: &'a Comparison,
}

impl<M> canvas::Program<M, Theme> for Changes<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        palette: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        self.content.with_editor(|editor| {
            let buffer = editor.buffer();
            let left = TEXT_PADDING - buffer.scroll().horizontal;
            for run in buffer.layout_runs() {
                let i = self
                    .diff
                    .hunks
                    .partition_point(|h| h.source_lines(Side::After).end <= run.line_i);
                let Some(hunk) = self.diff.hunks.get(i) else {
                    break;
                };
                let Some(offset) = run.line_i.checked_sub(hunk.source_starts[1]) else {
                    continue;
                };
                let Some(cell) = &self.diff.rows[hunk.start + offset].cells[1] else {
                    continue;
                };
                let tone = theme::line_change(if offset < hunk.lengths[0] {
                    LineChange::Modified
                } else {
                    LineChange::Added
                });
                let top = TEXT_PADDING + run.line_top;
                frame.fill_rectangle(
                    Point::new(0., top),
                    Size::new(bounds.width, run.line_height),
                    theme::change_fill(tone, palette, 0.14),
                );
                if cell.emphasis.is_empty() {
                    continue;
                }
                let mut extra = 0;
                let mut previous = 0;
                for glyph in run.glyphs {
                    if glyph.start < previous {
                        extra = 0;
                        previous = 0;
                    }
                    extra += run.text[previous..glyph.start]
                        .bytes()
                        .filter(|b| *b == b'\t')
                        .count()
                        * 3;
                    previous = glyph.start;
                    let i = cell
                        .emphasis
                        .partition_point(|range| range.end <= glyph.start + extra);
                    if cell
                        .emphasis
                        .get(i)
                        .is_some_and(|range| range.start < glyph.end + extra)
                    {
                        frame.fill_rectangle(
                            Point::new(left + glyph.x, top),
                            Size::new(glyph.w, run.line_height),
                            theme::change_fill(tone, palette, 0.28),
                        );
                    }
                }
            }
        });
        vec![frame.into_geometry()]
    }
}
