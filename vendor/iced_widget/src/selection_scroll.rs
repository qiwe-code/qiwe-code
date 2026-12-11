//! Advance a text selection when its pointer stays at a viewport edge.

use crate::core::{
    Event, Point, Rectangle, Vector, mouse, time::Instant, window,
};

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EdgeScroll {
    position: Option<Point>,
    frame: Option<Instant>,
}

impl EdgeScroll {
    pub(crate) fn update(
        &mut self,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        dragging: bool,
        mut redraw: impl FnMut(),
    ) -> Option<(Vector, Point)> {
        if !dragging
            || matches!(
                event,
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                    | Event::Window(window::Event::Unfocused)
            )
        {
            *self = Self::default();
            return None;
        }
        if let Event::Mouse(mouse::Event::CursorMoved { position }) = event {
            let position = cursor.land().position().unwrap_or(*position);
            self.position = Some(position);
            if velocity(bounds, position) != Vector::ZERO {
                redraw();
            }
        }
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let position = self.position?;
        let velocity = velocity(bounds, position);
        if velocity == Vector::ZERO {
            self.frame = None;
            return None;
        }
        let elapsed = self.frame.replace(*now).map_or(1.0 / 60.0, |last| {
            now.saturating_duration_since(last).as_secs_f32().min(0.032)
        });
        let clamp = |value: f32, start: f32, extent: f32| {
            let inset = 2.0_f32.min(extent * 0.5);
            value.clamp(start + inset, start + extent - inset)
        };
        Some((
            velocity * elapsed,
            Point::new(
                clamp(position.x, bounds.x, bounds.width),
                clamp(position.y, bounds.y, bounds.height),
            ),
        ))
    }
}

fn velocity(bounds: Rectangle, position: Point) -> Vector {
    let speed = |position: f32, extent: f32| {
        let margin = 28.0_f32.min(extent * 0.5);
        if margin <= 0.0 {
            return 0.0;
        }
        let edge = (position - extent * 0.5).abs() - (extent * 0.5 - margin);
        let strength = (edge / (margin + 12.0)).clamp(0.0, 1.0);
        (position - extent * 0.5).signum() * 540.0 * strength.powi(2)
    };
    Vector::new(
        speed(position.x - bounds.x, bounds.width),
        speed(position.y - bounds.y, bounds.height),
    )
}
