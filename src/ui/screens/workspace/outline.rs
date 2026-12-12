//! Project bookmarks and active document structure share the resizable file panel.
use super::column;
use super::*;
use crate::{
    app::outline::Event,
    domain::{
        language::outline::{Item, Kind},
        workspace::FilePanel,
    },
};
use Message::Outline as send;
use std::collections::BTreeMap;

pub(super) fn controls(app: &App, panel: FilePanel) -> Element<'_, Message> {
    let mut bar = row![].align_y(Alignment::Center);
    if panel == FilePanel::Bookmarks {
        bar = bar.push(IconButton::Small.view(
            &app.i18n,
            Icon::Bookmark,
            Key::ToggleBookmark,
            app.bookmark_target().map(|_| send(Event::Toggle)),
        ));
    }
    for (icon, key, expand) in [
        (Icon::ExpandLines, Key::OutlineExpand, true),
        (Icon::CollapseLines, Key::OutlineCollapse, false),
    ] {
        bar = bar.push(IconButton::Small.view(
            &app.i18n,
            icon,
            key,
            Some(send(Event::Expand(expand))),
        ));
    }
    bar.push(tooltip::view(
        context_menu::anchored(
            container(sized_icon(Icon::Eye, theme::MUTED, 16.)).padding(4),
            |p| send(Event::Menu(Some(p))),
        ),
        text(app.i18n.text(Key::OutlineOptions)),
        tooltip::Position::Bottom,
    ))
    .push(IconButton::Small.button(Icon::Minus, Some(Message::ToggleFilePanel(panel)), false))
    .into()
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(point) = app.outline.menu else {
        return context_menu::idle(base);
    };
    context_menu::overlay(
        base,
        point,
        Size::new(255., 92.),
        move || {
            let option = |key, active, event| {
                context_menu::row(context_menu::icon_label(
                    if active { Some(Icon::Check) } else { None },
                    app.i18n.text(key),
                ))
                .on_press(send(event))
            };
            if app.lower_file_panel() == Some(FilePanel::Bookmarks) {
                column![option(Key::OutlineGroup, !app.outline.flat, Event::Group)].into()
            } else {
                column![
                    option(Key::OutlineSort, app.outline.alphabetical, Event::Sort),
                    option(Key::OutlineFields, !app.outline.hide_fields, Event::Fields)
                ]
                .into()
            }
        },
        send(Event::Menu(None)),
    )
}

fn arrow<'a>(closed: bool, event: Event) -> Element<'a, Message> {
    IconButton::Small
        .button(
            if closed { Icon::Right } else { Icon::Down },
            Some(send(event)),
            false,
        )
        .into()
}

pub(super) fn view(app: &App, panel: FilePanel) -> Element<'_, Message> {
    let state = &app.outline;
    let query = state.query.to_lowercase();
    let mut list = column![
        theme::text_field(&app.i18n.text(Key::OutlineFilter), &state.query)
            .on_input(|q| send(Event::Filter(q)))
    ]
    .spacing(2);
    let mut count = 0;
    if panel == FilePanel::Bookmarks {
        let mut groups = BTreeMap::new();
        for (i, mark) in app.bookmarks().iter().enumerate() {
            if !query.is_empty()
                && !mark.label.to_lowercase().contains(&query)
                && !mark.path.to_string_lossy().to_lowercase().contains(&query)
            {
                continue;
            }
            let group = if state.flat { None } else { Some(&mark.path) };
            groups.entry(group).or_insert_with(Vec::new).push((i, mark));
        }
        let current = app.bookmark_target();
        for (path, mut marks) in groups {
            count += 1;
            if let Some(path) = path {
                let closed = state.folded.contains(path) && query.is_empty();
                list = list.push(
                    row![
                        arrow(closed, Event::Folder(path.clone())),
                        button(ellipsis::text(path.to_string_lossy(), 13.))
                            .style(theme::action(false))
                            .padding(2)
                            .width(Length::Fill)
                            .on_press(send(Event::Folder(path.clone())))
                    ]
                    .align_y(Alignment::Center),
                );
                if closed {
                    continue;
                }
                marks.sort_by_key(|(_, mark)| mark.line);
            }
            for (i, mark) in marks {
                if let Some((index, label)) = &state.editing
                    && *index == i
                {
                    list = list.push(row![
                        theme::text_field(&app.i18n.text(Key::BookmarkLabel), label)
                            .on_input(|s| send(Event::Label(s)))
                            .on_submit(send(Event::Apply)),
                        IconButton::Small.button(Icon::Check, Some(send(Event::Apply)), false),
                        IconButton::Small.button(Icon::Close, Some(send(Event::Cancel)), false)
                    ]);
                    continue;
                }
                let active = current
                    .as_ref()
                    .is_some_and(|(p, l)| p == &mark.path && *l == mark.line);
                let title = if state.flat {
                    format!("{} {}", mark.path.display(), mark.label)
                } else if mark.label.is_empty() {
                    mark.path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                } else {
                    mark.label.clone()
                };
                list = list.push(
                    row![
                        button(
                            row![
                                sized_icon(Icon::Bookmark, theme::BLUE, 14.),
                                text((u64::from(mark.line) + 1).to_string()).size(13),
                                ellipsis::text(title, 13.)
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center)
                        )
                        .padding([3, 6])
                        .width(Length::Fill)
                        .style(theme::search_result(active))
                        .on_press(send(Event::Go(i))),
                        IconButton::Small.view(
                            &app.i18n,
                            Icon::Rename,
                            Key::BookmarkLabel,
                            Some(send(Event::Rename(i)))
                        ),
                        IconButton::Small.view(
                            &app.i18n,
                            Icon::Trash,
                            Key::BookmarkRemove,
                            Some(send(Event::Remove(i)))
                        )
                    ]
                    .align_y(Alignment::Center),
                );
            }
        }
    } else {
        let items = &state.items;
        let active = app
            .bookmark_target()
            .and_then(|(_, line)| items.iter().rposition(|item| item.position.line <= line));
        let mut indices = Vec::new();
        collect(items, 0, items.len(), state, &query, &mut indices);
        count = indices.len();
        for (i, children) in indices {
            let item = &items[i];
            let (icon, color) = match item.kind {
                Kind::Section => (Icon::List, theme::MUTED),
                Kind::Field => (Icon::Tag, theme::PURPLE),
                Kind::Value => (Icon::Cube, theme::ICON_ORANGE),
                Kind::Type => (Icon::Structure, theme::BLUE),
                Kind::Function => (Icon::Code, theme::GREEN),
                Kind::Tag => (Icon::Code, theme::BLUE),
            };
            let mut line = row![space().width(if query.is_empty() {
                item.depth.min(9) as f32 * 14.
            } else {
                0.
            })]
            .align_y(Alignment::Center);
            line = if children && query.is_empty() {
                line.push(arrow(state.collapsed.contains(&i), Event::Fold(i)))
            } else {
                line.push(space().width(22))
            };
            let label = row![
                sized_icon(icon, color, 14.),
                ellipsis::text(&item.name, 13.),
                text((item.position.line + 1).to_string())
                    .size(11)
                    .style(theme::MUTED.text())
            ]
            .align_y(Alignment::Center)
            .spacing(6);
            list = list.push(
                line.push(
                    button(label)
                        .padding([3, 4])
                        .width(Length::Fill)
                        .style(theme::search_result(active == Some(i)))
                        .on_press(send(Event::Go(i))),
                ),
            );
        }
    }
    if count == 0 {
        let key = if !query.is_empty() {
            Key::SearchNoResults
        } else if panel == FilePanel::Bookmarks {
            Key::BookmarksEmpty
        } else {
            Key::OutlineEmpty
        };
        list = list.push(
            container(text(app.i18n.text(key)).size(13).style(theme::MUTED.text())).padding(8),
        );
    }
    list.into()
}

fn collect(
    items: &[Item],
    mut start: usize,
    end: usize,
    state: &crate::app::outline::State,
    query: &str,
    out: &mut Vec<(usize, bool)>,
) {
    let mut groups = Vec::new();
    while start < end {
        let i = start;
        start += 1;
        while start < end && items[start].depth > items[i].depth {
            start += 1
        }
        if !state.hide_fields || items[i].kind != Kind::Field {
            groups.push((i, start));
        }
    }
    if state.alphabetical {
        groups.sort_by_cached_key(|(i, _)| items[*i].name.to_lowercase());
    }
    for (i, stop) in groups {
        let children = i + 1 < stop;
        if query.is_empty() || items[i].name.to_lowercase().contains(query) {
            out.push((i, children));
        }
        if children && (!query.is_empty() || !state.collapsed.contains(&i)) {
            collect(items, i + 1, stop, state, query, out);
        }
    }
}
