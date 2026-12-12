//! Show tab actions and the overflow list.

use crate::ui::theme::iced;
use crate::{
    app::{App, Message},
    ui::{context_menu, ellipsis, file_icons, theme, tooltip},
};
use iced::{
    Alignment, Element, Length, Size,
    widget::{Column, button, container, row, scrollable, text},
};
use std::path::Path;

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(point) = app.tabs.menu else {
        return crate::ui::context_menu::idle(base);
    };
    use crate::app::tabs::TabMenu;
    if app.tabs.menu_kind == TabMenu::Actions {
        return context_menu::overlay(
            base,
            point,
            Size::new(364., 280.),
            move || actions(app),
            Message::CloseTabMenu,
        );
    }
    let closed = app.tabs.menu_kind == TabMenu::Closed;
    let previews: Vec<_> = if closed {
        app.recently_closed().collect()
    } else {
        app.tabs
            .files
            .iter()
            .filter(|tab| !tab.title.is_empty())
            .collect()
    };
    let count = previews.len();
    if count == 0 {
        return crate::ui::context_menu::idle(base);
    }
    let height = (count as f32 * theme::TAB_MENU_ROW_HEIGHT).min(theme::TAB_MENU_MAX_HEIGHT);
    context_menu::overlay(
        base,
        point,
        Size::new(theme::TAB_MENU_WIDTH, height + 16.),
        move || {
            let mut files = Column::new();
            for preview in &previews {
                let filename = Path::new(&preview.title)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(&preview.title);
                let filename = if closed {
                    preview.title.as_str()
                } else {
                    filename
                };
                let label = if let Some(revision) = &preview.revision {
                    format!(
                        "{filename} · {}",
                        revision.chars().take(7).collect::<String>()
                    )
                } else {
                    filename.to_owned()
                };
                let hint = if let Some(revision) = &preview.revision {
                    format!("{}\n{revision}", preview.title)
                } else {
                    preview.title.clone()
                };
                files = files.push(tooltip::view(
                    container(
                        button(
                            row![
                                file_icons::file(Path::new(&preview.title)),
                                ellipsis::text(label, 13.)
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding(context_menu::ROW_PADDING)
                        .width(Length::Fill)
                        .height(theme::TAB_MENU_ROW_HEIGHT)
                        .style(theme::action(preview.id == app.preview().id))
                        .on_press(if closed {
                            Message::ReopenSelected(preview.id)
                        } else {
                            Message::SelectTab(preview.id)
                        }),
                    )
                    .id(format!("open-file-tab-{}", preview.id)),
                    text(hint).size(12),
                    tooltip::Position::Left,
                ));
            }
            scrollable(files)
                .spacing(4)
                .height(height)
                .width(Length::Fill)
                .style(theme::scroll)
                .into()
        },
        Message::CloseTabMenu,
    )
}

fn actions(app: &App) -> Element<'_, Message> {
    use crate::{
        app::search_everywhere::{Event, Scope},
        domain::shortcuts::Command,
        i18n::Key,
    };
    let item = |key, command: Option<Command>, action| {
        let mut line = row![
            text(app.i18n.text(key))
                .size(context_menu::TEXT_SIZE)
                .width(Length::Fill)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some(command) = command {
            line = line.push(
                text(app.workspace.preferences.shortcuts.binding(command).label())
                    .size(12)
                    .style(theme::MUTED.text()),
            );
        }
        context_menu::row(line).on_press_maybe(action)
    };
    let reopen = app.recently_closed().next().is_some();
    iced::widget::column![
        item(
            Key::RecentFiles,
            Some(Command::RecentFiles),
            Some(Message::SearchEverywhere(Event::Open(Scope::Recent)))
        ),
        item(
            Key::RecentLocations,
            Some(Command::RecentLocations),
            Some(Message::SearchEverywhere(Event::Open(Scope::Locations(
                false
            ))))
        ),
        item(
            Key::RecentlyClosedTabs,
            None,
            reopen.then_some(Message::ShowClosedTabs)
        ),
        item(
            Key::GoToFile,
            Some(Command::GoToFile),
            Some(Message::SearchEverywhere(Event::Open(Scope::Files)))
        ),
        context_menu::separator(),
        item(Key::CloseAllTabs, None, Some(Message::CloseTabs(false))),
        item(
            Key::CloseUnmodifiedTabs,
            None,
            app.tabs
                .files
                .iter()
                .any(|tab| app.unchanged_tab(tab))
                .then_some(Message::CloseTabs(true))
        ),
        item(
            Key::ReopenClosedTab,
            Some(Command::ReopenTab),
            reopen.then_some(Message::ReopenClosedTab)
        ),
        context_menu::separator(),
        item(Key::ConfigureTabs, None, Some(Message::ConfigureTabs))
    ]
    .spacing(3)
    .into()
}
