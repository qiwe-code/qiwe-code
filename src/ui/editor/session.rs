//! Common keyboard behavior for the debugger, project commands and tests.
use super::{App, Element, Event, Message, container, iced, text, theme};
use crate::ui::{context_menu, focus};
use iced::{keyboard, widget::scrollable};

pub(super) fn panel<'a>(
    content: impl Into<Element<'a, Message>>,
    first: &'static str,
) -> Element<'a, Message> {
    context_menu::on_focused_key(focus::primary_field(content, first), |event| {
        if let keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            modifiers,
            ..
        } = event
            && modifiers.is_empty()
        {
            return Some(Message::Editor(Event::FocusSource));
        }
        None
    })
}

pub(super) fn output<'a>(app: &App, id: &'static str, value: &'a str) -> Element<'a, Message> {
    focus::reading(
        id,
        container(scrollable(
            text(value.trim_end())
                .font(theme::selected_code_font(
                    app.workspace.preferences.code_font,
                ))
                .size(12),
        ))
        .max_height(124),
    )
}
