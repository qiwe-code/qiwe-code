//! Route filter changes through the active log's existing pagination and request guards.
use super::{App, Message};
use crate::modules::git::filter::{Event, Flag, Menu, Period};
use iced::Task;
impl App {
    pub(super) fn refresh_highlights(&self) -> Task<Message> {
        let Some(repo) = &self.repository else {
            return Task::none();
        };
        let (g, r) = (self.generation, self.repo_request);
        Task::batch(
            [Flag::Current, Flag::Unpicked]
                .into_iter()
                .filter(|flag| self.modules.git.filter.has(*flag))
                .map(|flag| {
                    let roots = repo.repositories.iter().map(|r| r.root.clone()).collect();
                    let branch = self.modules.git.branch.clone();
                    Task::perform(
                        crate::infrastructure::repository::highlight_ids(
                            roots,
                            branch,
                            flag == Flag::Unpicked,
                        ),
                        move |ids| Message::LogFilter(Event::Highlight(g, r, flag, ids.into())),
                    )
                }),
        )
    }
    pub(super) fn update_log_filter(&mut self, event: Event) -> Task<Message> {
        let date_trigger = self.modules.git.widget_id("log-date");
        let f = &mut self.modules.git.filter;
        let restore_date = matches!(f.menu, Some((Menu::Calendar, _)));
        let reload = matches!(
            event,
            Event::Order(_) | Event::FirstParent | Event::NoMerges | Event::Signature
        );
        match event {
            Event::Open(kind, point) => {
                f.menu = Some((kind, point));
                f.find.clear();
                if kind == Menu::Calendar {
                    f.start = None;
                    f.end = None;
                    f.cursor = if let Some(Period::Range(d, _)) = f.date {
                        Some(d)
                    } else {
                        None
                    };
                    return iced::widget::operation::focus(
                        self.modules.git.widget_id("log-calendar-day"),
                    );
                }
                if kind == Menu::User
                    && let Some(repo) = &self.repository
                {
                    let roots = repo.repositories.iter().map(|r| r.root.clone()).collect();
                    let (g, r) = (self.generation, self.repo_request);
                    return Task::perform(
                        crate::infrastructure::repository::project_authors(roots),
                        move |users| Message::LogFilter(Event::Authors(g, r, users)),
                    );
                }
                return Task::none();
            }
            Event::Highlight(g, r, flag, ids) => {
                if g == self.generation && r == self.repo_request {
                    if flag == Flag::Current {
                        f.current = ids;
                    } else {
                        f.unpicked = ids;
                    }
                }
                return Task::none();
            }
            Event::Authors(g, r, authors) => {
                if g == self.generation && r == self.repo_request {
                    f.authors = authors;
                }
                return Task::none();
            }
            Event::Find(value) => {
                f.find = value;
                return Task::none();
            }
            Event::Month(delta) => {
                if let Some(date) =
                    crate::modules::git::filter::adjacent_month(f.cursor(), delta > 0)
                {
                    f.cursor = Some(date);
                }
                return Task::none();
            }
            Event::Cursor(date) => {
                f.cursor = Some(date);
                return iced::widget::operation::focus(
                    self.modules.git.widget_id("log-calendar-day"),
                );
            }
            Event::Day(d) => {
                f.cursor = Some(d);
                if let Some(start) = f.start
                    && f.end.is_none()
                {
                    f.start = Some(start.min(d));
                    f.end = Some(start.max(d));
                } else {
                    f.start = Some(d);
                    f.end = None;
                }
                return Task::none();
            }
            Event::Apply => {
                if let Some(start) = f.start {
                    f.date = Some(Period::Range(start, f.end.unwrap_or(start)));
                }
            }
            Event::Close => {
                f.menu = None;
                if restore_date {
                    return iced::widget::operation::focus(date_trigger);
                }
                return Task::none();
            }
            Event::Branch(key) => {
                f.menu = None;
                return self.update(key.map_or(Message::AllRepositories, Message::SelectBranch));
            }
            Event::User(user) => f.user = user,
            Event::Date(period) => f.date = period,
            Event::Toggle(flag) => {
                if !f.flags.remove(&flag) {
                    f.flags.insert(flag);
                }
                f.menu = None;
                if matches!(flag, Flag::Unpicked | Flag::Current) {
                    return self.refresh_highlights();
                }
                if flag == Flag::Collapse {
                    return self.reset_history_scroll();
                }
                if !matches!(flag, Flag::Case | Flag::Regex) {
                    return Task::none();
                }
            }
            Event::Order(topo) => f.options.topological = topo,
            Event::FirstParent => f.options.first_parent = !f.options.first_parent,
            Event::NoMerges => f.options.no_merges = !f.options.no_merges,
            Event::Signature => f.options.signature = !f.options.signature,
        }
        f.menu = None;
        if reload {
            self.close_commit_files();
            return self.load_repository();
        }
        let search = self.update(Message::Search(self.modules.git.query.clone()));
        if restore_date {
            Task::batch([search, iced::widget::operation::focus(date_trigger)])
        } else {
            search
        }
    }
}
