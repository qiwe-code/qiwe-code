//! Show project repository heads without hiding additional repositories.

pub(super) mod operations;
mod popup;
use crate::app::branch_popup::Event;
use crate::ui::theme::iced;
use crate::{
    app::{App, Message},
    domain::repository::Repository,
    i18n::Key,
    ui::{
        context_menu, ellipsis, focus,
        icons::{Icon, icon, sized_icon},
        theme, tooltip,
    },
};
use iced::{
    Alignment, Element, Length, Size,
    widget::{Column, Row, button, column, container, row, scrollable, text},
};

fn head(app: &App, repo: &Repository) -> String {
    if repo.head.is_empty() {
        app.i18n.text(Key::DetachedHead)
    } else {
        repo.head.clone()
    }
}

pub(super) fn controls(app: &App, width: f32) -> Element<'_, Message> {
    if !app.module_enabled(crate::modules::ModuleId::Git) {
        return Row::new().into();
    }
    let Some(repos) = app.repository.as_ref() else {
        return Row::new().into();
    };
    let multiple = repos.repositories.len() > 1;
    // Leave room for the overflow button even with two long repository names.
    let overflow = repos.repositories.len() > 2;
    let badge_width = if multiple {
        (width - 8. - if overflow { 44. } else { 0. }) / 2.
    } else {
        width
    }
    .clamp(0., theme::HEADER_REPOSITORY_WIDTH);
    let mut badges = Row::new().spacing(8).align_y(Alignment::Center);
    for (index, repo) in repos.repositories.iter().take(2).enumerate() {
        let branch = head(app, repo);
        let label = if multiple {
            format!(
                "{}: {}",
                crate::ui::presentation::short(
                    &repo.root.file_name().unwrap_or_default().to_string_lossy(),
                    14
                ),
                crate::ui::presentation::short(&branch, 18)
            )
        } else {
            crate::ui::presentation::short(&branch, 24)
        };
        let root = &repo.root;
        badges = badges.push(tooltip::view(
            focus::menu_trigger(
                format!("header-repo-{index}"),
                container(
                    button(
                        row![
                            sized_icon(Icon::Branch, theme::MUTED, 11.),
                            ellipsis::compact_text(label, 12.),
                            sized_icon(Icon::Down, theme::MUTED, 12.)
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .padding([4, 3])
                    .style(theme::branch_badge),
                )
                .max_width(badge_width)
                .id(if index == 0 {
                    "window-branch-button".to_owned()
                } else {
                    format!("window-branch-button-{index}")
                }),
                move |point| Message::BranchPopup(Event::Open(root.clone(), point)),
            ),
            column![
                text(repo.root.display().to_string()).size(12),
                text(branch).size(12),
                text(app.i18n.text(Key::ShowBranches)).size(12)
            ]
            .spacing(3),
            tooltip::Position::Bottom,
        ));
    }
    if overflow {
        badges = badges.push(tooltip::view(
            focus::menu_trigger(
                "header-repo-more",
                container(
                    button(icon(Icon::Down, theme::MUTED))
                        .padding([4, 8])
                        .style(theme::branch_badge),
                )
                .id("window-repositories-menu"),
                Message::OpenRepositoryMenu,
            ),
            text(app.i18n.text(Key::ProjectRepositories)).size(12),
            tooltip::Position::Bottom,
        ));
    }
    focus::header_strip(badges)
}

pub(super) fn options_overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    if app.repository_menu.is_some()
        && app.branch_popup.root.is_some()
        && let Some(point) = app.branch_popup.settings
    {
        context_menu::overlay(
            base,
            point,
            Size::new(302., 160.),
            move || popup::settings(app),
            Message::BranchPopup(Event::Settings(None)),
        )
    } else {
        context_menu::idle(base)
    }
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let (Some(point), Some(repos)) = (app.repository_menu, app.repository.as_ref()) else {
        return crate::ui::context_menu::idle(base);
    };
    if let Some(root) = &app.branch_popup.root {
        let Some(repo) = repos.get(root) else {
            return context_menu::idle(base);
        };
        return context_menu::overlay(
            base,
            point,
            Size::new(378., 420.),
            move || popup::view(app, repo),
            Message::CloseRepositoryMenu,
        );
    }
    let count = repos.repositories.len().saturating_sub(2);
    if count == 0 {
        return crate::ui::context_menu::idle(base);
    }
    let height = (count as f32 * theme::HEADER_REPOSITORY_ROW_HEIGHT)
        .min(theme::HEADER_REPOSITORY_MENU_HEIGHT);
    context_menu::overlay(
        base,
        point,
        Size::new(theme::HEADER_REPOSITORY_MENU_WIDTH, height + 16.),
        move || {
            let mut items = Column::new();
            for (index, repo) in repos.repositories.iter().enumerate().skip(2) {
                let name = repo.root.file_name().unwrap_or_default().to_string_lossy();
                let branch = head(app, repo);
                items = items.push(tooltip::view(
                    container(
                        context_menu::row(
                            row![
                                icon(Icon::Branch, theme::MUTED),
                                column![
                                    ellipsis::text(name.into_owned(), 13.),
                                    ellipsis::text(branch.clone(), 12.)
                                ]
                                .spacing(3)
                                .width(Length::Fill)
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .on_press(Message::BranchPopup(Event::Open(repo.root.clone(), point)))
                        .height(theme::HEADER_REPOSITORY_ROW_HEIGHT)
                        .style(theme::action(repos.active_root == repo.root)),
                    )
                    .id(format!("header-repository-menu-{index}")),
                    column![
                        text(repo.root.display().to_string()).size(12),
                        text(branch).size(12)
                    ]
                    .spacing(3),
                    tooltip::Position::Left,
                ));
            }
            scrollable(items)
                .spacing(4)
                .height(height)
                .width(Length::Fill)
                .style(theme::scroll)
                .into()
        },
        Message::CloseRepositoryMenu,
    )
}
