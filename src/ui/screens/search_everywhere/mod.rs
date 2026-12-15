//! Present a keyboard-driven search popup above the workspace.

use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        search_everywhere::{
            Event, INPUT_ID, RESULTS_ID, Row, Scope, WorkspaceAction, row_id, visible_window,
        },
    },
    i18n::Key,
    ui::{context_menu, ellipsis, file_icons, icons, modal, theme},
};
use iced::{
    Alignment, Element, Length,
    alignment::Horizontal,
    widget::{button, column, container, row, scrollable, text},
};

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(dialog) = &app.search_everywhere.dialog else {
        return crate::ui::context_menu::idle(base);
    };
    let placeholder = match dialog.scope {
        Scope::FileSymbols | Scope::ProjectSymbols => Key::SearchSymbolPlaceholder,
        Scope::Recent => Key::RecentFiles,
        Scope::Locations(_) => Key::RecentLocations,
        Scope::Files => Key::FilesPlaceholder,
        Scope::Actions => Key::FindAction,
        Scope::Navigation(_) => Key::NavigationBarDescription,
        _ => Key::SearchPlaceholder,
    };
    let input = theme::text_field(&app.i18n.text(placeholder), &dialog.query)
        .id(INPUT_ID)
        .on_input(|value| Message::SearchEverywhere(Event::Changed(value)))
        .on_submit(Message::SearchEverywhere(Event::Selected));

    let mut results = column(Vec::new()).spacing(theme::SEARCH_ROW_SPACING);
    if matches!(dialog.scope, Scope::FileSymbols | Scope::ProjectSymbols)
        && dialog.rows.is_empty()
        && (dialog.scope == Scope::FileSymbols || !dialog.query.is_empty())
    {
        let key = dialog
            .symbols
            .as_ref()
            .map_or(Key::EditorLanguageUnavailable, |lookup| lookup.hint());
        results = results.push(hint(app, key));
    } else if dialog.query.is_empty()
        && dialog.rows.is_empty()
        && !matches!(
            dialog.scope,
            Scope::Recent | Scope::Locations(_) | Scope::Navigation(_)
        )
    {
        results = results.push(hint(app, Key::SearchStart));
    } else if dialog.rows.is_empty() {
        results = results.push(hint(app, Key::SearchNoResults));
    } else {
        let mut files_header = false;
        let mut projects_header = false;
        let visible = if matches!(dialog.scope, Scope::Locations(_)) {
            let start = dialog
                .selection
                .saturating_sub(1)
                .min(dialog.rows.len().saturating_sub(3));
            start..(start + 3).min(dialog.rows.len())
        } else {
            visible_window(dialog.rows.len(), dialog.selection)
        };
        for (offset, entry) in dialog.rows[visible.clone()].iter().enumerate() {
            let index = visible.start + offset;
            match entry {
                Row::Visit(visit) => {
                    let relative = app
                        .workspace
                        .directory()
                        .and_then(|root| visit.path.strip_prefix(root).ok())
                        .unwrap_or(&visit.path);
                    let title = row![
                        file_icons::file(&visit.path),
                        ellipsis::text(
                            format!("{}:{}", relative.display(), visit.position.line + 1),
                            14.
                        )
                    ]
                    .spacing(8);
                    let mut preview = column![title].spacing(2);
                    for (offset, line) in visit.lines.iter().enumerate() {
                        let n = offset + visit.first;
                        let tone = if n == visit.position.line as usize {
                            theme::BLUE
                        } else {
                            theme::MUTED
                        };
                        preview = preview.push(row![
                            text((n + 1).to_string())
                                .size(12)
                                .width(44)
                                .style(tone.text()),
                            text(line)
                                .size(12)
                                .font(iced::Font::MONOSPACE)
                                .wrapping(text::Wrapping::None)
                                .style(tone.text())
                        ]);
                    }
                    results = results.push(
                        container(
                            button(preview)
                                .width(Length::Fill)
                                .padding([6, 10])
                                .style(theme::search_result(index == dialog.selection))
                                .on_press(Message::SearchEverywhere(Event::Activate(index))),
                        )
                        .id(row_id(index)),
                    );
                }
                Row::Space(space) => {
                    if let Some(group) = app.workspace.spaces.get(*space) {
                        results = results.push(row_button(
                            row![
                                icons::icon(icons::Icon::Folder, theme::MUTED),
                                ellipsis::text(&group.name, 14.),
                                text("›")
                            ]
                            .spacing(10),
                            index,
                            dialog.selection,
                        ));
                    }
                }
                Row::Command(_)
                | Row::Workspace(_)
                | Row::ProjectCommand(_)
                | Row::ExpandMacro
                | Row::CommitEditor => {
                    let (key, hint) = match entry {
                        Row::Workspace(action) => {
                            let hint = match action {
                                WorkspaceAction::Resize(..) => app.i18n.text(Key::ResizeRepeat),
                                WorkspaceAction::Section(..) => app.i18n.text(Key::Settings),
                                _ => String::new(),
                            };
                            (action.title(app), hint)
                        }
                        Row::CommitEditor | Row::Command(_) => {
                            let key = if let Row::Command(command) = entry {
                                crate::app::shortcuts::title(*command)
                            } else {
                                Key::CommitEditor
                            };
                            let hint = entry
                                .shortcut(app)
                                .map(|binding| binding.compact_label())
                                .unwrap_or_default();
                            (key, hint)
                        }
                        Row::ProjectCommand(crate::domain::debugger::ProjectAction::Run) => {
                            (Key::RunProject, String::new())
                        }
                        Row::ProjectCommand(crate::domain::debugger::ProjectAction::Build) => {
                            (Key::BuildProject, String::new())
                        }
                        _ => (Key::ExpandMacro, String::new()),
                    };
                    results = results.push(row_button(
                        row![
                            text(app.i18n.text(key)).size(14).width(Length::Fill),
                            text(hint).size(12).style(theme::MUTED.text())
                        ]
                        .align_y(Alignment::Center),
                        index,
                        dialog.selection,
                    ));
                }
                Row::Symbol(symbol) => {
                    let path = app
                        .workspace
                        .directory()
                        .and_then(|root| symbol.path.strip_prefix(root).ok())
                        .unwrap_or(&symbol.path);
                    let place = format!("{}:{}", path.display(), symbol.range.start.line + 1);
                    let label = row![
                        ellipsis::text(&symbol.name, 14.),
                        text(&symbol.container).size(12).style(theme::MUTED.text()),
                        text(place)
                            .width(Length::Fill)
                            .align_x(Horizontal::Right)
                            .size(12)
                            .style(theme::MUTED.text())
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center);
                    results = results.push(row_button(label, index, dialog.selection));
                }
                Row::File {
                    name,
                    directory,
                    path,
                } => {
                    if !files_header && dialog.scope != Scope::Recent {
                        files_header = true;
                        results = results.push(group(app, Key::SearchGroupFiles));
                    }
                    results = results.push(file_row(
                        app,
                        index,
                        dialog.selection,
                        name,
                        directory,
                        path,
                    ));
                }
                Row::Project { space, project } => {
                    if !projects_header {
                        projects_header = true;
                        results = results.push(group(app, Key::SearchGroupProjects));
                    }
                    results =
                        results.push(project_row(app, index, dialog.selection, *space, *project));
                }
            }
        }
    }

    let mut tabs = row(Vec::new()).spacing(6).align_y(Alignment::Center);
    match dialog.scope {
        Scope::Recent | Scope::Locations(_) => {
            tabs = tabs
                .push(scope_chip(app, Scope::Recent, dialog.scope))
                .push(scope_chip(app, Scope::Locations(false), dialog.scope));
            if let Scope::Locations(edited) = dialog.scope {
                tabs = tabs.push(iced::widget::space().width(Length::Fill)).push(
                    theme::checkbox(edited)
                        .label(app.i18n.text(Key::EditedOnly))
                        .on_toggle(|value| {
                            Message::SearchEverywhere(Event::ChangeScope(Scope::Locations(value)))
                        }),
                );
            }
        }
        Scope::Navigation(space) => {
            tabs = tabs.push(
                theme::compact_button(app.i18n.text(Key::BrowseSpaces))
                    .on_press(Message::SearchEverywhere(Event::Parent)),
            );
            if let Some(group) = space.and_then(|s| app.workspace.spaces.get(s)) {
                tabs = tabs
                    .push(text("›"))
                    .push(text(&group.name).size(14).style(theme::BLUE.text()));
            }
        }
        _ => {
            for scope in Scope::SEARCH_TABS {
                if app.workspace.directory().is_some() || scope == Scope::Actions {
                    tabs = tabs.push(scope_chip(app, scope, dialog.scope));
                }
            }
        }
    }
    let (title, description) = match dialog.scope {
        Scope::Recent => (Key::RecentFiles, Key::RecentFilesDescription),
        Scope::Locations(_) => (Key::RecentLocations, Key::RecentLocationsDescription),
        Scope::Navigation(_) => (Key::NavigationBar, Key::NavigationBarDescription),
        _ => (Key::SearchEverywhere, Key::SearchEverywhereDescription),
    };
    let footer = row![].push(
        text(format!(
            "{} · {}",
            app.i18n.text(title),
            app.i18n.text(Key::SearchHint)
        ))
        .width(Length::Fill)
        .align_x(Horizontal::Right)
        .size(11)
        .style(theme::MUTED.text()),
    );

    let content = column![
        crate::ui::tooltip::view(
            tabs.wrap(),
            text(app.i18n.text(description)),
            crate::ui::tooltip::Position::Bottom
        ),
        row![icons::icon(icons::Icon::Search, theme::MUTED), input]
            .spacing(10)
            .align_y(Alignment::Center),
        container(scrollable(results).id(RESULTS_ID).style(theme::scroll),)
            .max_height(theme::SEARCH_RESULTS_HEIGHT),
        footer,
    ]
    .spacing(12);

    let layered = modal::top_overlay(
        base,
        content.into(),
        theme::SEARCH_OVERLAY_WIDTH,
        theme::SEARCH_OVERLAY_TOP_INSET,
        Message::SearchEverywhere(Event::Cancel),
    );
    context_menu::on_key(layered, move |event| {
        if let iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
            modifiers,
            ..
        } = event
            && *modifiers == iced::keyboard::Modifiers::SHIFT
            && matches!(
                dialog.rows.get(dialog.selection),
                Some(Row::Workspace(WorkspaceAction::Resize(..)))
            )
        {
            return Some(Message::SearchEverywhere(Event::RepeatResize));
        }
        if let iced::keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            repeat: false,
            ..
        } = event
        {
            use crate::domain::shortcuts::Command;
            use iced::keyboard::{Key as K, key::Named};
            let bindings = &app.workspace.preferences.shortcuts;
            let pressed = |cmd| {
                !bindings.conflict(cmd)
                    && crate::ui::shortcuts::matches(
                        &bindings.binding(cmd),
                        key,
                        *physical_key,
                        *modifiers,
                    )
            };
            if let K::Named(named @ (Named::Home | Named::End)) = key
                && dialog.query.is_empty()
                && modifiers.is_empty()
            {
                return Some(Message::SearchEverywhere(Event::Boundary(
                    *named == Named::End,
                )));
            }
            if matches!(dialog.scope, Scope::Navigation(_))
                && dialog.query.is_empty()
                && modifiers.is_empty()
            {
                match key {
                    K::Named(Named::ArrowLeft) => {
                        return Some(Message::SearchEverywhere(Event::Parent));
                    }
                    K::Named(Named::ArrowRight) => {
                        return Some(Message::SearchEverywhere(Event::Selected));
                    }
                    _ => {}
                }
            }
            if pressed(Command::FindAction) {
                return Some(Message::SearchEverywhere(Event::ChangeScope(
                    Scope::Actions,
                )));
            }
            if pressed(Command::NavigationBar) && !app.workspace.spaces.is_empty() {
                return Some(Message::SearchEverywhere(Event::ChangeScope(
                    Scope::Navigation(None),
                )));
            }
            if app.workspace.directory().is_none() {
                return key_event(event).map(Message::SearchEverywhere);
            }
            if pressed(Command::RecentLocations) {
                return Some(Message::SearchEverywhere(Event::ChangeScope(
                    Scope::Locations(dialog.scope == Scope::Locations(false)),
                )));
            }
            if pressed(Command::RecentFiles) {
                return Some(Message::SearchEverywhere(Event::ChangeScope(Scope::Recent)));
            }
            if pressed(Command::GoToFile) {
                return Some(Message::SearchEverywhere(Event::ChangeScope(Scope::Files)));
            }
        }
        key_event(event).map(Message::SearchEverywhere)
    })
}

/// Map popup keys before the focused input can consume them.
fn key_event(event: &iced::keyboard::Event) -> Option<Event> {
    use iced::keyboard::{Event as KeyEvent, Key, key::Named};
    match event {
        KeyEvent::KeyPressed {
            key: Key::Named(named @ (Named::PageUp | Named::PageDown)),
            modifiers,
            ..
        } if modifiers.is_empty() => Some(Event::Page(*named == Named::PageDown)),
        KeyEvent::KeyPressed {
            key: Key::Named(named @ (Named::ArrowDown | Named::ArrowUp)),
            modifiers,
            ..
        } if modifiers.is_empty() => Some(Event::Moved(*named == Named::ArrowDown)),
        KeyEvent::KeyPressed {
            key: Key::Named(named),
            modifiers,
            repeat: false,
            ..
        } if matches!(named, Named::Enter | Named::Tab | Named::Escape) => match named {
            Named::Enter => Some(Event::Selected),
            Named::Tab => Some(Event::CycleScope(modifiers.shift())),
            _ => Some(Event::Cancel),
        },
        _ => None,
    }
}

fn hint<'a>(app: &'a App, key: Key) -> Element<'a, Message> {
    container(text(app.i18n.text(key)).size(13).style(theme::MUTED.text()))
        .padding([10, 10])
        .into()
}

fn group<'a>(app: &'a App, key: Key) -> Element<'a, Message> {
    container(
        text(app.i18n.text(key))
            .size(11)
            .font(theme::semibold())
            .style(theme::MUTED.text()),
    )
    .padding(iced::Padding {
        top: 10.,
        right: 10.,
        bottom: 0.,
        left: 10.,
    })
    .height(Length::Fixed(theme::SEARCH_GROUP_HEIGHT))
    .into()
}

fn file_row<'a>(
    _app: &'a App,
    index: usize,
    selection: usize,
    name: &'a str,
    directory: &'a str,
    path: &'a std::path::Path,
) -> Element<'a, Message> {
    let mut label = row![file_icons::file(path), ellipsis::text(name, 14.)]
        .spacing(10)
        .align_y(Alignment::Center);
    if !directory.is_empty() {
        label = label.push(
            text(directory)
                .width(Length::Fill)
                .align_x(Horizontal::Right)
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    row_button(
        container(label)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
        index,
        selection,
    )
    .into()
}

fn project_row<'a>(
    app: &'a App,
    index: usize,
    selection: usize,
    space: usize,
    project: usize,
) -> Element<'a, Message> {
    let entry = app
        .workspace
        .spaces
        .get(space)
        .and_then(|space| space.projects.get(project));
    let (name, space_name) = match entry {
        Some(project) => (
            project.name.as_str(),
            app.workspace.spaces[space].name.as_str(),
        ),
        None => ("", ""),
    };
    let label = row![
        icons::icon(icons::Icon::Folder, theme::MUTED),
        ellipsis::text(name, 14.),
        text(space_name)
            .width(Length::Fill)
            .align_x(Horizontal::Right)
            .size(12)
            .style(theme::MUTED.text()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    row_button(
        container(label)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
        index,
        selection,
    )
    .into()
}

/// A fixed-height search result button with vertically centered content.
fn row_button<'a>(
    content: impl Into<Element<'a, Message>>,
    index: usize,
    selection: usize,
) -> container::Container<'a, Message, iced::Theme, iced::Renderer> {
    container(
        button(content)
            .width(Length::Fill)
            .height(Length::Fixed(theme::SEARCH_ROW_HEIGHT))
            .padding([0, 10])
            .style(theme::search_result(index == selection))
            .on_press(Message::SearchEverywhere(Event::Activate(index))),
    )
    .id(row_id(index))
}

fn scope_chip<'a>(app: &'a App, scope: Scope, active: Scope) -> Element<'a, Message> {
    let key = match scope {
        Scope::Recent => Key::RecentFiles,
        Scope::Locations(_) => Key::RecentLocations,
        Scope::Navigation(_) => Key::NavigationBar,
        Scope::All => Key::SearchScopeAll,
        Scope::Actions => Key::SearchScopeActions,
        Scope::Files => Key::SearchScopeFiles,
        Scope::Projects => Key::SearchScopeProjects,
        Scope::FileSymbols => Key::FileStructure,
        Scope::ProjectSymbols => Key::ProjectSymbols,
    };
    theme::compact_button(app.i18n.text(key))
        .on_press(Message::SearchEverywhere(Event::ChangeScope(scope)))
        .style(theme::action(
            scope == active
                || matches!((scope, active), (Scope::Locations(_), Scope::Locations(_))),
        ))
        .into()
}

#[cfg(test)]
mod tests;
