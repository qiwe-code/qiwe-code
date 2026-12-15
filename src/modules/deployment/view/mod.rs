use crate::ui::focus::{self, KeyboardButton};
use crate::ui::theme::iced;
mod settings;

pub(crate) use settings::{connections_view, profiles_view, settings_dialog};

use super::{
    Operation,
    state::{Event, State},
};
use crate::ui::presentation::IconButton;
use crate::{
    domain::deployment::{Connections, Error, Profile},
    i18n::{I18n, Key},
    ui::{
        context_menu, ellipsis, file_icons,
        icons::{Icon, icon, sized_icon},
        presentation::divider,
        theme,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{Column, button, column, container, mouse_area, row, scrollable, space, text},
};
use std::path::Path;

pub(crate) fn error_key(error: &Error) -> Key {
    match error {
        Error::Configuration => Key::DeploymentConfigurationError,
        Error::Mapping => Key::DeploymentMappingError,
        Error::Excluded => Key::DeploymentExcludedError,
        Error::Access => Key::DeploymentAccessError,
        Error::Connection => Key::DeploymentConnectionError,
        Error::Credentials => Key::DeploymentCredentialsError,
        Error::HostUnknown(_) => Key::DeploymentUnknownHost,
        Error::HostChanged => Key::DeploymentHostChanged,
        Error::Cancelled => Key::DeploymentCancelled,
        Error::TooLarge => Key::DeploymentTooLarge,
        Error::Binary => Key::DeploymentBinary,
        Error::Overwrite => Key::DeploymentOverwrite,
        Error::Changed => Key::DeploymentChanged,
        Error::Unsupported => Key::DeploymentUnsupported,
    }
}

fn action<'a>(i18n: &I18n, key: Key, event: Event) -> Element<'a, Event> {
    theme::compact_button(i18n.text(key)).keyboard_action(format!("deployment-{key:?}"), event)
}

pub(super) fn status<'a>(
    state: &State,
    i18n: &I18n,
    confirmation: Option<crate::ui::modal::Confirmation<Event>>,
) -> Element<'a, Event> {
    let mut content = column![].spacing(8);
    if !state.operation_name.is_empty() {
        content = content.push(
            text(state.operation_name.clone())
                .size(13)
                .font(theme::semibold()),
        );
    }
    if let Some(key) = state.operation_label {
        content = content.push(text(i18n.text(key)).size(13));
    }
    if !state.operation_path.is_empty() {
        content = content.push(
            text(state.operation_path.clone())
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    if state.queued() > 0 {
        let mut args = crate::i18n::FluentArgs::new();
        args.set("count", state.queued());
        content = content.push(text(i18n.format(Key::DeploymentQueued, &args)).size(12));
    }
    if state.busy {
        content = content.push(text(i18n.text(Key::DeploymentWorking)).size(13));
        let bytes = state
            .progress
            .bytes
            .load(std::sync::atomic::Ordering::Relaxed);
        let files = state
            .progress
            .files
            .load(std::sync::atomic::Ordering::Relaxed);
        content = content.push(
            row![
                text(i18n.text(Key::DeploymentFiles)).size(12),
                text(files.to_string()).size(12),
                text(i18n.text(Key::DeploymentBytes)).size(12),
                text(bytes.to_string()).size(12)
            ]
            .spacing(6),
        );
        content = content.push(action(i18n, Key::DeploymentCancel, Event::Cancel));
    } else if let Some(error) = &state.error {
        content = content.push(text(i18n.text(error_key(error))).size(13));
        match error {
            Error::HostUnknown(fingerprint) => {
                content = content.push(text(fingerprint.clone()).size(12));
                content = content.push(
                    row![
                        action(i18n, Key::DeploymentTrust, Event::TrustHost),
                        action(i18n, Key::DeploymentCancel, Event::Cancel)
                    ]
                    .spacing(6),
                );
            }
            Error::Overwrite => {
                let mut accept = Event::ConfirmDownload;
                if let Some(confirmation) = confirmation {
                    content = content.push(confirmation.checkbox(i18n, true));
                    accept = confirmation.accept(accept);
                }
                content = content.push(
                    row![
                        theme::compact_button(i18n.text(Key::DeploymentReplace))
                            .style(theme::danger)
                            .keyboard_action("deployment-overwrite", accept),
                        action(i18n, Key::DeploymentCancel, Event::Cancel)
                    ]
                    .spacing(6),
                )
            }
            Error::Configuration | Error::Mapping => {
                content = content.push(action(i18n, Key::DeploymentSettings, Event::Settings))
            }
            Error::HostChanged | Error::Excluded => {}
            _ => content = content.push(action(i18n, Key::DeploymentRetry, Event::Retry)),
        }
    } else if let Some(key) = state.status {
        content = content.push(text(i18n.text(key)).size(13));
    }
    content.into()
}

fn tree<'a>(state: &'a State, root: &str, depth: u16) -> Element<'a, Event> {
    let mut content = Column::new().spacing(2);
    if depth > 64 {
        return content.into();
    }
    if let Some(entries) = state.tree.get(root) {
        for entry in entries {
            if state.browsing && (!entry.directory || entry.symlink) {
                continue;
            }
            let expanded = state.expanded.contains(&entry.path);
            let marker: Element<'_, Event> = if entry.directory && !entry.symlink {
                button(container(file_icons::chevron(expanded)).center(16.))
                    .padding(0)
                    .style(theme::action(false))
                    .on_press(Event::Folder(entry.path.clone()))
                    .into()
            } else {
                space().width(16).into()
            };
            let symbol = if entry.symlink {
                sized_icon(Icon::External, theme::MUTED, 16.)
            } else if entry.directory {
                file_icons::folder(expanded, false)
            } else {
                file_icons::file(Path::new(&entry.name))
            };
            let entry_row = row![
                marker,
                symbol,
                ellipsis::text(&entry.name, theme::FILE_TREE_TEXT_SIZE),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            let selected = state
                .selected
                .as_ref()
                .is_some_and(|selected| selected.path == entry.path);
            let line = container(entry_row)
                .center_y(theme::FILE_TREE_ROW_HEIGHT)
                .padding([0, 4])
                .width(Length::Fill)
                .style(if selected {
                    theme::badge
                } else {
                    theme::surface
                });
            let line: Element<'_, Event> = if entry.symlink {
                line.into()
            } else {
                let action = if entry.directory {
                    Event::Folder(entry.path.clone())
                } else {
                    Event::Run(Operation::Preview(entry.path.clone()))
                };
                let line = mouse_area(line)
                    .on_press(Event::Select(entry.clone()))
                    .on_double_click(action.clone());
                let line = focus::tree_row(
                    format!("remote:{}", entry.path),
                    line,
                    action,
                    usize::from(depth),
                    entry.directory.then_some(expanded),
                    Some(Event::Select(entry.clone())),
                );
                if state.browsing {
                    line
                } else {
                    context_menu::trigger(line, move |point| Event::Menu(entry.clone(), point))
                }
            };
            content = content
                .push(container(line).padding(iced::Padding::ZERO.left(f32::from(depth) * 14.)));
            if entry.directory && state.expanded.contains(&entry.path) {
                content = content.push(tree(state, &entry.path, depth + 1));
            }
        }
    }
    content.into()
}

pub(crate) fn panel<'a>(
    state: &'a State,
    settings: &'a Connections,
    profiles: &'a [Profile],
    project: Option<&Path>,
    i18n: &'a I18n,
) -> Element<'a, Event> {
    let active = state.active_profile(profiles, project);
    let control = |symbol, key, event| {
        IconButton::Inline(26.).keyboard_view(
            format!("deployment-panel-{key:?}"),
            i18n,
            symbol,
            key,
            Some(event),
        )
    };
    let heading = row![
        ellipsis::text_with_font(i18n.text(Key::Deployment), 13., theme::semibold()),
        control(Icon::Settings, Key::DeploymentSettings, Event::Settings),
        container(control(Icon::Minus, Key::HidePanel, Event::Toggle)).id("deployment-hide"),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let mut view = column![
        container(focus::toolbar(heading))
            .id("deployment-panel-header")
            .height(theme::FILE_PANEL_HEADER_HEIGHT)
            .width(Length::Fill)
            .padding([0., theme::FILE_PANEL_CONTENT_INSET])
            .align_y(Alignment::Center),
        divider()
    ];

    let Some(profile) = active else {
        return view
            .push(
                container(
                    column![
                        text(i18n.text(Key::DeploymentEmpty))
                            .size(13)
                            .style(theme::MUTED.text()),
                        theme::text_button(i18n.text(Key::DeploymentSettings))
                            .style(theme::primary)
                            .on_press(Event::Settings),
                    ]
                    .spacing(10),
                )
                .width(Length::Fill)
                .padding(12),
            )
            .height(Length::Fill)
            .into();
    };

    let connection = settings
        .connections
        .iter()
        .find(|connection| connection.id == profile.connection);
    let controls = row![
        container(settings::profile_selector(profiles, active, project))
            .id("deployment-server-selector")
            .width(Length::Fill),
        control(Icon::Refresh, Key::DeploymentRefresh, Event::Refresh),
        control(
            Icon::CollapseLines,
            Key::DeploymentCollapseAll,
            Event::CollapseAll
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let mut location = row![
        sized_icon(Icon::Folder, theme::MUTED, 14.),
        ellipsis::text(&profile.root, 12.)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if let Some(connection) = connection {
        location = location.push(
            container(ellipsis::compact_text(&connection.name, 11.))
                .max_width(100)
                .padding([3, 6])
                .style(theme::badge),
        );
    }
    let browser = scrollable(
        container(tree(state, &profile.root, 0))
            .padding(theme::FILE_PANEL_CONTENT_INSET)
            .width(Length::Fill),
    )
    .id("deployment-file-browser")
    .height(Length::Fill)
    .width(Length::Fill)
    .style(theme::scroll);
    view = view
        .push(
            container(focus::toolbar(column![controls, location].spacing(7)))
                .width(Length::Fill)
                .padding(theme::FILE_PANEL_CONTENT_INSET),
        )
        .push(divider())
        .push(context_menu::window_anchor(
            focus::file_list(browser.into(), false),
            |event, point| match event {
                Event::Menu(entry, _) => Event::Menu(entry, point),
                event => event,
            },
        ));
    view.height(Length::Fill).into()
}

pub(crate) fn activity<'a>(state: &'a State, i18n: &'a I18n) -> Element<'a, Event> {
    let key = if state.busy {
        state.operation_label.unwrap_or(Key::DeploymentWorking)
    } else if let Some(error) = &state.error {
        error_key(error)
    } else {
        state.status.unwrap_or(Key::DeploymentComplete)
    };
    let mut controls = row![
        button(
            row![
                icon(Icon::Server, theme::MUTED),
                text(i18n.text(key)).size(12).wrapping(text::Wrapping::None),
                crate::ui::ellipsis::compact_text(state.operation_name.as_str(), 12.)
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        )
        .padding([4, 8])
        .style(theme::action(state.activity_expanded))
        .keyboard_action("activity-toggle", Event::ToggleActivity)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if state.busy {
        let bytes = state
            .progress
            .bytes
            .load(std::sync::atomic::Ordering::Relaxed);
        controls = controls
            .push(text(format!("{bytes}")).size(12))
            .push(text(i18n.text(Key::DeploymentBytes)).size(12))
            .push(
                IconButton::Inline(28.)
                    .button(Icon::Close, Some(Event::Cancel), false)
                    .keyboard_action("activity-cancel", Event::Cancel),
            );
    }
    container(focus::toolbar(controls))
        .id("background-activity")
        .max_width(440)
        .clip(true)
        .into()
}

pub(crate) fn activity_details<'a>(
    state: &'a State,
    i18n: &'a I18n,
    confirmation: Option<crate::ui::modal::Confirmation<Event>>,
) -> Element<'a, Event> {
    column![
        row![
            text(i18n.text(Key::Deployment))
                .size(14)
                .font(theme::semibold())
                .width(Length::Fill),
            IconButton::Inline(28.).keyboard_view(
                "deployment-dismiss",
                i18n,
                Icon::Close,
                Key::DeploymentClose,
                Some(Event::DismissActivity)
            )
        ]
        .align_y(Alignment::Center),
        divider(),
        status(state, i18n, confirmation)
    ]
    .spacing(10)
    .into()
}

pub(crate) fn overlay<'a, Message: Clone + 'a>(
    state: &'a State,
    i18n: &'a I18n,
    base: Element<'a, Message>,
    profiles: &'a [Profile],
    project: Option<&'a Path>,
    map: impl Fn(Event) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let Some(entry) = &state.menu else {
        return context_menu::idle(base);
    };
    context_menu::overlay(
        base,
        state.menu_point,
        iced::Size::new(
            280. + context_menu::ICON_COLUMN_WIDTH,
            if entry.directory { 135. } else { 265. },
        ),
        move || {
            let mapped = state
                .active_profile(profiles, project)
                .is_some_and(|profile| profile.to_local(&entry.path).is_ok());
            let command = |key, event, enabled: bool| {
                context_menu::action(key, i18n.text(key)).on_press_maybe(enabled.then_some(event))
            };
            let mut actions = column![
                command(
                    Key::DeploymentUpload,
                    Event::RemoteUpload(entry.path.clone()),
                    mapped
                ),
                command(
                    Key::DeploymentDownload,
                    Event::Run(Operation::Download(entry.path.clone(), false)),
                    mapped
                ),
            ]
            .spacing(4);
            if !entry.directory {
                actions = actions
                    .push(command(
                        Key::DeploymentCompareLocal,
                        Event::RemoteCompare(entry.path.clone()),
                        mapped,
                    ))
                    .push(command(
                        Key::DeploymentOpenLocal,
                        Event::OpenLocal(entry.path.clone()),
                        mapped,
                    ))
                    .push(command(
                        Key::DeploymentOpenRemote,
                        Event::Run(Operation::Preview(entry.path.clone())),
                        true,
                    ));
            }
            actions = actions.push(command(
                Key::CopyAbsolutePath,
                Event::CopyRemotePath(entry.path.clone()),
                true,
            ));
            Element::from(actions).map(map)
        },
        map(Event::DismissMenu),
    )
}

pub(crate) fn target_popup<'a, Message: Clone + 'a>(
    state: &'a State,
    i18n: &'a I18n,
    base: Element<'a, Message>,
    map: impl Fn(Event) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let base = container(base)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    let Some((operation, choices)) = &state.target else {
        return context_menu::on_key(context_menu::idle(base), |_| None);
    };
    let title = if matches!(operation, Operation::Compare(_)) {
        Key::DeploymentCompare
    } else {
        Key::DeploymentUpload
    };
    let popup = context_menu::overlay(
        base,
        iced::Point::new(16., 12.),
        iced::Size::new(360., 56. + (choices.len() as f32 * 36.).min(288.)),
        move || {
            let targets = column(choices.iter().enumerate().map(|(index, (id, name))| {
                container(
                    button(
                        row![
                            icon(Icon::Server, theme::MUTED),
                            crate::ui::ellipsis::text(name, 14.)
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(36)
                    .padding(context_menu::ROW_PADDING)
                    .style(theme::tree_item(index == state.target_selection))
                    .on_press(Event::ChooseTarget(id.clone())),
                )
                .id(format!("deployment-target-{index}"))
                .into()
            }));
            Element::from(
                column![
                    text(i18n.text(title)).size(14).font(theme::semibold()),
                    container(
                        scrollable(targets)
                            .id("deployment-targets")
                            .style(theme::scroll)
                    )
                    .max_height(288),
                ]
                .spacing(8),
            )
            .map(map)
        },
        map(Event::CloseDialog),
    );
    context_menu::on_key(popup, move |event| {
        use iced::keyboard::{Event as KeyEvent, Key, key::Named};
        let event = match event {
            KeyEvent::KeyPressed {
                key: Key::Named(Named::ArrowDown),
                ..
            } => Some(Event::MoveTarget(true)),
            KeyEvent::KeyPressed {
                key: Key::Named(Named::ArrowUp),
                ..
            } => Some(Event::MoveTarget(false)),
            KeyEvent::KeyPressed {
                key: Key::Named(Named::Enter),
                repeat: false,
                ..
            } => choices
                .get(state.target_selection)
                .map(|(id, _)| Event::ChooseTarget(id.clone())),
            _ => None,
        };
        event.map(map)
    })
}

#[cfg(test)]
mod tests;
