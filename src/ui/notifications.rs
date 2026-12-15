//! Show operation results above the workspace without changing its layout.

use crate::ui::theme::iced;
mod motion;

use crate::ui::presentation::IconButton;
use crate::ui::tooltip;
use crate::{
    app::notifications::{Event, Kind, State},
    i18n::{I18n, Key},
    ui::{
        context_menu, ellipsis,
        focus::{self, KeyboardButton},
        icons::{Icon, icon},
        modal, theme,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{
        column, container, keyed_column, mouse_area, opaque, progress_bar, row, scrollable, stack,
        text,
    },
};

pub(crate) fn overlay<'a, Message: Clone + 'a>(
    state: &'a State,
    i18n: &'a I18n,
    base: Element<'a, Message>,
    on_event: fn(Event) -> Message,
) -> Element<'a, Message> {
    let base = cards(state, i18n, base, on_event);
    if !state.open {
        return context_menu::idle(base);
    }
    modal::bounded_overlay(
        base,
        move |available| {
            let mut entries = Vec::new();
            for entry in &state.history {
                let (symbol, tone) = match entry.kind {
                    Kind::Success => (Icon::Check, theme::GREEN),
                    Kind::Error => (Icon::Warning, theme::RED),
                };
                let mut body = column![text(i18n.text(entry.message)).size(14)].spacing(4);
                if let Some(context) = &entry.context {
                    body = body.push(text(context).size(13).style(theme::MUTED.text()));
                }
                let dismiss = IconButton::Small.keyboard_view(
                    format!("remove-notification-{}", entry.id),
                    i18n,
                    Icon::Close,
                    Key::Dismiss,
                    Some(on_event(Event::Remove(entry.id))),
                );
                entries.push((
                    entry.id,
                    container(
                        row![icon(symbol, tone), body.width(Length::Fill), dismiss].spacing(10),
                    )
                    .padding(8)
                    .id(format!("history-entry-{}", entry.id))
                    .into(),
                ));
            }
            let mut content = modal::content(i18n.text(Key::NotificationHistory));
            let mut actions = modal::actions();
            if entries.is_empty() {
                content = content.push(text(i18n.text(Key::NoNotifications)).size(14));
            } else {
                content = content.push(
                    container(focus::reading(
                        "history-list",
                        scrollable(keyed_column(entries)).style(theme::scroll),
                    ))
                    .max_height((available - 100.).max(0.)),
                );
                actions = actions.push(
                    theme::text_button(i18n.text(Key::ClearNotifications))
                        .keyboard_action("history-clear", on_event(Event::Clear)),
                );
            }
            content
                .push(
                    actions.push(
                        theme::text_button(i18n.text(Key::CloseNotifications))
                            .style(theme::primary)
                            .keyboard_action("history-close", on_event(Event::Close)),
                    ),
                )
                .into()
        },
        580.,
        on_event(Event::Close),
    )
}

fn cards<'a, Message: Clone + 'a>(
    state: &'a State,
    i18n: &'a I18n,
    base: Element<'a, Message>,
    on_event: fn(Event) -> Message,
) -> Element<'a, Message> {
    if state.items.is_empty() {
        return stack![base].into();
    }
    let mut items = Vec::new();
    for item in &state.items {
        let (symbol, tone) = match item.kind {
            Kind::Success => (Icon::Check, theme::GREEN),
            Kind::Error => (Icon::Warning, theme::RED),
        };
        let mut content = column![text(i18n.text(item.message)).size(13)].spacing(6);
        if let Some(context) = &item.context {
            content = content.push(tooltip::view(
                container(ellipsis::text(context.as_str(), 12.)).style(|theme| container::Style {
                    text_color: Some(theme::MUTED.resolve(theme)),
                    ..Default::default()
                }),
                text(context).size(12),
                tooltip::Position::Top,
            ));
        }
        let close = tooltip::view(
            container(IconButton::Inline(26.).button(
                Icon::Close,
                Some(on_event(Event::Dismiss(item.id))),
                false,
            ))
            .id(format!("notification-close-{}", item.id)),
            text(i18n.text(Key::Dismiss)).size(12),
            tooltip::Position::Top,
        );
        let (slide, space) = state.motion(item);
        let card = mouse_area(
            container(
                column![
                    row![icon(symbol, tone), content.width(Length::Fill), close]
                        .spacing(10)
                        .align_y(Alignment::Start),
                    progress_bar(0.0..=1.0, state.remaining(item))
                        .girth(3)
                        .style(move |theme| theme::notification_progress(theme, tone)),
                ]
                .spacing(10),
            )
            .id(format!("notification-{}", item.id))
            .padding(theme::NOTIFICATION_PADDING)
            .width(Length::Fill)
            .style(theme::notification),
        )
        .on_enter(on_event(Event::Hover(item.id, true)))
        .on_exit(on_event(Event::Hover(item.id, false)));
        items.push((
            item.id,
            motion::card(card.into(), slide, space, state.closing(item)),
        ));
    }
    let items = container(opaque(keyed_column(items)))
        .id("notifications")
        .width(theme::NOTIFICATION_WIDTH);
    stack![
        base,
        container(items)
            .padding(theme::NOTIFICATION_INSET)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End)
    ]
    .into()
}
