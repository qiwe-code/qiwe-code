//! Switch projects and open their context menus from the workspace header.

use crate::ui::theme::iced;
use crate::{
    app::{App, Message, Navigation},
    i18n::Key,
    ui::{
        context_menu, ellipsis,
        focus::{self, KeyboardButton},
        icons::{Icon, sized_icon},
        presentation::short,
        theme,
    },
};
use iced::{
    Alignment, Element, Length, Size,
    widget::{Column, button, container, row, scrollable, text},
};

pub(super) fn title(app: &App) -> Element<'_, Message> {
    let heading = |name| {
        text(name)
            .size(18)
            .wrapping(text::Wrapping::None)
            .font(theme::semibold())
    };
    let contents: Element<'_, Message> = if app.navigation == Navigation::Settings {
        heading(app.i18n.text(Key::Settings)).into()
    } else if let Some(index) = app.workspace.selected_space
        && let Some(space) = app.workspace.spaces.get(index)
    {
        let title_padding = [4, 6];
        let control = button(heading(short(&space.name, 24)))
            .padding(title_padding)
            .style(theme::action(app.header_projects.is_some()))
            .keyboard_action("header-space-switcher", Message::OpenHeaderProjects);
        let space = context_menu::trigger(
            container(control).id("workspace-heading-space"),
            move |point| Message::SpaceMenu(index, point),
        );
        let mut parts = row![space].spacing(6).align_y(Alignment::Center);
        if let Some(project) = app.workspace.project() {
            let path = project.directory.clone();
            parts = parts
                .push(text("•").size(15).style(theme::MUTED.text()))
                .push(context_menu::trigger(
                    focus::setting(
                        "header-project-switcher",
                        container(heading(short(&project.name, 28)))
                            .id("workspace-heading-project")
                            .padding(title_padding),
                        Message::OpenHeaderProjects,
                    ),
                    move |point| Message::ProjectMenu(index, path.clone(), point),
                ));
        }
        focus::header_strip(parts)
    } else {
        heading(app.i18n.text(Key::Workspace)).into()
    };
    container(contents)
        .id("workspace-heading")
        .clip(true)
        .width(Length::Shrink)
        .into()
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some((index, point)) = app.header_projects else {
        return crate::ui::context_menu::idle(base);
    };
    let Some(space) = app.workspace.spaces.get(index) else {
        return crate::ui::context_menu::idle(base);
    };
    context_menu::overlay(
        base,
        point,
        Size::new(
            theme::HEADER_PROJECT_MENU_WIDTH,
            theme::HEADER_REPOSITORY_MENU_HEIGHT,
        ),
        move || {
            if space.projects.is_empty() {
                return container(text(app.i18n.text(Key::NoProjects)).size(13))
                    .padding(context_menu::ROW_PADDING)
                    .into();
            }
            let selected = app.workspace.selected_project;
            let items =
                Column::with_children(space.projects.iter().enumerate().map(|(project, entry)| {
                    let active = selected == Some(project);
                    let row = row![ellipsis::text(entry.name.as_str(), 13.)]
                        .extend(active.then(|| sized_icon(Icon::Check, theme::BLUE, 15.)))
                        .align_y(Alignment::Center)
                        .spacing(8);
                    context_menu::trigger(
                        container(
                            context_menu::row(row)
                                .style(theme::action(active))
                                .height(theme::HEADER_PROJECT_ROW_HEIGHT)
                                .on_press(Message::SelectProject(index, project)),
                        )
                        .id(format!("header-project-{project}")),
                        move |point| Message::ProjectMenu(index, entry.directory.clone(), point),
                    )
                }));
            let height = (space.projects.len() as f32 * theme::HEADER_PROJECT_ROW_HEIGHT)
                .min(theme::HEADER_REPOSITORY_MENU_HEIGHT);
            context_menu::window_anchor(
                scrollable(items).height(height).style(theme::scroll).into(),
                |message, point| match message {
                    Message::ProjectMenu(space, path, _) => {
                        Message::ProjectMenu(space, path, point)
                    }
                    message => message,
                },
            )
        },
        Message::CloseHeaderProjects,
    )
}
