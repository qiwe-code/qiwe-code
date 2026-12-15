use crate::ui::theme::iced;
use crate::{
    app::{App, Message},
    modules::git,
};
pub(super) fn context(app: &App) -> git::View<'_> {
    use git::actions::bulk::Action;
    git::View {
        state: &app.modules.git,
        tabs: &app.logs.labels,
        editor_log: false,
        i18n: &app.i18n,
        repository: &app.repository,
        repository_error: app.repository_error,
        loading: app.loading,
        active_runs: match &app.modules.pipelines.pipelines {
            crate::modules::pipelines::PipelineState::Ready(runs) => runs,
            _ => &[],
        },
        confirmations: app.staged_confirmations(),
        skipped_confirmations: &app.workspace.preferences.confirmations.skipped,
        bulk_allowed: [
            app.bulk_allowed(Action::Push),
            app.bulk_allowed(Action::Delete),
            app.bulk_allowed(Action::Pull),
        ],
    }
}
pub(crate) fn view(app: &App) -> iced::Element<'_, Message> {
    log_view(app, app.logs.active, false)
}

pub(super) fn activity(app: &App) -> Option<iced::Element<'_, Message>> {
    if !app.module_enabled(crate::modules::ModuleId::Git) {
        return None;
    }
    git::activity(context(app)).map(|activity| activity.map(crate::app::modules::git_message))
}

use crate::{
    app::logs::{Event, FileLog, OptionKey as Opt, Popup},
    i18n::{FluentArgs, Key},
    modules::git::log::Action,
    ui::{
        context_menu, ellipsis, focus,
        focus::KeyboardButton,
        icons::{Icon, sized_icon},
        presentation::{IconButton, divider, error_key, vertical_divider},
        theme,
    },
};
use iced::{
    Alignment, Element, Length, Size,
    widget::{Column, button, column, container, row, scrollable, space, text},
};

pub(super) fn editor(app: &App, id: u64) -> Element<'_, Message> {
    log_view(app, id, true)
}

fn log_view(app: &App, id: u64, editor_log: bool) -> Element<'_, Message> {
    let mut ctx = context(app);
    let Some(log) = app.logs.extra.get(&id) else {
        return git::view(ctx).map(crate::app::modules::git_message);
    };
    ctx.state = &log.git;
    ctx.repository = &log.repo;
    ctx.repository_error = log.error;
    ctx.loading = log.loading;
    ctx.editor_log = editor_log;
    if let Some(file) = &log.file {
        return column![
            container(
                row![
                    git::log_tabs(ctx).map(crate::app::modules::git_message),
                    focus::panel(IconButton::Compact.keyboard_view(
                        "file-history-hide",
                        &app.i18n,
                        Icon::Minus,
                        Key::HidePanel,
                        Some(crate::app::modules::git_message(git::Event::Hide))
                    ))
                ]
                .align_y(Alignment::Center)
            )
            .height(theme::PANEL_HEADER_HEIGHT)
            .align_y(Alignment::Center),
            divider(),
            file_history(app, file)
        ]
        .height(Length::Fill)
        .into();
    }
    git::view(ctx).map(move |event| scope(id, event))
}

fn scope(id: u64, event: git::Event) -> Message {
    Message::LogEvent(id, Box::new(crate::app::modules::git_message(event)))
}

fn history(event: Event) -> Message {
    Message::FileHistory(event)
}

fn file_history<'a>(app: &'a App, file: &'a FileLog) -> Element<'a, Message> {
    let t = |k| app.i18n.text(k);
    let has = |key| file.options.contains(&key);
    let reference = file
        .reference
        .strip_prefix("refs/heads/")
        .or_else(|| file.reference.strip_prefix("refs/remotes/"))
        .unwrap_or(&file.reference);
    let branch = focus::menu_trigger(
        "file-history-branches",
        container(
            theme::compact_button(format!("{} · {} ⌄", t(Key::GitLogBranch), reference))
                .style(theme::action(false)),
        )
        .max_width(220)
        .id("history-branch"),
        |p| history(Event::Popup(Some((Popup::Branches, p)))),
    );
    let tool =
        |id, icon, key, event| IconButton::Compact.keyboard_view(id, &app.i18n, icon, key, event);
    let toolbar = row![
        theme::compact_field(&t(Key::SearchCommits), &file.query)
            .id("file-history-search")
            .on_input(|query| history(Event::Search(query)))
            .width(165),
        branch,
        tool(
            "file-history-refresh",
            Icon::Refresh,
            Key::Refresh,
            Some(history(Event::Refresh))
        ),
        tool(
            "file-history-diff",
            Icon::SplitDiff,
            Key::GitLogDiff,
            file.selected
                .and_then(|i| file.rows.get(i))
                .filter(|row| file.files.iter().any(|change| change.path == row.path))
                .map(|_| history(Event::Diff(None)))
        ),
        tool(
            "file-history-affected",
            Icon::List,
            Key::GitLogAffected,
            Some(history(Event::Toggle(Opt::Affected)))
        ),
        focus::menu_trigger(
            "file-history-options",
            container(IconButton::Compact.view(&app.i18n, Icon::Eye, Key::GitLogView, None))
                .id("history-options"),
            |p| history(Event::Popup(Some((Popup::Options, p))))
        ),
    ]
    .align_y(Alignment::Center)
    .spacing(3);
    let toolbar = focus::toolbar(
        scrollable(toolbar)
            .direction(iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill),
    );
    let mut left = column![
        iced::widget::responsive(move |size| revision_list(app, file, size.height))
            .height(Length::Fill)
    ]
    .width(Length::Fill);
    if has(Opt::Details)
        && let Some(row) = file.selected.and_then(|i| file.rows.get(i))
    {
        let details = column![
            container(
                text(format!(
                    "{} · {} · {}",
                    row.commit.author, row.committed, row.commit.id
                ))
                .size(12)
            )
            .id("file-history-details-heading"),
            text(&row.commit.subject).size(12),
        ]
        .width(Length::Fill)
        .padding(6);
        left = left.push(divider()).push(focus::panel(focus::reading(
            "file-history-details",
            container(scrollable(details).style(theme::scroll)).max_height(88),
        )));
    }
    let mut right = Column::new().width(Length::Fill);
    if has(Opt::Affected) {
        let files = Column::with_children(file.files.iter().enumerate().map(|(index, f)| {
            let action = history(Event::Diff(Some(index)));
            focus::tree_row(
                format!("affected-{}-{index}", app.logs.active),
                button(ellipsis::text(format!("{}  {}", f.status, f.path), 12.))
                    .width(Length::Fill)
                    .style(theme::action(false))
                    .on_press(action.clone()),
                action,
                0,
                None,
                None,
            )
        }));
        right = right.push(focus::file_list(
            scrollable(files)
                .height(Length::Fill)
                .style(theme::scroll)
                .into(),
            false,
        ));
    }
    if has(Opt::Preview) {
        let patch = git::patch_view(&file.patch);
        right = right.push(if file.patch.is_empty() {
            patch
        } else {
            focus::panel(focus::reading("file-history-patch", patch))
        });
    }
    let body: Element<'_, Message> = if !has(Opt::Preview) && !has(Opt::Affected) {
        left.into()
    } else if has(Opt::Below) {
        column![
            left.height(Length::Fill),
            divider(),
            right.height(Length::Fill)
        ]
        .into()
    } else {
        row![left, vertical_divider(), right]
            .height(Length::Fill)
            .into()
    };
    container(column![container(toolbar).padding([2, 6]), divider(), body])
        .height(Length::Fill)
        .style(theme::panel)
        .into()
}

pub(super) fn popup<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let t = move |key| app.i18n.text(key);
    use git::log::Panel;
    let dismiss = Message::Log(Action::Menu(None));
    if let Some((_, commit, path)) = &app.logs.revert {
        use crate::ui::modal;
        let cancel = Message::Log(Action::CancelRevert);
        let dialog = modal::content(t(Key::GitFileRevert))
            .push(text(t(Key::GitRevertPrompt)))
            .push(text(format!("{} · {}", &commit.id[..8], path)).size(13))
            .push(
                modal::actions()
                    .push(
                        theme::text_button(t(Key::Cancel))
                            .keyboard_action("cancel-file-revert", cancel.clone()),
                    )
                    .push(
                        theme::text_button(t(Key::GitFileRevert))
                            .style(theme::danger)
                            .keyboard_action(
                                "confirm-file-revert",
                                Message::Log(Action::ApplyRevert),
                            ),
                    ),
            );
        return modal::overlay(base, dialog.into(), 520., cancel);
    }
    if let Some((id, p, skip)) = app.logs.tools {
        let mut ctx = context(app);
        if let Some(log) = app.logs.extra.get(&id) {
            ctx.state = &log.git;
            ctx.repository = &log.repo;
        }
        return context_menu::overlay(
            base,
            p,
            Size::new(330., 320.),
            move || {
                let mut items = Column::new();
                for (_, symbol, key, active, mut msg) in git::tools(ctx).into_iter().skip(skip) {
                    if symbol == Icon::Settings {
                        msg = Some(git::Event::BranchSelection(
                            git::selection::Event::Settings(Some(p)),
                        ));
                    }
                    let label = row![
                        sized_icon(
                            symbol,
                            if msg.is_none() {
                                theme::FAINT
                            } else {
                                theme::MUTED
                            },
                            15.
                        ),
                        text(t(key)).size(13)
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center);
                    items = items.push(
                        context_menu::row(label)
                            .style(theme::action(active))
                            .on_press_maybe(
                                msg.map(|e| Message::Log(Action::Tool(id, Box::new(e)))),
                            ),
                    );
                }
                container(scrollable(items).style(theme::scroll))
                    .max_height(300)
                    .into()
            },
            dismiss,
        );
    }
    if let Some((id, p)) = app.logs.options {
        let files = &app
            .logs
            .extra
            .get(&id)
            .map_or(&app.modules.git, |l| &l.git)
            .files;
        return context_menu::overlay(
            base,
            p,
            Size::new(275., 120.),
            move || {
                let mut items = Column::new();
                for (enabled, key, event) in [
                    (!files.flat, Key::CommitDirectories, Panel::Group),
                    (!files.hide_details, Key::GitLogDetails, Panel::Details),
                    (files.preview, Key::GitLogPreview, Panel::Preview),
                ] {
                    if key == Key::GitLogDetails {
                        items = items.push(context_menu::separator());
                    }
                    items = items.push(
                        context_menu::row(
                            row![ellipsis::text(t(key), 13.)]
                                .extend(enabled.then(|| sized_icon(Icon::Check, theme::BLUE, 14.))),
                        )
                        .on_press(Message::Log(Action::Panel(id, event))),
                    );
                }
                items.into()
            },
            dismiss,
        );
    }
    if let Some(point) = app.logs.menu {
        return context_menu::overlay(
            base,
            point,
            Size::new(335., 120.),
            move || {
                let mut items = column![
                    context_menu::action(Key::GitEditorLog, t(Key::GitEditorLog))
                        .on_press(Message::Log(Action::Editor))
                ];
                if let Some((_, path)) = app.history_target() {
                    let mut args = FluentArgs::new();
                    args.set("file", path.rsplit('/').next().unwrap_or_default());
                    let command = crate::domain::shortcuts::Command::FileHistory;
                    let shortcuts = &app.workspace.preferences.shortcuts;
                    let mut label = context_menu::label(
                        Key::GitFileHistory,
                        app.i18n.format(Key::GitFileHistory, &args),
                    );
                    if !shortcuts.conflict(command) {
                        label = label.push(
                            text(shortcuts.binding(command).compact_label())
                                .size(12)
                                .style(theme::MUTED.text()),
                        );
                    }
                    items = items
                        .push(context_menu::row(label).on_press(Message::Log(Action::History)));
                }
                items
                    .push(context_menu::separator())
                    .push(
                        context_menu::action(Key::Settings, t(Key::Settings))
                            .on_press(Message::Navigate(crate::app::Navigation::Settings)),
                    )
                    .into()
            },
            Message::Log(Action::Menu(None)),
        );
    }
    if let Some((kind, point)) = app.logs.popup
        && let Some(file) = app
            .logs
            .extra
            .get(&app.logs.active)
            .and_then(|log| log.file.as_ref())
    {
        return context_menu::overlay(
            base,
            point,
            Size::new(280., 320.),
            move || {
                let mut items = Column::new();
                match kind {
                    Popup::Branches => {
                        items = items.push(
                            context_menu::row(text("HEAD").size(13))
                                .on_press(history(Event::Branch("HEAD".into()))),
                        );
                        if let Some(repo) = app
                            .repository
                            .as_ref()
                            .and_then(|repos| repos.get(&file.root))
                        {
                            for b in &repo.branches {
                                items = items.push(
                                    context_menu::row(ellipsis::text(b.name.as_str(), 13.))
                                        .style(theme::action(b.reference == file.reference))
                                        .on_press(history(Event::Branch(b.reference.clone()))),
                                );
                            }
                        }
                    }
                    Popup::Options => {
                        for (option, key) in [
                            (Opt::Time, Key::GitLogTime),
                            (Opt::Author, Key::GitLogAuthor),
                            (Opt::Hash, Key::GitLogHash),
                            (Opt::Date, Key::GitLogDate),
                            (Opt::Signature, Key::GitLogSignature),
                            (Opt::Details, Key::GitLogDetails),
                            (Opt::Preview, Key::GitLogPreview),
                            (Opt::Below, Key::GitLogBelow),
                        ] {
                            if matches!(option, Opt::Author | Opt::Details) {
                                items = items.push(context_menu::separator());
                            }
                            items = items.push(
                                context_menu::row(
                                    row![ellipsis::text(t(key), 13.)].extend(
                                        file.options
                                            .contains(&option)
                                            .then(|| sized_icon(Icon::Check, theme::BLUE, 14.)),
                                    ),
                                )
                                .on_press(history(Event::Toggle(option))),
                            );
                        }
                    }
                }
                container(scrollable(items).style(theme::scroll))
                    .max_height(300)
                    .into()
            },
            history(Event::Popup(None)),
        );
    }
    for id in [app.logs.active, app.preview().id] {
        if let Some(log) = app.logs.extra.get(&id)
            && (log.git.pane.settings.is_some() || log.git.filter.menu.is_some())
        {
            let mut ctx = context(app);
            ctx.state = &log.git;
            ctx.repository = &log.repo;
            return iced::widget::stack![
                base,
                git::overlay(ctx, space().width(Length::Fill).height(Length::Fill).into())
                    .map(move |e| scope(id, e))
            ]
            .into();
        }
    }
    context_menu::idle(base)
}

fn revision_list<'a>(app: &'a App, file: &'a FileLog, height: f32) -> Element<'a, Message> {
    let has = |key| file.options.contains(&key);
    let t = |k| app.i18n.text(k);
    let mut list = Column::new().width(Length::Fill);
    if let Some(error) = file.error {
        list = list.push(text(t(error_key(error))).size(12));
    }
    if file.busy && file.rows.is_empty() {
        list = list.push(text(t(Key::Loading)).size(12));
    } else if file.rows.is_empty() && file.error.is_none() {
        list = list.push(text(t(Key::NoCommits)).size(12));
    }
    let total = file.result_count();
    if total == 0 && !file.rows.is_empty() {
        list = list.push(text(t(Key::NoResults)).size(12));
    }
    let id = app.logs.active;
    let window = focus::VirtualRows::new(total, 24., height, file.offset);
    let (first, end) = (window.start, window.end);
    list = list.push(space().height(first as f32 * 24.));
    for index in (first..end).filter_map(|position| file.result_index(position)) {
        let row = &file.rows[index];
        let c = &row.commit;
        let mut line = iced::widget::Row::new()
            .spacing(8)
            .align_y(Alignment::Center);
        if has(Opt::Author) {
            line = line.push(container(ellipsis::text(c.author.as_str(), 12.)).width(125));
        }
        if has(Opt::Date) {
            line = line.push(
                text(if has(Opt::Time) {
                    &row.committed
                } else {
                    &c.date
                })
                .size(12),
            );
        }
        if has(Opt::Signature) {
            line = line.push(text(&row.signature).font(iced::Font::MONOSPACE).size(12));
        }
        if has(Opt::Hash) {
            line = line.push(text(&c.id[..8]).size(12).font(iced::Font::MONOSPACE));
        }
        let action = history(Event::Select(index));
        list = list.push(focus::indexed_row(
            FileLog::row_id(id, index),
            format!("revision:{id}:{}", c.id),
            button(line.push(ellipsis::text(c.subject.as_str(), 12.)))
                .width(Length::Fill)
                .height(24)
                .padding([4, 8])
                .style(theme::tree_item(file.selected == Some(index)))
                .on_press(action.clone()),
            action,
        ));
    }
    list = list.push(space().height((total - end) as f32 * 24.));
    let content = scrollable(list)
        .id("file-history-list")
        .on_scroll(|v| history(Event::Scroll(v.absolute_offset().y)))
        .height(Length::Fill)
        .style(theme::scroll);
    let Some(entry) = file.result_index(window.first_visible()) else {
        return content.into();
    };
    let list = focus::virtual_list(
        content,
        FileLog::row_id(id, entry).into(),
        move |row, key| {
            let (position, offset, _) = window.navigate(row, key)?;
            Some(history(Event::Focus(file.result_index(position)?, offset)))
        },
    );
    focus::retain_page(list, id, first)
}
