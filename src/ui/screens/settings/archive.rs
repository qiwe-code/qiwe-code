//! List archived spaces and projects and offer restoration or confirmed deletion.

use super::group_heading;
use crate::ui::focus::KeyboardButton;
use crate::{
    app::{
        App, Message,
        spaces::{self, ArchiveDelete, ArchivedEntry},
    },
    i18n::Key,
    ui::{ellipsis, modal, theme},
};
use theme::iced::{
    Alignment, Element, Length,
    widget::{column, container, row, space, stack, text},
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
                format!("space-{index}"),
                spaces::Message::RestoreSpace(index),
                ArchivedEntry::Space(index),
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
                    format!("project-{index}-{project_index}"),
                    spaces::Message::RestoreProject(index, project.directory.clone()),
                    ArchivedEntry::Project(index, project.directory.clone()),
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
    target: ArchivedEntry,
) -> Element<'a, Message> {
    let mut label = column![ellipsis::text(title.to_owned(), 14.)]
        .spacing(4)
        .width(Length::Fill);
    if let Some(space) = space {
        label = label.push(ellipsis::text(space.to_owned(), 12.));
    }
    crate::ui::focus::action_row(
        container(
            row![
                label,
                container(
                    theme::text_button(app.i18n.text(Key::RestoreArchived))
                        .keyboard_action(format!("archive-restore-{id}"), Message::Space(restore)),
                )
                .id(format!("restore-{id}")),
                container(
                    theme::text_button(app.i18n.text(Key::DeleteArchived)).keyboard_action(
                        format!("archive-request-{id}"),
                        Message::ArchiveDelete(ArchiveDelete::Request(target))
                    ),
                )
                .id(format!("delete-archived-{id}")),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .style(theme::tooltip),
    )
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let layers = stack![base];
    let Some((request, target, name)) = app.archive_delete_target() else {
        return layers.into();
    };
    use crate::domain::confirmation::Kind;
    let (title, prompt, kind) = match target {
        ArchivedEntry::Space(_) => (
            Key::DeleteArchivedSpace,
            Key::DeleteArchivedSpacePrompt,
            Kind::DeleteArchivedSpace,
        ),
        ArchivedEntry::Project(..) => (
            Key::DeleteArchivedProject,
            Key::DeleteArchivedProjectPrompt,
            Kind::DeleteArchivedProject,
        ),
    };
    let confirmation = app.confirmation(kind);
    let cancel = Message::ArchiveDelete(ArchiveDelete::Cancel);
    let content = modal::content(app.i18n.text(title))
        .push(ellipsis::text_with_font(name, 16., theme::semibold()))
        .push(
            text(app.i18n.text(prompt))
                .size(14)
                .style(theme::MUTED.text()),
        )
        .push(confirmation.checkbox(&app.i18n, true))
        .push(
            modal::actions()
                .push(
                    container(
                        theme::text_button(app.i18n.text(Key::Cancel))
                            .keyboard_action("archive-cancel", cancel.clone()),
                    )
                    .id("archive-delete-cancel"),
                )
                .push(
                    container(
                        theme::text_button(app.i18n.text(Key::DeleteArchived))
                            .style(theme::danger)
                            .keyboard_action(
                                "archive-confirm",
                                confirmation.accept(Message::ArchiveDelete(
                                    ArchiveDelete::Confirm(request),
                                )),
                            ),
                    )
                    .id("archive-delete-confirm"),
                ),
        );
    layers
        .push(modal::overlay(
            space().width(Length::Fill).height(Length::Fill).into(),
            content.into(),
            440.,
            cancel,
        ))
        .into()
}
