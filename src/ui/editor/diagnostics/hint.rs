//! Render wrapped diagnostic text in editor coordinates with the native text renderer.

use super::{Underlines, severity};
use crate::{
    domain::language::Diagnostic,
    i18n::{I18n, Language},
    ui::{theme, theme::iced},
};
use iced::{
    Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer,
        text::{self, Paragraph as _, Renderer as _},
        widget::{Id, Operation, Tree, tree},
    },
    alignment, mouse,
};
use std::cell::RefCell;

const EDGE: f32 = 4.;
const GAP: f32 = 5.;
const INSET: f32 = 12.;
const LINE: f32 = 18.;
const MAX_WIDTH: f32 = 460.;
const HEADER_ICON: f32 = 7.;
const HEADER_INDENT: f32 = 14.;
const BODY_GAP: f32 = 6.;
const FOOTER_GAP: f32 = 8.;
const FOOTER_RULE: f32 = 1.;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

pub(super) struct Hover<'a> {
    pub(super) layer: Underlines<'a>,
    pub(super) i18n: &'a I18n,
}

struct Card {
    index: usize,
    diagnostic: Diagnostic,
    language: Language,
    anchor: Rectangle,
    width: f32,
    font: Font,
    label: String,
    header: Paragraph,
    message: Paragraph,
    origin: Option<(String, Paragraph)>,
    bounds: Rectangle,
    offset: f32,
    overflow: f32,
}

impl Card {
    fn new(
        index: usize,
        diagnostic: &Diagnostic,
        i18n: &I18n,
        anchor: Rectangle,
        width: f32,
        font: Font,
    ) -> Self {
        let label = i18n.text(severity(diagnostic.severity).0);
        let header = paragraph(
            &label,
            (width - HEADER_INDENT).max(1.),
            theme::semibold(),
            12.,
            16.,
        );
        let message = paragraph(&diagnostic.message, width, font, 13., LINE);
        let origin = diagnostic.origin().map(|value| {
            let line = paragraph(&value, width, font, 11., 15.);
            (value, line)
        });
        Self {
            index,
            diagnostic: diagnostic.clone(),
            language: i18n.language(),
            anchor,
            width,
            font,
            label,
            header,
            message,
            origin,
            bounds: Rectangle::default(),
            offset: 0.,
            overflow: 0.,
        }
    }

    fn message_top(&self) -> f32 {
        self.header.min_height().ceil() + BODY_GAP
    }

    fn footer_top(&self) -> f32 {
        self.message_top() + self.message.min_height().ceil() + FOOTER_GAP
    }

    fn origin_top(&self) -> f32 {
        self.footer_top() + FOOTER_RULE + FOOTER_GAP
    }

    fn position(&mut self, pane: Rectangle) {
        let mut width = self
            .message
            .min_width()
            .max(self.header.min_width() + HEADER_INDENT);
        let mut content_height = self.message_top() + self.message.min_height().ceil();
        if let Some((_, origin)) = &self.origin {
            width = width.max(origin.min_width());
            content_height = self.origin_top() + origin.min_height().ceil();
        }
        let width = (width.ceil() + 2. * INSET).min(pane.width);
        let requested = content_height + 2. * INSET;
        let above = (self.anchor.y - GAP - pane.y).max(0.);
        let below = (pane.y + pane.height - self.anchor.y - self.anchor.height - GAP).max(0.);
        let place_below = below >= requested || below >= above;
        let available = if place_below { below } else { above };
        // In a short pane the card may cover its anchor to keep the message readable.
        let height = requested
            .min(available.max(self.message_top() + LINE + 2. * INSET))
            .min(pane.height);
        let y = if place_below {
            self.anchor.y + self.anchor.height + GAP
        } else {
            self.anchor.y - GAP - height
        };
        self.bounds = Rectangle {
            x: self
                .anchor
                .x
                .clamp(pane.x, (pane.x + pane.width - width).max(pane.x)),
            y: y.clamp(pane.y, (pane.y + pane.height - height).max(pane.y)),
            width,
            height,
        };
        self.overflow = (requested - height).max(0.);
        self.offset = self.offset.clamp(0., self.overflow);
    }

    fn draw(&self, renderer: &mut Renderer, theme: &Theme, viewport: Rectangle) {
        let style = theme::notification(theme);
        let accent = severity(self.diagnostic.severity).1.resolve(theme);
        let inner = self.bounds.shrink(INSET);
        let top = inner.y - self.offset;
        renderer.with_layer(viewport, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: self.bounds,
                    border: style.border,
                    shadow: style.shadow,
                    ..Default::default()
                },
                theme::ELEVATED.resolve(theme),
            );
            renderer.fill_paragraph(
                &self.header,
                Point::new(inner.x + HEADER_INDENT, top),
                accent,
                inner,
            );
            renderer.fill_paragraph(
                &self.message,
                Point::new(inner.x, top + self.message_top()),
                theme::TEXT.resolve(theme),
                inner,
            );
            renderer.with_layer(inner, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: inner.x,
                            y: top + (16. - HEADER_ICON) / 2.,
                            width: HEADER_ICON,
                            height: HEADER_ICON,
                        },
                        border: iced::Border {
                            radius: (HEADER_ICON / 2.).into(),
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    accent,
                );
                if self.origin.is_some() {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds: Rectangle {
                                x: inner.x,
                                y: top + self.footer_top(),
                                width: inner.width,
                                height: FOOTER_RULE,
                            },
                            ..Default::default()
                        },
                        theme::LINE.resolve(theme),
                    );
                }
            });
            if let Some((_, origin)) = &self.origin {
                renderer.fill_paragraph(
                    origin,
                    Point::new(inner.x, top + self.origin_top()),
                    theme::MUTED.resolve(theme),
                    inner,
                );
            }
            if self.overflow > 0. {
                let track = inner.height;
                let thumb = (track * track / (track + self.overflow)).max(8.).min(track);
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: self.bounds.x + self.bounds.width - 5.,
                            y: inner.y + (track - thumb) * self.offset / self.overflow,
                            width: 2.,
                            height: thumb,
                        },
                        ..Default::default()
                    },
                    theme::MUTED.resolve(theme),
                );
            }
        });
    }
}

fn paragraph(content: &str, width: f32, font: Font, size: f32, line: f32) -> Paragraph {
    Paragraph::with_text(text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size: size.into(),
        line_height: text::LineHeight::Absolute(line.into()),
        font,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::WordOrGlyph,
    })
}

type State = RefCell<Option<Card>>;

impl<M> Widget<M, Theme, Renderer> for Hover<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                shell.request_redraw()
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let mut state = tree.state.downcast_ref::<State>().borrow_mut();
                if let Some(card) = state.as_mut()
                    && card.overflow > 0.
                    && cursor.is_over(card.bounds)
                {
                    let y = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => y * LINE,
                        mouse::ScrollDelta::Pixels { y, .. } => *y,
                    };
                    card.offset = (card.offset - y).clamp(0., card.overflow);
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let mut state = tree.state.downcast_ref::<State>().borrow_mut();
        let Some(pane) = bounds.intersection(viewport).map(|rect| rect.shrink(EDGE)) else {
            *state = None;
            return;
        };
        let width = pane.width.min(MAX_WIDTH) - 2. * INSET;
        if width < 1. || pane.height <= 2. * INSET || !cursor.is_over(pane) {
            *state = None;
            return;
        }
        let Some(pointer) = cursor.position_in(bounds) else {
            return;
        };
        let held = state
            .as_ref()
            .filter(|card| cursor.is_over(card.bounds.expand(GAP)))
            .map(|card| (card.index, card.anchor));
        let y = held.map_or(pointer.y, |(_, anchor)| anchor.center_y() - bounds.y);
        let mut hit = None;
        self.layer.regions(Some(y), |index, local| {
            let anchor = local + Vector::new(bounds.x, bounds.y);
            if cursor.is_over(anchor) || held == Some((index, anchor)) {
                hit = Some((index, anchor));
            }
        });
        let Some((index, anchor)) = hit else {
            *state = None;
            return;
        };
        let diagnostic = &self.layer.diagnostics[index];
        if diagnostic.message.is_empty() {
            *state = None;
            return;
        }
        let font = theme::font();
        let unchanged = state.as_ref().is_some_and(|card| {
            card.index == index
                && card.diagnostic == *diagnostic
                && card.language == self.i18n.language()
                && card.width == width
                && card.font == font
        });
        if !unchanged {
            *state = Some(Card::new(index, diagnostic, self.i18n, anchor, width, font));
        }
        let Some(card) = state.as_mut() else { return };
        card.anchor = anchor;
        card.position(pane);
        card.draw(renderer, theme, *viewport);
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        _: Layout<'_>,
        _: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(card) = tree.state.downcast_ref::<State>().borrow().as_ref() {
            operation.container(Some(&Id::new("editor-diagnostic-hover")), card.bounds);
            operation.traverse(&mut |operation| {
                let inner = card.bounds.shrink(INSET);
                let top = inner.y - card.offset;
                let mut text = |id, value: &str, y, height| {
                    if let Some(visible) = inner.intersection(&Rectangle {
                        x: inner.x,
                        y,
                        width: inner.width,
                        height,
                    }) {
                        operation.text(Some(&Id::new(id)), visible, value);
                    }
                };
                text(
                    "editor-diagnostic-severity",
                    &card.label,
                    top,
                    card.header.min_height(),
                );
                text(
                    "editor-diagnostic-message",
                    &card.diagnostic.message,
                    top + card.message_top(),
                    card.message.min_height(),
                );
                if let Some((value, origin)) = &card.origin {
                    text(
                        "editor-diagnostic-origin",
                        value,
                        top + card.origin_top(),
                        origin.min_height(),
                    );
                }
            });
        }
    }
}
