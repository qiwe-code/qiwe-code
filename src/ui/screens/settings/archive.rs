//! List archived spaces and projects and restore them to the Spaces sidebar.

use super::group_heading;
use crate::{
    app::{App, Message, spaces},
    i18n::Key,
    ui::{ellipsis, theme},
};
use theme::iced::{
    Alignment, Element, Length,
    widget::{column, container, row, text},
};

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let mut content = column![].spacing(12).width(Length::Fill);
    if !app.workspace.archived_spaces.is_empty() {
        let mut entries = column![group_heading(app.i18n.text(Key::Spaces))].spacing(6);
        for (index, space) in app.workspace.archived_spaces.iter().enumerate() {
            entries = entries.push(entry(
                app,
                &space.name,
                None,
                format!("restore-space-{index}"),
                spaces::Message::RestoreSpace(index),
            ));
        }
        content = content.push(entries);
    }
    if app
        .workspace
        .spaces
        .iter()
        .any(|space| !space.archived_projects.is_empty())
    {
        let mut entries = column![group_heading(app.i18n.text(Key::Projects))].spacing(6);
        for (index, space) in app.workspace.spaces.iter().enumerate() {
            for (project_index, project) in space.archived_projects.iter().enumerate() {
                entries = entries.push(entry(
                    app,
                    &project.name,
                    Some(&space.name),
                    format!("restore-project-{index}-{project_index}"),
                    spaces::Message::RestoreProject(index, project.directory.clone()),
                ));
            }
        }
        content = content.push(entries);
    }
    if app.workspace.archived_spaces.is_empty()
        && app
            .workspace
            .spaces
            .iter()
            .all(|space| space.archived_projects.is_empty())
    {
        content = content.push(text(app.i18n.text(Key::ArchiveEmpty)).style(theme::MUTED.text()));
    }
    content.into()
}

fn entry<'a>(
    app: &'a App,
    title: &str,
    space: Option<&str>,
    id: String,
    restore: spaces::Message,
) -> Element<'a, Message> {
    let mut label = column![ellipsis::text(title.to_owned(), 14.)]
        .spacing(4)
        .width(Length::Fill);
    if let Some(space) = space {
        label = label.push(ellipsis::text(space.to_owned(), 12.));
    }
    container(
        row![
            label,
            container(
                theme::text_button(app.i18n.text(Key::RestoreArchived))
                    .on_press(Message::Space(restore)),
            )
            .id(id),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .style(theme::tooltip)
    .into()
}
