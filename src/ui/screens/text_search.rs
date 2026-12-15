//! Show source search controls and project results.
pub(crate) mod source;
mod spinner;
use crate::domain::shortcuts::Command;
use crate::ui::focus::{self, KeyboardButton};
use crate::ui::theme::iced;
use crate::{
    app::{
        App, Message,
        text_search::{Event, Search, SearchPane},
    },
    i18n::Key,
    ui::{code, context_menu, ellipsis, floating, icons, modal, theme},
};
use iced::{
    Element, Length, Rectangle, Size, Task, Vector,
    advanced::widget::{self, Id, Operation, operation::Scrollable},
    widget::{
        Row, button, column, container, pane_grid, rich_text, row, rule, scrollable, space, stack,
        text,
    },
};
use std::path::Path;

pub(crate) const RESULTS_ID: &str = "project-search-results";
pub(crate) const RESULT_HEIGHT: f32 = 27.;
pub(crate) const PREVIEW_ID: &str = "project-search-preview";
const PREVIEW_LINE_HEIGHT: f32 = 19.;
const PREVIEW_LINE_INSET: f32 = 5.;
fn message(event: Event) -> Message {
    Message::TextSearch(event)
}
fn compact<'a>(
    app: &App,
    label: &'static str,
    key: Key,
    event: Event,
    active: bool,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = match label {
        "×" => icons::sized_icon(icons::Icon::Close, theme::MUTED, 16.),
        "›" => icons::sized_icon(icons::Icon::Right, theme::MUTED, 16.),
        "⌄" | "↓" => icons::sized_icon(icons::Icon::Down, theme::MUTED, 16.),
        "↑" => icons::sized_icon(icons::Icon::Up, theme::MUTED, 16.),
        _ => text(label).size(14).into(),
    };
    let command = match event {
        Event::Move(_, true) => Some(Command::NextMatch),
        Event::Move(_, false) => Some(Command::PreviousMatch),
        Event::ToggleReplace => Some(Command::ReplaceInFile),
        _ => None,
    };
    let mut hint = app.i18n.text(key);
    let bindings = &app.workspace.preferences.shortcuts;
    if let Some(command) = command
        && !bindings.conflict(command)
    {
        hint.push_str("  ");
        hint.push_str(&bindings.binding(command).compact_label());
    }
    let enabled = !matches!(event, Event::Move(false, _))
        || app.file_search().is_some_and(Search::has_matches);
    let project = matches!(event, Event::Option(true, _) | Event::Close(true));
    crate::ui::tooltip::view(
        button(content)
            .style(theme::action(active))
            .padding([4, 7])
            .keyboard_action(
                format!("search-{project}-{key:?}"),
                enabled.then(|| message(event)),
            ),
        text(hint).size(12),
        crate::ui::tooltip::Position::Bottom,
    )
    .into()
}
fn controls<'a>(app: &'a App, search: &'a Search, project: bool) -> Element<'a, Message> {
    let mut bar = row![].spacing(4).align_y(iced::Alignment::Center);
    if !project && app.editor_buffer().is_some() {
        bar = bar.push(compact(
            app,
            if search.replace { "⌄" } else { "›" },
            Key::FindReplace,
            Event::ToggleReplace,
            search.replace,
        ));
    }
    bar = bar
        .push(icons::icon(icons::Icon::Search, theme::MUTED))
        .push(search_field(
            theme::compact_field(
                &if project {
                    app.i18n.text(Key::FindQuery)
                } else {
                    app.i18n.text(Key::FindFile)
                },
                &search.query,
            )
            .id(if project {
                "project-search"
            } else {
                "file-search"
            })
            .style(theme::validated_input(
                search.error == Some(Key::FindInvalid),
            ))
            .on_input(move |value| message(Event::Query(project, value))),
            project,
        ));
    for (label, key, option, active) in [
        ("Cc", Key::FindCase, 0, search.options.case),
        ("W", Key::FindWord, 1, search.options.word),
        (".*", Key::FindRegex, 2, search.options.regex),
    ] {
        bar = bar.push(compact(
            app,
            label,
            key,
            Event::Option(project, option),
            active,
        ));
    }
    if !project {
        bar = bar
            .push(
                text(if search.busy {
                    String::new()
                } else {
                    format!(
                        "{} / {}",
                        if search.results.hits.is_empty() {
                            0
                        } else {
                            search.selected + 1
                        },
                        search.results.hits.len()
                    )
                })
                .size(12)
                .style(theme::MUTED.text()),
            )
            .push(compact(
                app,
                "↑",
                Key::FindPrevious,
                Event::Move(false, false),
                false,
            ))
            .push(compact(
                app,
                "↓",
                Key::FindNext,
                Event::Move(false, true),
                false,
            ));
    }
    if search.busy {
        bar = bar.push(spinner::view());
    }
    let mut content = column![bar].spacing(4);
    if let Some(error) = search.error {
        content = content.push(text(app.i18n.text(error)).size(12).style(theme::RED.text()));
    }
    if search.results.limited {
        content = content.push(text(app.i18n.text(Key::FindLimited)).size(12));
    }
    if !project && app.editor_buffer().is_some() && search.replace {
        content = content.push(
            row![
                search_field(
                    theme::compact_field(&app.i18n.text(Key::FindReplace), &search.replacement)
                        .id("file-replacement")
                        .on_input(|value| message(Event::Replacement(value))),
                    false
                ),
                theme::compact_button(app.i18n.text(Key::FindReplace)).keyboard_action(
                    "replace-one",
                    search.has_matches().then(|| message(Event::Replace(false)))
                ),
                theme::compact_button(app.i18n.text(Key::FindReplaceAll)).keyboard_action(
                    "replace-all",
                    search.has_matches().then(|| message(Event::Replace(true)))
                )
            ]
            .spacing(6),
        );
    }
    content.into()
}
pub(crate) fn file_panel<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    if app.text_search.saved.is_none() && !app.text_search.pinned {
        return base;
    }
    let mut content = column![];
    if let Some(saved) = app
        .text_search
        .saved
        .as_ref()
        .filter(|search| app.workspace.directory() == Some(&search.root))
    {
        content = content.push(focus::panel(
            button(
                row![
                    icons::icon(icons::Icon::Search, theme::MUTED),
                    text(saved.query.clone()).size(12)
                ]
                .spacing(8),
            )
            .style(theme::action(false))
            .keyboard_action("search-restore", message(Event::Restore)),
        ));
    }
    if app.text_search.pinned
        && let Some(search) = &app.text_search.project
    {
        return content
            .push(context_menu::on_focused_key(
                focus::toolbar(project_view(app, search)),
                move |event| key(event, true, app),
            ))
            .height(Length::Fill)
            .into();
    }
    content.push(base).height(Length::Fill).into()
}

pub(crate) fn file_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let window: Element<'_, Message> = match app
        .file_search()
        .filter(|_| app.navigation != crate::app::Navigation::Settings && !app.text_search.pinned)
    {
        Some(search) => {
            let heading = modal::header(
                text(app.i18n.text(Key::FindFile))
                    .font(theme::semibold())
                    .size(15),
            );
            context_menu::on_focused_key(
                focus::floating_toolbar(search_window(
                    app,
                    false,
                    heading,
                    controls(app, search, false),
                    false,
                )),
                move |event| key(event, false, app),
            )
        }
        None => space().into(),
    };
    stack![base, window].into()
}
fn key(event: &iced::keyboard::Event, project: bool, app: &App) -> Option<Message> {
    use iced::keyboard::{Event as K, Key, key::Named};
    let K::KeyPressed {
        key,
        physical_key,
        modifiers,
        repeat: false,
        ..
    } = event
    else {
        return None;
    };
    if *key == Key::Named(Named::Escape) {
        return Some(message(Event::Close(project)));
    }
    let bindings = &app.workspace.preferences.shortcuts;
    let matches = |command| {
        !bindings.conflict(command)
            && crate::ui::shortcuts::matches(
                &bindings.binding(command),
                key,
                *physical_key,
                *modifiers,
            )
    };
    if matches(Command::CloseTab) {
        return Some(Message::CloseActiveTab);
    }
    if matches(Command::NextMatch) {
        return Some(message(Event::Move(project, true)));
    }
    if matches(Command::PreviousMatch) {
        return Some(message(Event::Move(project, false)));
    }
    if !project && matches(Command::ReplaceInFile) {
        return Some(message(Event::OpenReplace));
    }
    if matches(Command::Search) || (project && matches(Command::FindInFiles)) {
        return Some(message(Event::Open(project)));
    }
    None
}

// Keep editing keys in the text field and button activation on the focused button.
fn search_field<'a>(field: impl Into<Element<'a, Message>>, project: bool) -> Element<'a, Message> {
    context_menu::on_focused_key(field, move |event| match_key(event, project, false))
}

fn match_key(event: &iced::keyboard::Event, project: bool, list: bool) -> Option<Message> {
    use iced::keyboard::{Event as K, Key, Modifiers, key::Named};
    let K::KeyPressed {
        key: Key::Named(key),
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    if list && *modifiers == Modifiers::SHIFT && matches!(key, Named::ArrowUp | Named::ArrowDown) {
        return Some(message(Event::AdjustPanes(*key == Named::ArrowDown)));
    }
    if *key == Named::Enter && !project && *modifiers == Modifiers::SHIFT {
        return Some(message(Event::Move(false, false)));
    }
    if !modifiers.is_empty() {
        return None;
    }
    Some(message(match key {
        Named::Enter if project && !repeat => Event::Activate,
        Named::Enter if !project => Event::Move(false, true),
        Named::ArrowUp if project => Event::Move(true, false),
        Named::ArrowDown if project => Event::Move(true, true),
        Named::PageUp if project => Event::ResultPage(false),
        Named::PageDown if project => Event::ResultPage(true),
        Named::Home if list => Event::Jump(0),
        Named::End if list => Event::Jump(usize::MAX),
        _ => return None,
    }))
}
pub(crate) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(search) = app
        .text_search
        .project
        .as_ref()
        .filter(|_| !app.text_search.pinned)
    else {
        return context_menu::idle(base);
    };
    let popup = modal::backdrop(base, project_view(app, search), message(Event::Close(true)));
    context_menu::on_key(popup, move |event| key(event, true, app))
}
fn project_view<'a>(app: &'a App, search: &'a Search) -> Element<'a, Message> {
    let mut heading = modal::header(modal::title(app.i18n.text(Key::FindFiles)));
    if search.has_matches() {
        heading = heading.push(
            text(search.results.hits.len().to_string())
                .size(12)
                .style(theme::MUTED.text()),
        );
    }
    let filters = row![
        theme::compact_button(app.i18n.text(Key::FindProjectScope))
            .style(theme::action(search.folder.is_empty()))
            .keyboard_action("search-root", message(Event::Folder(String::new()))),
        search_field(
            theme::compact_field(&app.i18n.text(Key::FindFolder), &search.folder)
                .style(theme::validated_input(
                    search.error == Some(Key::FindFolderInvalid),
                ))
                .on_input(|value| message(Event::Folder(value))),
            true
        ),
        search_field(
            theme::compact_field(&app.i18n.text(Key::FindMask), &search.mask)
                .on_input(|value| message(Event::Mask(value))),
            true
        )
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);

    let has_results = search.has_matches();
    let mut body = column![controls(app, search, true), filters].spacing(8);
    if !search.busy && search.error.is_none() {
        if has_results {
            body = body.push(search_panes(app, search, search.preview.as_deref()));
            let mut actions = modal::actions();
            if !app.text_search.pinned {
                actions = actions.push(
                    theme::text_button(app.i18n.text(Key::FindPin))
                        .keyboard_action("search-pin", message(Event::Pin)),
                );
            }
            body = body.push(actions.push(refresh_button(app)));
        } else if !search.query.is_empty() {
            body = body.push(
                container(
                    row![
                        icons::sized_icon(icons::Icon::Search, theme::MUTED, 16.),
                        text(app.i18n.text(Key::FindNoResults))
                            .width(Length::Fill)
                            .size(13)
                            .style(theme::MUTED.text()),
                        refresh_button(app),
                    ]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
                )
                .padding([5, 8])
                .width(Length::Fill)
                .style(theme::search_panel),
            );
        }
    }
    if app.text_search.pinned {
        container(
            column![
                heading.push(compact(app, "×", Key::FindClose, Event::Close(true), false)),
                body
            ]
            .spacing(8),
        )
        .width(Length::Fill)
        .max_width(920)
        .padding(12)
        .style(theme::panel)
        .into()
    } else {
        search_window(app, true, heading, body.into(), has_results)
    }
}

fn search_window<'a>(
    app: &'a App,
    project: bool,
    heading: Row<'a, Message>,
    body: Element<'a, Message>,
    fill_body: bool,
) -> Element<'a, Message> {
    use floating::{Anchor, Bounds, Placement};
    let (placement, bounds, id) = if project {
        (
            app.text_search.project_window,
            Bounds {
                width: 920.,
                height: fill_body.then_some(440.),
                minimum: Size::new(440., if fill_body { 340. } else { 138. }),
                anchor: Anchor::Center {
                    top: theme::SEARCH_OVERLAY_TOP_INSET,
                },
            },
            "project-search-window",
        )
    } else {
        (
            app.text_search.file_window,
            Bounds {
                width: 620.,
                height: None,
                minimum: Size::new(400., 90.),
                anchor: Anchor::Right { top: 60. },
            },
            "file-search-window",
        )
    };
    let title = focus::setting(
        bounds.title_id(),
        heading.width(Length::Fill),
        message(Event::Place(project, Placement::default())),
    );
    let heading = row![crate::ui::tooltip::view(
        title,
        text(app.i18n.text(Key::FindWindowKeys)).size(12),
        crate::ui::tooltip::Position::Bottom
    )]
    .align_y(iced::Alignment::Center)
    .spacing(8)
    .push(compact(
        app,
        "×",
        Key::FindClose,
        Event::Close(project),
        false,
    ))
    .height(26.);
    let body: Element<'_, Message> = if fill_body {
        body
    } else {
        scrollable(body)
            .width(Length::Fill)
            .style(theme::scroll)
            .into()
    };
    let content = container(column![heading, body].width(Length::Fill).spacing(8))
        .id(id)
        .padding(12)
        .width(Length::Fill)
        .style(theme::dialog);
    floating::panel(content.into(), placement, bounds, move |placement| {
        message(Event::Place(project, placement))
    })
}

fn refresh_button(app: &App) -> Element<'_, Message> {
    theme::text_button(app.i18n.text(Key::FindRefresh))
        .keyboard_action("search-refresh", message(Event::Refresh))
}

fn search_panes<'a>(
    app: &'a App,
    search: &'a Search,
    preview: Option<&'a source::Preview>,
) -> Element<'a, Message> {
    let panes = if preview.is_some() {
        &app.text_search.panes.0
    } else {
        crate::app::text_search::SearchPanes::results_only()
    };
    pane_grid(panes, |_, pane, maximized| {
        let content: Element<'_, Message> = match pane {
            SearchPane::Results => column![results(app, search)]
                .extend((!maximized).then(|| {
                    container(
                        container(rule::horizontal(2).style(|theme| rule::Style {
                            color: theme::FAINT.resolve(theme),
                            ..rule::default(theme.native())
                        }))
                        .width(32),
                    )
                    .center_x(Length::Fill)
                    .id("project-search-divider")
                    .into()
                }))
                .into(),
            SearchPane::Preview => preview.map_or_else(
                || space().into(),
                |preview| preview_view(app, preview, &search.root),
            ),
        };
        pane_grid::Content::new(content)
    })
    .spacing(6)
    .min_size(88)
    .on_resize(8, |event| message(Event::ResizePanes(event)))
    .style(theme::panes)
    .into()
}

fn results<'a>(app: &'a App, search: &'a Search) -> Element<'a, Message> {
    let rows = search
        .snippet_window
        .clone()
        .zip(search.snippets.iter())
        .map(|(index, snippet)| {
            let hit = &search.results.hits[index];
            button(
                row![
                    container(colored_source(app, snippet, 18.))
                        .width(Length::FillPortion(3))
                        .clip(true),
                    container(ellipsis::text(
                        location(&search.root, &hit.path, hit.found.line),
                        12.
                    ))
                    .width(Length::FillPortion(2))
                    .style(|theme| container::Style::default().color(theme::MUTED.resolve(theme)))
                ]
                .height(Length::Fill)
                .align_y(iced::Alignment::Center)
                .spacing(12),
            )
            .width(Length::Fill)
            .height(RESULT_HEIGHT)
            .padding([0, 8])
            .clip(true)
            .on_press(message(Event::Select(index)))
            .style(theme::search_result(index == search.selected))
            .into()
        });
    let list = container(
        scrollable(column(rows))
            .id(RESULTS_ID)
            .height(Length::Fill)
            .style(theme::scroll),
    )
    .width(Length::Fill)
    .style(theme::search_panel);
    context_menu::on_focused_key(
        focus::setting("search-results-list", list, message(Event::Activate)),
        |event| match_key(event, true, true),
    )
}

fn preview_view<'a>(
    app: &'a App,
    preview: &'a source::Preview,
    root: &Path,
) -> Element<'a, Message> {
    let end = preview.first_line + preview.line_count;
    let gutter_width = (end.saturating_sub(1).ilog10() + 1) as f32 * 8.;
    let numbers = column((preview.first_line..end).map(|line| {
        text(line.to_string())
            .font(theme::selected_code_font(
                app.workspace.preferences.code_font,
            ))
            .size(12)
            .width(gutter_width)
            .height(PREVIEW_LINE_HEIGHT)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Center)
            .style(
                if line == preview.selected_line {
                    theme::TEXT
                } else {
                    theme::MUTED
                }
                .text(),
            )
            .into()
    }));
    let source = row![
        numbers,
        colored_source(app, &preview.code, PREVIEW_LINE_HEIGHT)
    ]
    .spacing(12);
    let header = row![
        icons::sized_icon(icons::Icon::Code, theme::MUTED, 15.),
        ellipsis::text(location(root, &preview.path, preview.selected_line), 12.),
    ]
    .align_y(iced::Alignment::Center)
    .spacing(6);

    let pane = container(column![
        container(header).padding([6, 8]),
        iced::widget::rule::horizontal(1).style(|theme| iced::widget::rule::Style {
            color: theme::LINE.resolve(theme),
            ..iced::widget::rule::default(theme.native())
        }),
        scrollable(container(source).padding([PREVIEW_LINE_INSET, 8.]))
            .id(PREVIEW_ID)
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(scrollable::Direction::Both {
                horizontal: scrollable::Scrollbar::default(),
                vertical: scrollable::Scrollbar::default(),
            })
            .style(theme::scroll)
    ])
    .width(Length::Fill)
    .style(theme::search_preview);
    context_menu::on_focused_key(
        focus::adjustable("search-preview-scroll", pane, |right| {
            message(Event::ScrollPreview(if right { 48. } else { -48. }, 0.))
        }),
        |event| {
            use iced::keyboard::{Event as K, Key, key::Named};
            let K::KeyPressed {
                key: Key::Named(key),
                modifiers,
                ..
            } = event
            else {
                return None;
            };
            if !modifiers.is_empty() {
                return None;
            }
            let lines = match key {
                Named::ArrowUp => -1.,
                Named::ArrowDown => 1.,
                Named::PageUp => -6.,
                Named::PageDown => 6.,
                _ => return None,
            };
            Some(message(Event::ScrollPreview(
                0.,
                lines * PREVIEW_LINE_HEIGHT,
            )))
        },
    )
}

pub(crate) fn reveal_preview_match(
    preview: &source::Preview,
    reset_horizontal: bool,
) -> Task<Message> {
    let line = preview.selected_line.saturating_sub(preview.first_line);
    widget::operate(RevealPreview {
        target: PREVIEW_ID.into(),
        line_center: PREVIEW_LINE_INSET + (line as f32 + 0.5) * PREVIEW_LINE_HEIGHT,
        reset_horizontal,
    })
}

struct RevealPreview {
    target: Id,
    line_center: f32,
    reset_horizontal: bool,
}

impl Operation<Message> for RevealPreview {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<Message>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.target) {
            state.scroll_to(widget::operation::scrollable::AbsoluteOffset {
                x: self.reset_horizontal.then_some(0.),
                y: Some(
                    (self.line_center - bounds.height / 2.)
                        .clamp(0., (content.height - bounds.height).max(0.)),
                ),
            });
        }
    }
}

fn location(root: &Path, path: &Path, line: usize) -> String {
    let path = path.strip_prefix(root).unwrap_or(path);
    format!("{}:{line}", path.display())
}

fn colored_source<'a>(
    app: &App,
    snippet: &'a source::Snippet,
    line_height: f32,
) -> Element<'a, Message> {
    let palette = app.theme();
    rich_text::<(), Message, _, _>(code::emphasized_spans(
        &snippet.colors,
        &snippet.matches,
        theme::CODE_SELECTION.resolve(&palette),
        &palette,
    ))
    .font(theme::selected_code_font(
        app.workspace.preferences.code_font,
    ))
    .size(13)
    .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
        line_height,
    )))
    .wrapping(iced::widget::text::Wrapping::None)
    .into()
}
