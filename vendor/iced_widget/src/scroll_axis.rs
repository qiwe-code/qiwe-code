//! Keep sideways drift out of vertical code scrolling.
use crate::core::{mouse::ScrollDelta, time::Instant};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ScrollAxis {
    last: Option<Instant>,
    pending: f32,
    horizontal: bool,
}

impl ScrollAxis {
    pub(crate) fn filter(
        &mut self,
        delta: ScrollDelta,
        shift: bool,
    ) -> ScrollDelta {
        let (x, y) = match delta {
            ScrollDelta::Lines { x, y } | ScrollDelta::Pixels { x, y } => {
                (x, y)
            }
        };
        let pixels = matches!(delta, ScrollDelta::Pixels { .. });
        let now = Instant::now();
        if !pixels
            || shift
            || self.last.is_none_or(|last| {
                now.saturating_duration_since(last) > Duration::from_millis(150)
            })
        {
            *self = Self::default();
        }
        // Shift can arrive already mapped to X by the operating system.
        let (x, y) = if shift {
            (if x == 0.0 { y } else { x }, 0.0)
        } else if x.abs() <= y.abs() * if self.horizontal { 1.0 } else { 1.5 } {
            self.horizontal = false;
            self.pending = 0.0;
            (0.0, y)
        } else if !pixels || self.horizontal {
            (x, 0.0)
        } else {
            // Accumulate only consecutive, predominantly sideways samples.
            self.pending += x;
            if self.pending.abs() >= 5.0 {
                self.horizontal = true;
                (std::mem::take(&mut self.pending), 0.0)
            } else {
                (0.0, 0.0)
            }
        };
        if pixels {
            self.last = Some(now);
            ScrollDelta::Pixels { x, y }
        } else {
            ScrollDelta::Lines { x, y }
        }
    }
}
