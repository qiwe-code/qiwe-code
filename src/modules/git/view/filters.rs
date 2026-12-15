use super::iced::widget::column;
use super::*;
use crate::modules::git::{
    actions::history::{Action, Event as History, Target},
    filter::{Event, Flag, Menu, Period},
};
use crate::ui::focus::KeyboardButton;
use crate::ui::icons::sized_icon;
use std::collections::BTreeSet;

pub(super) fn toolbar<'a>(app: View<'a>, width: f32) -> Element<'a, Message> {
    let f = &app.state.filter;
    let t = |k| app.i18n.text(k);
    let field = theme::compact_field(&t(Key::SearchCommits), &app.state.query)
        .id(app.state.widget_id("git-search"))
        .on_input(Message::Search)
        .width((width - 420.).clamp(96., 210.));
    let toggle = |id, label: &'static str, key, flag| {
        tooltip::view(
            button(text(label).size(12))
                .padding([4, 5])
                .style(theme::action(f.has(flag)))
                .keyboard_action(
                    app.state.widget_id(id),
                    Message::Filter(Event::Toggle(flag)),
                ),
            text(t(key)).size(12),
            tooltip::Position::Bottom,
        )
    };
    let dropdown = |key, menu, active: Option<String>, id| {
        let label = active.as_ref().map_or_else(|| t(key), |s| short(s, 13));
        focus::menu_trigger(
            app.state.widget_id(id),
            container(
                button(
                    row![
                        text(label).size(12).wrapping(text::Wrapping::None),
                        sized_icon(Icon::Down, theme::MUTED, 12.)
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center),
                )
                .padding([4, 5])
                .style(theme::action(active.is_some())),
            )
            .id(app.state.widget_id(id)),
            move |p| Message::Filter(Event::Open(menu, p)),
        )
    };
    let popup = |key, symbol, menu, id| {
        focus::menu_trigger(
            app.state.widget_id(id),
            container(tooltip::view(
                container(sized_icon(symbol, theme::MUTED, 16.)).center(24),
                text(t(key)).size(12),
                tooltip::Position::Bottom,
            ))
            .id(app.state.widget_id(id)),
            move |p| Message::Filter(Event::Open(menu, p)),
        )
    };
    let branch = app
        .state
        .branch
        .as_ref()
        .and_then(|k| {
            app.repository
                .as_ref()?
                .get(&k.root)?
                .branches
                .iter()
                .find(|b| b.reference == k.reference)
        })
        .map(|b| b.name.clone());
    let date = f.date.map(|d| match d {
        Period::Days(1) => t(Key::LogDay),
        Period::Days(_) => t(Key::LogWeek),
        Period::Range(a, b) => {
            if a == b {
                a.to_string()
            } else {
                format!("{a}…{b}")
            }
        }
    });
    let pick = app
        .state
        .selected_commit
        .clone()
        .filter(|_| !app.state.git_actions.pending)
        .map(|k| history::event(History::Choose(Target::Commit(k), Action::Pick)));
    let tools = row![
        field,
        toggle("log-regex", ".*", Key::LogRegex, Flag::Regex),
        toggle("log-case", "Cc", Key::LogCase, Flag::Case),
        dropdown(Key::GitLogBranch, Menu::Branch, branch, "log-branch"),
        dropdown(Key::LogUser, Menu::User, f.user.clone(), "log-user"),
        dropdown(Key::GitLogDate, Menu::Date, date, "log-date"),
        popup(Key::LogSort, Icon::SortLog, Menu::Sort, "log-sort")
    ]
    .align_y(Alignment::Center)
    .spacing(2);
    let right = row![
        container(IconButton::Compact.keyboard_view(
            app.state.widget_id("log-refresh-action"),
            app.i18n,
            Icon::Refresh,
            Key::Refresh,
            Some(Message::Refresh)
        ))
        .id(app.state.widget_id("git-refresh")),
        container(IconButton::Compact.keyboard_view(
            app.state.widget_id("log-pick-action"),
            app.i18n,
            Icon::CherryPick,
            Key::GitHistoryPick,
            pick
        ))
        .id(app.state.widget_id("log-pick")),
        popup(Key::GitLogView, Icon::Eye, Menu::View, "log-view")
    ]
    .align_y(Alignment::Center);
    let scroll = |content: Row<'a, Message>| {
        scrollable(content)
            .direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill)
    };
    let content: Element<'a, Message> = if width < 220. {
        scroll(tools.push(right)).into()
    } else {
        row![scroll(tools), right].align_y(Alignment::Center).into()
    };
    container(content).padding([0, 12]).width(width).into()
}
fn choice<'a>(name: String, checked: bool, event: Event) -> Element<'a, Message> {
    context_menu::row(
        row![
            container(if checked {
                sized_icon(Icon::Check, theme::BLUE, 14.)
            } else {
                space().into()
            })
            .width(18),
            ellipsis::text(name, 13.)
        ]
        .align_y(Alignment::Center),
    )
    .on_press(Message::Filter(event))
    .into()
}
pub(super) fn popup<'a>(app: View<'a>, base: Element<'a, Message>) -> Element<'a, Message> {
    let f = &app.state.filter;
    let Some((menu, p)) = f.menu else {
        return context_menu::idle(base);
    };
    let height = match menu {
        Menu::View => 400.,
        Menu::Calendar => 350.,
        Menu::Branch | Menu::User => 360.,
        Menu::Sort => 222.,
        _ => 158.,
    };
    context_menu::overlay(
        base,
        p,
        Size::new(318., height),
        move || {
            let t = |k| app.i18n.text(k);
            let heading = |k| {
                container(
                    text(t(k))
                        .size(12)
                        .font(theme::semibold())
                        .style(theme::MUTED.text()),
                )
                .padding([4, 8])
            };
            let mut items = Column::new();
            let check = |k, yes, e| choice(t(k), yes, e);
            match menu {
                Menu::Branch | Menu::User => {
                    let query = f.find.to_lowercase();
                    let search = theme::compact_field(&t(Key::LogFind), &f.find)
                        .id(app.state.widget_id("log-filter-find"))
                        .on_input(|s| Message::Filter(Event::Find(s)));
                    if menu == Menu::Branch {
                        items = items.push(check(
                            Key::LogAll,
                            app.state.branch.is_none(),
                            Event::Branch(None),
                        ));
                        if let Some(repos) = app.repository {
                            for repo in &repos.repositories {
                                if repos.repositories.len() > 1 {
                                    items = items.push(heading_repo(
                                        repo.root
                                            .file_name()
                                            .unwrap_or_default()
                                            .to_string_lossy()
                                            .into_owned(),
                                    ));
                                }
                                for (group, label) in [
                                    (None, Key::LogFavorites),
                                    (Some(ReferenceKind::Local), Key::LocalBranches),
                                    (Some(ReferenceKind::Remote), Key::RemoteBranches),
                                    (Some(ReferenceKind::Tag), Key::Tags),
                                ] {
                                    let mut first = true;
                                    for b in &repo.branches {
                                        if !(b.name.to_lowercase().contains(&query)
                                            || b.current && "head".contains(&query))
                                        {
                                            continue;
                                        }
                                        let key = BranchKey {
                                            root: repo.root.clone(),
                                            reference: b.reference.clone(),
                                        };
                                        let favorite =
                                            b.current || app.state.pane.favorites.contains(&key);
                                        if group != if favorite { None } else { Some(b.kind) } {
                                            continue;
                                        }
                                        if first {
                                            items = items.push(heading(label));
                                            first = false;
                                        }
                                        let name = if b.current {
                                            format!("HEAD · {}", b.name)
                                        } else {
                                            b.name.clone()
                                        };
                                        items = items.push(choice(
                                            name,
                                            app.state.branch.as_ref() == Some(&key),
                                            Event::Branch(Some(key)),
                                        ));
                                    }
                                }
                            }
                        }
                    } else {
                        items = items.push(check(Key::LogAll, f.user.is_none(), Event::User(None)));
                        let mut users = f.authors.iter().collect::<BTreeSet<_>>();
                        if let Some(repo) = app.repository {
                            users.extend(repo.commits.iter().map(|e| &e.commit.author));
                        }
                        for name in users {
                            if name.to_lowercase().contains(&query) {
                                items = items.push(choice(
                                    name.clone(),
                                    f.user.as_ref() == Some(name),
                                    Event::User(Some(name.clone())),
                                ));
                            }
                        }
                    }
                    return column![
                        search,
                        divider(),
                        container(scrollable(items).style(theme::scroll)).max_height(298)
                    ]
                    .spacing(4)
                    .into();
                }
                Menu::Date => {
                    items = items
                        .push(check(Key::LogAll, f.date.is_none(), Event::Date(None)))
                        .push(check(
                            Key::LogCustom,
                            matches!(f.date, Some(Period::Range(..))),
                            Event::Open(Menu::Calendar, p),
                        ));
                    for (n, key) in [(1, Key::LogDay), (7, Key::LogWeek)] {
                        let period = Some(Period::Days(n));
                        items = items.push(check(key, f.date == period, Event::Date(period)));
                    }
                }
                Menu::Calendar => return calendar(app),
                Menu::Sort => {
                    items = items
                        .push(check(
                            Key::LogByDate,
                            !f.options.topological,
                            Event::Order(false),
                        ))
                        .push(check(
                            Key::LogTopo,
                            f.options.topological,
                            Event::Order(true),
                        ))
                        .push(divider())
                        .push(check(
                            Key::LogFirst,
                            f.options.first_parent,
                            Event::FirstParent,
                        ))
                        .push(check(
                            Key::LogNoMerges,
                            f.options.no_merges,
                            Event::NoMerges,
                        ))
                        .push(divider())
                        .push(check(
                            if f.has(Flag::Collapse) {
                                Key::LogExpand
                            } else {
                                Key::LogCollapse
                            },
                            false,
                            Event::Toggle(Flag::Collapse),
                        ));
                }
                Menu::View | Menu::Columns => {
                    let flags = if menu == Menu::View {
                        vec![
                            (Key::LogCompact, Flag::FullRefs, true),
                            (Key::LogTags, Flag::HideTags, true),
                            (Key::LogEdges, Flag::ShortEdges, true),
                            (Key::GitLogTime, Flag::Timestamp, false),
                            (Key::LogLeft, Flag::Left, false),
                        ]
                    } else {
                        vec![
                            (Key::GitLogAuthor, Flag::HideAuthor, true),
                            (Key::GitLogHash, Flag::Hash, false),
                            (Key::GitLogDate, Flag::HideDate, true),
                        ]
                    };
                    for (key, flag, invert) in flags {
                        items = items.push(check(key, f.has(flag) != invert, Event::Toggle(flag)));
                    }
                    if menu == Menu::View {
                        items = items
                            .push(choice(
                                format!("{}  ›", t(Key::LogColumns)),
                                false,
                                Event::Open(Menu::Columns, p),
                            ))
                            .push(divider())
                            .push(heading(Key::LogHighlight));
                        for (key, flag, invert) in [
                            (Key::LogMine, Flag::NoMine, true),
                            (Key::LogMerges, Flag::Merges, false),
                            (Key::LogCurrent, Flag::Current, false),
                            (Key::LogUnpicked, Flag::Unpicked, false),
                        ] {
                            items =
                                items.push(check(key, f.has(flag) != invert, Event::Toggle(flag)));
                        }
                    } else {
                        items = items.push(check(
                            Key::GitLogSignature,
                            f.options.signature,
                            Event::Signature,
                        ));
                    }
                }
            }
            items.into()
        },
        Message::Filter(Event::Close),
    )
}
fn heading_repo<'a>(value: String) -> Element<'a, Message> {
    container(ellipsis::text_with_font(value, 13., theme::semibold()))
        .padding([5, 6])
        .into()
}

fn calendar<'a>(app: View<'a>) -> Element<'a, Message> {
    let f = &app.state.filter;
    let cursor = f.cursor();
    let month = f.month();
    let arrow = |icon, delta| {
        IconButton::Compact
            .button(icon, None, false)
            .keyboard_action(
                app.state.widget_id(if delta < 0 {
                    "log-prev-month"
                } else {
                    "log-next-month"
                }),
                Message::Filter(Event::Month(delta)),
            )
    };
    let mut grid = column![
        row![
            arrow(Icon::Back, -1),
            container(text(format!("{}-{:02}", month.year(), month.month() as u8)).size(14))
                .center_x(Length::Fill),
            arrow(Icon::Right, 1)
        ]
        .align_y(Alignment::Center),
        text(app.i18n.text(Key::LogRange)).size(12)
    ]
    .spacing(4);
    let mut labels = Row::new();
    for day in app.i18n.text(Key::LogWeekdays).split_whitespace() {
        labels = labels.push(container(text(day.to_owned()).size(12)).center_x(42));
    }
    grid = grid.push(labels);
    let offset = month.weekday().number_days_from_monday() as usize;
    for week in 0usize..6 {
        let mut days = Row::new();
        for col in 0..7 {
            let slot = week * 7 + col;
            if let Some(day) = slot
                .checked_sub(offset)
                .and_then(|i| month.replace_day((i + 1) as u8).ok())
            {
                let active = f
                    .start
                    .is_some_and(|start| (start..=f.end.unwrap_or(start)).contains(&day));
                let button = button(container(text(day.day()).size(12)).center_x(Length::Fill))
                    .width(42)
                    .padding(4)
                    .style(theme::action(active));
                let action = Message::Filter(Event::Day(day));
                days = days.push(if day == cursor {
                    context_menu::on_focused_key(
                        button.keyboard_action(app.state.widget_id("log-calendar-day"), action),
                        move |event| {
                            super::super::filter::calendar_target(day, event)
                                .map(|date| Message::Filter(Event::Cursor(date)))
                        },
                    )
                } else {
                    button.on_press(action).into()
                });
            } else {
                days = days.push(space().width(42));
            }
        }
        grid = grid.push(days);
    }
    grid.push(
        theme::compact_button(app.i18n.text(Key::LogApply)).keyboard_action(
            app.state.widget_id("log-calendar-apply"),
            f.start.map(|_| Message::Filter(Event::Apply)),
        ),
    )
    .into()
}
