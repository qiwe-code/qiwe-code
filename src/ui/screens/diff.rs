//! Render synchronized comparison panes with shared folding and change connectors.

use crate::ui::presentation::{IconButton, divider, vertical_divider};
use crate::ui::theme::iced;
use crate::{
    app::{App, Message},
    domain::workspace::Preferences,
    i18n::{FluentArgs, Key},
    ui::{
        code::{
            self, Document, LineChange,
            comparison::{Cell, Comparison, Hunk, Side},
            folding::SideRow,
        },
        file_icons,
        icons::Icon,
        resize, theme,
    },
};
use iced::{
    Alignment, Color, Element, Length, Point, Rectangle, Renderer, Theme, mouse,
    widget::{
        Row, button,
        canvas::{self, Frame, Geometry, Path, Stroke},
        column, container, responsive, row, scrollable, space, text,
    },
};

const BRIDGE_WIDTH: f32 = 32.;
const MIN_PANE_WIDTH: f32 = 120.;

pub(super) fn toolbar(app: &App) -> Option<Element<'_, Message>> {
    use crate::app::tabs::comparison::Event;
    let tab = app.preview();
    let document = tab.document.as_ref()?;
    let comparison = document.comparison.as_ref()?;
    let count = comparison.hunks.len();
    let selected = tab.selected_hunk.filter(|index| *index < count);
    let nav = |next, label, icon, id| {
        container(IconButton::Compact.view(
            &app.i18n,
            icon,
            label,
            (count > 0).then_some(Message::Comparison(Event::Step(next))),
        ))
        .id(id)
    };
    let mut args = FluentArgs::new();
    args.set("current", selected.map_or(0, |index| index + 1) as i64);
    args.set("count", count as i64);
    let mut bar = row![
        nav(
            false,
            Key::DiffPreviousChange,
            Icon::Up,
            "diff-previous-change"
        ),
        text(app.i18n.format(Key::DiffChangeCount, &args))
            .size(12)
            .style(theme::MUTED.text()),
        nav(true, Key::DiffNextChange, Icon::Down, "diff-next-change"),
        space::horizontal(),
    ]
    .align_y(Alignment::Center)
    .spacing(6);
    if tab.working_comparison() {
        let message = |event: fn(u64, [u8; 32], usize) -> Event| {
            selected.map(|index| Message::Comparison(event(tab.id, document.fingerprint, index)))
        };
        let restore = theme::compact_button(app.i18n.text(Key::DiffRestore))
            .on_press_maybe(message(Event::Restore).filter(|_| tab.can_restore_hunk()));
        let stage = theme::compact_button(app.i18n.text(Key::DiffStage))
            .on_press_maybe(message(Event::Stage).filter(|_| tab.can_stage_hunk()));
        let stage = container(stage).id("diff-stage-selected");
        let stage: Element<'_, Message> =
            if tab.editor.as_ref().is_some_and(|buffer| buffer.protected()) {
                crate::ui::tooltip::view(
                    stage,
                    text(app.i18n.text(Key::DiffStageSaveFirst)).size(12),
                    crate::ui::tooltip::Position::Bottom,
                )
                .into()
            } else {
                stage.into()
            };
        bar = bar
            .push(container(restore).id("diff-restore-selected"))
            .push(stage);
    }
    Some(
        column![
            container(bar)
                .width(Length::Fill)
                .padding([2, 8])
                .style(theme::surface),
            divider()
        ]
        .into(),
    )
}

pub(super) fn view<'a>(
    app: &'a App,
    document: &'a Document,
    comparison: &'a Comparison,
) -> Element<'a, Message> {
    responsive(move |viewport| {
        let bridge_width = BRIDGE_WIDTH.min(viewport.width);
        let available = viewport.width - bridge_width;
        let min_width = MIN_PANE_WIDTH
            .max(available * Preferences::MIN_DIFF_PANE_SHARE)
            .min(available / 2.);
        let max_width = available - min_width;
        let before_width =
            (available * app.workspace.preferences.diff_before_share).clamp(min_width, max_width);
        let after_width = available - before_width;
        let narrower_width = before_width.min(after_width);
        let preview = app.preview();
        let heading = |key, width| {
            container(text(app.i18n.text(key)).size(12).style(theme::MUTED.text()))
                .padding([6, 12])
                .width(width)
                .clip(true)
        };
        let [before, after] = if preview.remote {
            [Key::DeploymentRemote, Key::DeploymentLocal]
        } else {
            [Key::DiffBefore, Key::DiffAfter]
        };
        let headings = row![
            heading(before, before_width),
            container(vertical_divider().height(12))
                .id("diff-column-divider")
                .width(bridge_width)
                .height(24)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            heading(after, after_width),
        ]
        .align_y(Alignment::Center);
        let editor = preview
            .editing_comparison
            .then(|| app.editor_buffer())
            .flatten();
        let bridges: Element<'_, Message> = if editor.is_some() {
            container(vertical_divider())
                .width(bridge_width)
                .center_x(bridge_width)
                .into()
        } else {
            canvas::Canvas::new(Connectors {
                hunks: preview.folding.side_hunks(comparison),
                row_height: app.workspace.preferences.code_size as f32
                    * (f32::from(app.workspace.preferences.code_line_height) / 100.),
                offset: preview.diff_scroll_y,
            })
            .width(bridge_width)
            .height(Length::Fill)
            .into()
        };
        let after_pane = editor.map_or_else(
            || pane(app, document, comparison, Side::After, narrower_width),
            |buffer| crate::ui::editor::view(app, buffer, app.animations_enabled()),
        );
        let content = column![
            container(headings).style(theme::surface),
            divider(),
            row![
                container(pane(
                    app,
                    document,
                    comparison,
                    Side::Before,
                    narrower_width
                ))
                .width(before_width),
                column![bridges, space().height(12)].height(Length::Fill),
                container(after_pane).width(after_width),
            ]
            .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        resize::horizontal_handle(
            content.into(),
            (min_width < max_width).then_some(before_width),
            before_width..=before_width + bridge_width,
            min_width..=max_width,
            move |width, finished| Message::ResizeDiff {
                id: preview.id,
                before_share: width / available,
                finished,
            },
        )
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn pane<'a>(
    app: &'a App,
    document: &'a Document,
    comparison: &'a Comparison,
    side: Side,
    narrower_width: f32,
) -> Element<'a, Message> {
    responsive(move |viewport| {
        let preview = app.preview();
        let size = app.workspace.preferences.code_size as f32;
        let height = size * (f32::from(app.workspace.preferences.code_line_height) / 100.);
        let gutter = if app.workspace.preferences.line_numbers {
            68.
        } else {
            12.
        };
        let [before, after] = comparison.columns;
        let source_width =
            before.max(after) as f32 * size * 0.65 + gutter + 12. + theme::CODE_SCROLLBAR_WIDTH;
        // Both panes need the same horizontal scroll range, even with different widths.
        let width = viewport.width + (source_width - narrower_width).max(0.);
        let count = preview.folding.side_len(comparison);
        let visible = code::visible_rows(preview.diff_scroll_y, viewport.height, height, count);
        let (start, end) = (visible.start, visible.end);
        let lines = (start..end).map(|row| match preview.folding.side_row(row) {
            SideRow::Fold { range, numbers } => {
                let mut args = FluentArgs::new();
                args.set("start", numbers[side.index()].start);
                args.set("end", numbers[side.index()].end - 1);
                container(
                    button(
                        row![
                            file_icons::chevron(false),
                            text(app.i18n.format(Key::UnchangedLines, &args))
                                .size(12)
                                .wrapping(text::Wrapping::None)
                        ]
                        .spacing(8)
                        .height(height)
                        .align_y(Alignment::Center),
                    )
                    .padding([0, 12])
                    .width(Length::Fill)
                    .height(height)
                    .style(theme::fold_row)
                    .on_press(Message::ExpandUnchanged(preview.id, range.clone())),
                )
                .id(format!(
                    "diff-fold-{}-{}-{}",
                    preview.id,
                    side.index(),
                    range.start
                ))
                .width(Length::Fill)
                .into()
            }
            SideRow::Line(index) => {
                let pair = &comparison.rows[index];
                match pair.cells[side.index()].as_ref() {
                    Some(cell) => line(app, document, cell, pair.change, side, height),
                    None => container(space().height(height))
                        .width(Length::Fill)
                        .style(theme::sidebar)
                        .into(),
                }
            }
        });
        let scroll = scrollable(
            container(column![
                space().height(start as f32 * height),
                code::rows(
                    (
                        preview.id,
                        document.fingerprint,
                        preview.folding.revision,
                        preview.selection.revision,
                        (
                            app.workspace.preferences.code_size,
                            app.workspace.preferences.code_line_height,
                            app.workspace.preferences.code_font
                        ),
                        app.workspace.preferences.line_numbers,
                        app.workspace.preferences.appearance,
                        app.i18n.text(if app.preview().remote {
                            Key::DeploymentRemote
                        } else {
                            Key::DiffBefore
                        }),
                        side
                    ),
                    start..end,
                    lines
                ),
                space().height((count - end) as f32 * height),
            ])
            .width(width)
            .padding(iced::Padding {
                bottom: 12.,
                right: theme::CODE_SCROLLBAR_WIDTH,
                ..iced::Padding::ZERO
            }),
        )
        .id(side.scroll_id())
        .selection_dragging(preview.selection.dragging(side.into()))
        .wheel_scroll_scale(theme::CODE_WHEEL_SCROLL_SCALE)
        .direction(scrollable::Direction::Both {
            vertical: code::overview::scrollbar(),
            horizontal: scrollable::Scrollbar::default(),
        })
        .on_scroll(move |viewport| {
            let offset = viewport.absolute_offset();
            Message::DiffScrolled {
                id: preview.id,
                side,
                x: offset.x,
                y: offset.y,
            }
        })
        .style(theme::code_scroll)
        .width(Length::Fill)
        .height(Length::Fill);
        code::overview::view(
            scroll,
            document,
            &preview.folding,
            Some(side),
            code::overview::Layout {
                rows: count,
                row_height: height,
                viewport,
                content_width: width,
            },
        )
    })
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn line<'a>(
    app: &App,
    document: &'a Document,
    cell: &Cell,
    change: Option<LineChange>,
    side: Side,
    height: f32,
) -> Element<'a, Message> {
    let size = app.workspace.preferences.code_size as f32;
    let highlighted = app.preview().selection.highlights_line(
        document,
        side.into(),
        cell.number.saturating_sub(1),
    );
    let marker = change
        .map(|change| theme::line_change(change).resolve(&app.theme()))
        .unwrap_or(Color::TRANSPARENT);
    let spans = code::emphasized_spans(
        &document.lines[cell.index],
        &cell.emphasis,
        change
            .map(|change| theme::change_fill(theme::line_change(change), &app.theme(), 0.28))
            .unwrap_or(Color::TRANSPARENT),
        &app.theme(),
    );
    let code = code::selection::line(
        app,
        document,
        cell.index,
        side.into(),
        cell.number.saturating_sub(1),
        spans,
        size,
    );
    let mut row = Row::new()
        .spacing(8)
        .height(height)
        .width(Length::Fill)
        .push(
            container(space())
                .width(3)
                .height(height)
                .style(move |_| container::Style {
                    background: Some(marker.into()),
                    ..Default::default()
                }),
        );
    if app.workspace.preferences.line_numbers {
        row = row.push(
            text(cell.number)
                .size(size)
                .font(theme::selected_code_font(
                    app.workspace.preferences.code_font,
                ))
                .line_height(f32::from(app.workspace.preferences.code_line_height) / 100.)
                .style(theme::FAINT.text())
                .width(46)
                .align_x(Alignment::End),
        );
    }
    code::frozen_gutter::view(
        container(row.push(code))
            .width(Length::Fill)
            .id(format!("diff-line-{}-{}", side.index(), cell.number))
            .style(move |theme| {
                theme::source_row(
                    theme,
                    container::Style {
                        background: change.map(|change| {
                            theme::change_fill(theme::line_change(change), theme, 0.17).into()
                        }),
                        ..Default::default()
                    },
                    highlighted,
                )
            }),
        if app.workspace.preferences.line_numbers {
            theme::DIFF_GUTTER_WIDTH
        } else {
            theme::DIFF_MARKERS_WIDTH
        },
    )
}

struct Connectors<'a> {
    hunks: &'a [Hunk],
    row_height: f32,
    offset: f32,
}

impl<Message> canvas::Program<Message, Theme> for Connectors<'_> {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.width;
        let first = self
            .hunks
            .partition_point(|hunk| hunk.end() as f32 * self.row_height < self.offset);
        for hunk in self.hunks[first..]
            .iter()
            .take_while(|hunk| hunk.start as f32 * self.row_height < self.offset + bounds.height)
        {
            let top = hunk.start as f32 * self.row_height - self.offset;
            let left = top + hunk.lengths[0] as f32 * self.row_height;
            let right = top + hunk.lengths[1] as f32 * self.row_height;
            let path = Path::new(|path| {
                path.move_to(Point::new(0., top));
                path.line_to(Point::new(width, top));
                path.line_to(Point::new(width, right));
                path.bezier_curve_to(
                    Point::new(width * 0.55, right),
                    Point::new(width * 0.45, left),
                    Point::new(0., left),
                );
                path.close();
            });
            let color = theme::line_change(hunk.change).resolve(theme);
            frame.fill(
                &path,
                theme::change_fill(theme::line_change(hunk.change), theme, 0.17),
            );
            frame.stroke(
                &path,
                Stroke::default()
                    .with_width(1.)
                    .with_color(Color { a: 0.45, ..color }),
            );
        }
        for x in [0., width] {
            frame.stroke(
                &Path::line(Point::new(x, 0.), Point::new(x, bounds.height)),
                Stroke::default()
                    .with_width(1.)
                    .with_color(theme::LINE.resolve(theme)),
            );
        }
        vec![frame.into_geometry()]
    }
}
