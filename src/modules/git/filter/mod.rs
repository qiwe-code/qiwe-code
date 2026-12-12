//! Per-log history filters and display choices.
use crate::domain::repository::{Commit, HistoryOptions, project::BranchKey};
use iced::Point;
use std::collections::BTreeSet;
use time::{Date, OffsetDateTime};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    Branch,
    User,
    Date,
    Calendar,
    Sort,
    View,
    Columns,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Flag {
    Hash,
    HideAuthor,
    HideDate,
    Timestamp,
    FullRefs,
    HideTags,
    Left,
    ShortEdges,
    NoMine,
    Merges,
    Current,
    Unpicked,
    Case,
    Regex,
    Collapse,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Period {
    Days(i64),
    Range(Date, Date),
}
#[derive(Debug, Clone)]
pub(crate) enum Event {
    Open(Menu, Point),
    Close,
    Find(String),
    Branch(Option<BranchKey>),
    User(Option<String>),
    Highlight(u64, u64, Flag, std::sync::Arc<Highlights>),
    Authors(u64, u64, BTreeSet<String>),
    Date(Option<Period>),
    Month(i32),
    Day(Date),
    Apply,
    Toggle(Flag),
    Order(bool),
    FirstParent,
    NoMerges,
    Signature,
}
pub(crate) type Highlights = std::collections::BTreeMap<std::path::PathBuf, BTreeSet<String>>;
#[derive(Default)]
pub(crate) struct State {
    pub current: std::sync::Arc<Highlights>,
    pub unpicked: std::sync::Arc<Highlights>,
    pub menu: Option<(Menu, Point)>,
    pub find: String,
    pub user: Option<String>,
    pub authors: BTreeSet<String>,
    pub date: Option<Period>,
    pub month: Option<Date>,
    pub start: Option<Date>,
    pub end: Option<Date>,
    pub flags: BTreeSet<Flag>,
    pub options: HistoryOptions,
    pub regex: Option<regex::Regex>,
}
impl State {
    pub fn has(&self, f: Flag) -> bool {
        self.flags.contains(&f)
    }
    pub fn compile(&mut self, query: &str) {
        self.regex = if self.has(Flag::Regex) && !query.is_empty() {
            regex::RegexBuilder::new(query)
                .size_limit(1 << 20)
                .case_insensitive(!self.has(Flag::Case))
                .build()
                .ok()
        } else {
            None
        };
    }
    pub fn accepts(&self, c: &Commit, now: i64) -> bool {
        if self.user.as_ref().is_some_and(|u| u != &c.author) {
            return false;
        }
        match self.date {
            None => true,
            Some(Period::Days(n)) => (now - 86400 * n..=now).contains(&c.timestamp),
            Some(Period::Range(start, end)) => OffsetDateTime::from_unix_timestamp(c.timestamp)
                .is_ok_and(|t| (start..=end).contains(&t.date())),
        }
    }
    pub fn month(&self) -> Date {
        self.month
            .unwrap_or_else(|| OffsetDateTime::now_utc().date())
            .replace_day(1)
            .unwrap()
    }
}
#[cfg(test)]
mod tests;
