//! Give each image a focusable viewport with its own zoom and scrolling.

use crate::{
    app::{
        Message,
        tabs::{ImageZoom, image_scroll_id},
    },
    ui::{
        context_menu, focus,
        theme::{self, iced},
    },
};
use iced::{
    ContentFit, Element, Length, Size,
    keyboard::{
        self, Key, Modifiers,
        key::{Code, Named, Physical},
    },
    widget::{container, image, responsive, scrollable},
};

fn zoom_key(event: &keyboard::Event) -> Option<ImageZoom> {
    let keyboard::Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if !modifiers.is_empty() && *modifiers != Modifiers::SHIFT {
        return None;
    }
    match key {
        Key::Character(value) if value == "+" || value == "=" => Some(ImageZoom::In),
        _ if modifiers.shift() => None,
        Key::Character(value) if value == "-" => Some(ImageZoom::Out),
        Key::Character(value) if value == "0" => Some(ImageZoom::Reset),
        Key::Named(Named::Backspace) => Some(ImageZoom::Reset),
        _ => match physical_key {
            Physical::Code(Code::Equal | Code::NumpadAdd) => Some(ImageZoom::In),
            Physical::Code(Code::Minus | Code::NumpadSubtract) => Some(ImageZoom::Out),
            Physical::Code(Code::Digit0 | Code::Numpad0) => Some(ImageZoom::Reset),
            _ => None,
        },
    }
}

pub(super) fn view(id: u64, handle: &image::Handle, zoom: i8) -> Element<'_, Message> {
    let viewport = responsive(move |area| {
        let natural = match handle {
            image::Handle::Rgba { width, height, .. } => Size::new(*width as f32, *height as f32),
            _ => area,
        };
        let size = ContentFit::ScaleDown.fit(natural, area) * 1.25_f32.powi(i32::from(zoom));
        let picture = image(handle.clone())
            .content_fit(if zoom == 0 {
                ContentFit::ScaleDown
            } else {
                ContentFit::Contain
            })
            .width(size.width)
            .height(size.height);
        let centered = container(container(picture).id("image-content"))
            .center_x(area.width.max(size.width))
            .center_y(area.height.max(size.height));
        scrollable(centered)
            .direction(scrollable::Direction::Both {
                horizontal: scrollable::Scrollbar::default(),
                vertical: scrollable::Scrollbar::default(),
            })
            .id(image_scroll_id(id))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::scroll)
            .into()
    });
    let content = container(viewport).padding(16).center(Length::Fill);
    focus::panel(context_menu::on_focused_key(
        focus::reading(format!("image-preview-{id}"), content),
        move |event| Some(Message::ZoomImage(id, zoom_key(event)?)),
    ))
}

#[cfg(test)]
mod tests;
