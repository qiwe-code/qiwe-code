//! Present the selected terminal's plain text without forwarding input to its shell.

use super::{Event, icon_control};
use crate::{
    domain::{shortcuts::Command, workspace::Preferences},
    i18n::{I18n, Key},
    modules::terminal::state::{HistoryAction, history_id},
    ui::{
        context_menu, focus,
        icons::Icon,
        shortcuts,
        theme::{self, iced},
    },
};
use iced::{
    Alignment, Element, Length, keyboard,
    widget::{column, container, opaque, row, text, text_editor},
};

pub(super) fn view<'a>(
    i18n: &'a I18n,
    preferences: &Preferences,
    request: u64,
    content: &'a text_editor::Content,
    interactive: bool,
) -> Element<'a, Event> {
    let copy = preferences.shortcuts.binding(Command::Copy);
    let select_all = preferences.shortcuts.binding(Command::SelectAll);
    let editor = text_editor(content)
        .id(history_id(request))
        .on_action(move |action| Event::History(request, HistoryAction::Navigate(action)))
        .font(theme::selected_terminal_font(preferences.terminal_font))
        .size(f32::from(preferences.terminal_size))
        .line_height(text::LineHeight::Relative(
            f32::from(preferences.terminal_line_height) / 100.,
        ))
        .wrapping(text::Wrapping::WordOrGlyph)
        .height(Length::Fill)
        .key_binding(move |key| {
            use text_editor::{Binding, Status};
            if !interactive || !matches!(key.status, Status::Focused { .. }) {
                return None;
            }
            if shortcuts::matches(&select_all, &key.key, key.physical_key, key.modifiers) {
                return Some(Binding::SelectAll);
            }
            if shortcuts::matches(&copy, &key.key, key.physical_key, key.modifiers)
                || (!cfg!(target_os = "macos")
                    && key.modifiers == keyboard::Modifiers::CTRL | keyboard::Modifiers::SHIFT
                    && key.key.to_latin(key.physical_key) == Some('c'))
            {
                return Some(Binding::Copy);
            }
            Binding::from_key_press(key)
                .filter(|b| matches!(b, Binding::Move(_) | Binding::Select(_)))
        })
        .style(theme::code_editor);
    let close = Event::History(request, HistoryAction::Close);
    let footer = row![
        text(i18n.text(Key::TerminalHistorySnapshot))
            .size(12)
            .width(Length::Fill),
        icon_control(
            i18n,
            Icon::Close,
            Key::Dismiss,
            format!("terminal-history-close-{request}"),
            close.clone()
        ),
    ]
    .align_y(Alignment::Center)
    .padding([2, 8]);
    let panel = context_menu::on_focused_key(
        container(column![editor, footer])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(theme::surface),
        move |event| match event {
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                modifiers,
                ..
            } if interactive && modifiers.is_empty() => Some(close.clone()),
            _ => None,
        },
    );
    opaque(if interactive {
        focus::toolbar(panel)
    } else {
        panel
    })
}
