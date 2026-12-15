use super::{modal, workspace::short_path};
use crate::ui::focus::KeyboardButton;
use crate::ui::presentation::{IconButton, short};
use crate::ui::theme::iced;
use crate::ui::tooltip;
use crate::{
    app::{App, Message, spaces},
    i18n::Key,
    ui::{
        icons::{Icon, icon},
        reorder, theme,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{Column, button, column, container, row, scrollable, space, stack, text},
};

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let target = app
        .space_delete_confirmation
        .and_then(|index| app.workspace.spaces.get(index));
    let base = if let Some(draft) = &app.space_draft {
        if let Some(presentation) = crate::ui::motion::current().filter(|_| target.is_some()) {
            crate::ui::motion::with_presentation(
                crate::ui::motion::Presentation {
                    dialog_closing: None,
                    ..presentation
                },
                || form(app, base, draft),
            )
        } else {
            form(app, base, draft)
        }
    } else {
        crate::ui::context_menu::idle(base)
    };
    let layers = stack![base];
    if let Some(target) = target {
        layers.push(confirm_delete(app, &target.name)).into()
    } else {
        layers.into()
    }
}

fn form<'a>(
    app: &'a App,
    base: Element<'a, Message>,
    draft: &'a spaces::Draft,
) -> Element<'a, Message> {
    modal::bounded_overlay(
        base,
        move |available| form_content(app, draft, available),
        560.,
        Message::Space(spaces::Message::Cancel),
    )
}

fn form_content<'a>(
    app: &'a App,
    draft: &'a spaces::Draft,
    available: f32,
) -> Element<'a, Message> {
    let name = theme::labeled_field(
        app.i18n.text(Key::SpaceName),
        theme::text_field(&app.i18n.text(Key::SpaceNamePlaceholder), &draft.name)
            .id("space-name")
            .on_input(|value| Message::Space(spaces::Message::NameChanged(value)))
            .on_submit(Message::Space(spaces::Message::Create)),
    );
    let mut projects = column![].spacing(10);
    if !draft.directories.is_empty() {
        let mut heading = row![
            text(app.i18n.text(Key::Projects))
                .size(14)
                .font(theme::semibold())
                .width(Length::Fill)
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if draft.directories.len() > 1 {
            heading = heading.push(
                text(app.i18n.text(Key::ReorderProjectsHint))
                    .size(12)
                    .style(theme::MUTED.text()),
            );
        }
        projects = projects.push(heading);
        let mut folders = Column::new().spacing(theme::SPACE_PROJECT_GAP);
        for (index, directory) in draft.directories.iter().enumerate() {
            let path = directory.to_string_lossy();
            let title = directory
                .file_name()
                .unwrap_or(directory.as_os_str())
                .to_string_lossy();
            let remove = Message::Space(spaces::Message::RemoveProject(index));
            let button = IconButton::Inline(36.).button(
                Icon::Close,
                (!app.picking).then_some(remove.clone()),
                false,
            );
            let button = if app.picking {
                button.into()
            } else {
                crate::ui::focus::setting(format!("draft-folder-{index}"), button, remove)
            };
            let remove = tooltip::view(
                container(button).id(format!("space-remove-project-{index}")),
                text(app.i18n.text(Key::RemoveProject)).size(12),
                tooltip::Position::Bottom,
            );
            let remove = reorder::keyboard_row(
                &app.workspace.preferences.shortcuts,
                remove.into(),
                move |down| {
                    let to = index.checked_add_signed(if down { 1 } else { -1 })?;
                    (!app.picking && to < draft.directories.len()).then_some(Message::Space(
                        spaces::Message::MoveProject(None, index, to),
                    ))
                },
            );
            folders = folders.push(crate::ui::focus::action_row(
                container(
                    row![
                        icon(Icon::Drag, theme::FAINT),
                        icon(Icon::Folder, theme::MUTED),
                        column![
                            text(short(&title, 32)).size(14),
                            text(short_path(&path, 56))
                                .size(11)
                                .style(theme::FAINT.text())
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                        remove,
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .id(format!("space-draft-project-{index}"))
                .height(theme::SPACE_PROJECT_HEIGHT)
                .padding([8, 10])
                .style(theme::tooltip),
            ));
        }
        let count = draft.directories.len() as f32;
        let height = count * theme::SPACE_PROJECT_HEIGHT + (count - 1.) * theme::SPACE_PROJECT_GAP;
        let folders: Element<'_, Message> = if app.picking {
            folders.into()
        } else {
            reorder::column(
                folders,
                46.,
                |from, to| Message::Space(spaces::Message::MoveProject(None, from, to)),
                |offset| Message::Space(spaces::Message::ScrollProjects(None, offset)),
            )
        };
        projects = projects.push(
            scrollable(folders)
                .id("space-project-list")
                .style(theme::scroll)
                .height(
                    height.min(theme::SPACE_PROJECT_HEIGHT * 5.5 + theme::SPACE_PROJECT_GAP * 5.),
                ),
        );
    }
    projects = projects.push(
        container(
            button(
                row![
                    icon(Icon::Plus, theme::TEXT),
                    text(app.i18n.text(if app.picking {
                        Key::ChoosingDirectory
                    } else {
                        Key::AddProject
                    }))
                    .size(14),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style(theme::secondary)
            .keyboard_action(
                "space_form-attach",
                (!app.picking).then_some(Message::ProjectAdd(
                    crate::app::project_add::Message::Open(None),
                )),
            ),
        )
        .id("space-add-project"),
    );
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    if let Some(index) = draft.editing {
        let can_edit = !app.picking && !app.modules.git.git_actions.pending;
        actions = actions.push(
            column![
                container(
                    theme::text_button(app.i18n.text(Key::DeleteSpace))
                        .style(theme::danger)
                        .keyboard_action(
                            "space_form-delete",
                            can_edit
                                .then_some(Message::Space(spaces::Message::RequestDelete(index)))
                        ),
                )
                .id("space-delete"),
                container(
                    theme::text_button(app.i18n.text(Key::ArchiveSpace)).keyboard_action(
                        "space_form-archive",
                        can_edit.then_some(Message::Space(spaces::Message::ArchiveSpace(index)))
                    ),
                )
                .id("space-archive"),
            ]
            .spacing(6),
        );
    }
    let actions = actions.push(space().width(Length::Fill)).extend([
        container(
            theme::text_button(app.i18n.text(Key::Cancel))
                .keyboard_action("space_form-cancel", Message::Space(spaces::Message::Cancel)),
        )
        .id("space-cancel")
        .into(),
        container(
            theme::text_button(app.i18n.text(if draft.editing.is_some() {
                Key::SaveChanges
            } else {
                Key::CreateSpace
            }))
            .style(theme::primary)
            .keyboard_action(
                "space_form-save",
                (!app.picking && !draft.name.trim().is_empty())
                    .then_some(Message::Space(spaces::Message::Create)),
            ),
        )
        .id("space-create")
        .into(),
    ]);
    let content = modal::content(app.i18n.text(if draft.editing.is_some() {
        Key::EditSpace
    } else {
        Key::NewSpace
    }))
    .push(
        text(app.i18n.text(Key::SpaceDescription))
            .size(14)
            .style(theme::MUTED.text()),
    )
    .push(name)
    .push(projects);
    let footer = if draft.editing.is_some() { 92. } else { 54. };
    let body = container(crate::ui::focus::rows(
        scrollable(content).style(theme::scroll),
    ))
    .max_height((available - footer).max(theme::SPACE_PROJECT_HEIGHT));
    column![body, actions].spacing(modal::CONTENT_GAP).into()
}

fn confirm_delete<'a>(app: &'a App, name: &'a str) -> Element<'a, Message> {
    let cancel = Message::Space(spaces::Message::CancelDelete);
    let confirmation = app.confirmation(crate::domain::confirmation::Kind::DeleteSpace);
    let ready = !app.modules.git.git_actions.pending;
    let content = modal::content(app.i18n.text(Key::DeleteSpace))
        .push(text(name).size(16).font(theme::semibold()))
        .push(
            text(app.i18n.text(Key::SpaceDeletePrompt))
                .size(14)
                .style(theme::MUTED.text()),
        )
        .push(confirmation.checkbox(&app.i18n, ready))
        .push(
            row![
                space().width(Length::Fill),
                theme::text_button(app.i18n.text(Key::Cancel))
                    .keyboard_action("space_form-cancel-delete", cancel.clone()),
                container(
                    theme::text_button(app.i18n.text(Key::DeleteSpace))
                        .style(theme::danger)
                        .keyboard_action(
                            "space_form-confirm-delete",
                            ready.then(|| {
                                confirmation.accept(Message::Space(spaces::Message::ConfirmDelete))
                            })
                        ),
                )
                .id("space-confirm-delete"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    modal::overlay(
        space().width(Length::Fill).height(Length::Fill).into(),
        content.into(),
        410.,
        cancel,
    )
}
