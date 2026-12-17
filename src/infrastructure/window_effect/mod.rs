//! Configure native window effects.

mod macos;

pub(crate) use macos::{
    FullHeight, Zoom, align_controls, configure_resize, fade_for_exit, toggle_full_height,
};
