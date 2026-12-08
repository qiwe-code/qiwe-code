//! Keep the editor scroll position visible and draggable.

use crate::ui::theme::iced;
use crate::{
    app::{Message, editor::Event as EditorEvent},
    ui::theme,
};
use iced::{
    Point, Rectangle, Renderer, Theme, mouse,
    widget::{canvas, text_editor},
};

pub(super) struct Scrollbar<'a> {
    pub content: &'a text_editor::Content,
    pub tab: u64,
    pub axis: Axis,
}

#[derive(Clone, Copy)]
pub(super) enum Axis {
    Vertical { row_height: f32 },
    Horizontal,
}

impl Axis {
    fn along(self, point: Point) -> f32 {
        match self {
            Self::Vertical { .. } => point.y,
            Self::Horizontal => point.x,
        }
    }

    fn length(self, bounds: Rectangle) -> f32 {
        self.along(Point::new(bounds.width, bounds.height))
    }
}

impl Scrollbar<'_> {
    fn thumb(&self, bounds: Rectangle) -> Option<(Rectangle, f32, f32)> {
        let length = self.axis.length(bounds);
        let (visible, position, overflow) = self.content.with_editor(|editor| match self.axis {
            Axis::Vertical { row_height } => {
                let visible = (length - 2. * super::TEXT_PADDING).max(0.) / row_height;
                let scroll = editor.buffer().scroll();
                (
                    visible,
                    scroll.line as f32 + scroll.vertical / row_height,
                    self.content.line_count() as f32 - visible,
                )
            }
            Axis::Horizontal => {
                use iced::advanced::text::Editor as _;
                let (offset, maximum) = editor.horizontal_scroll();
                (editor.bounds().width, offset, maximum)
            }
        });
        if overflow <= 0. || length <= 0. || visible <= 0. {
            return None;
        }
        let handle = (length * visible / (visible + overflow)).max(28_f32.min(length / 2.));
        let offset = (length - handle) * (position / overflow).clamp(0., 1.);
        let thickness = theme::CODE_SCROLLBAR_THUMB_WIDTH;
        let rectangle = match self.axis {
            Axis::Vertical { .. } => Rectangle {
                x: (bounds.width - thickness) / 2.,
                y: offset,
                width: thickness,
                height: handle,
            },
            Axis::Horizontal => Rectangle {
                x: offset,
                y: (bounds.height - thickness) / 2.,
                width: handle,
                height: thickness,
            },
        };
        Some((rectangle, position, overflow))
    }
}

impl canvas::Program<Message, Theme> for Scrollbar<'_> {
    type State = Option<(u64, f32)>;

    fn mouse_interaction(
        &self,
        grabbed: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if grabbed.is_some_and(|(tab, _)| tab == self.tab) {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) && self.thumb(bounds).is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }

    fn update(
        &self,
        grabbed: &mut Self::State,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if matches!(
            event,
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                | canvas::Event::Window(iced::window::Event::Unfocused)
        ) {
            return grabbed.take().map(|_| canvas::Action::request_redraw());
        }
        let (thumb, current, overflow) = self.thumb(bounds)?;
        let start = self.axis.along(thumb.position());
        let handle = self.axis.length(thumb);
        let travel = self.axis.length(bounds) - handle;
        if travel <= 0. {
            return None;
        }
        let (offset, pressed) = match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let point = self.axis.along(cursor.position_in(bounds)?);
                let offset = if (start..=start + handle).contains(&point) {
                    point - start
                } else {
                    handle / 2.
                };
                *grabbed = Some((self.tab, offset));
                (offset, true)
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                (grabbed.filter(|(tab, _)| *tab == self.tab)?.1, false)
            }
            _ => return None,
        };
        let point = self.axis.along(cursor.position()?) - self.axis.along(bounds.position());
        let fraction = ((point - offset) / travel).clamp(0., 1.);
        let event = match self.axis {
            Axis::Vertical { .. } => EditorEvent::Action(
                self.tab,
                text_editor::Action::Scroll {
                    lines: (fraction * overflow.ceil() - current).round() as i32,
                },
            ),
            Axis::Horizontal => EditorEvent::HorizontalScroll(self.tab, fraction * overflow),
        };
        if !pressed
            && matches!(
                event,
                EditorEvent::Action(_, text_editor::Action::Scroll { lines: 0 })
            )
        {
            Some(canvas::Action::request_redraw().and_capture())
        } else {
            Some(canvas::Action::publish(Message::Editor(event)).and_capture())
        }
    }

    fn draw(
        &self,
        grabbed: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let Some((thumb, _, _)) = self.thumb(bounds) else {
            return vec![];
        };
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &canvas::Path::rounded_rectangle(
                Point::new(thumb.x, thumb.y),
                thumb.size(),
                theme.control_radius().into(),
            ),
            theme::scrollbar_thumb(
                theme,
                cursor.is_over(bounds) || grabbed.is_some_and(|(tab, _)| tab == self.tab),
            ),
        );
        vec![frame.into_geometry()]
    }
}
