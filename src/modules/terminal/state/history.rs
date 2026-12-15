//! Read a stable snapshot while the terminal continues processing session output.

use super::{Event, State, Tab, TitleControl};
use iced::{
    Task,
    widget::text_editor::{Action, Content, Motion},
};

#[derive(Clone, Debug)]
pub(crate) enum HistoryAction {
    Open,
    Navigate(Action),
    Close,
}

impl Tab {
    pub(crate) fn can_read_history(&self) -> bool {
        self.history.is_none() && !self.parser.screen().alternate_screen()
    }
}

impl State {
    pub(super) fn leave_tab(&mut self) {
        self.dismiss_title_edit();
        if let Some(tab) = self.active_tab_mut() {
            tab.history = None;
        }
    }

    pub(super) fn update_history(&mut self, request: u64, action: HistoryAction) -> Task<Event> {
        if matches!(action, HistoryAction::Open) {
            let Some(index) = self.tabs.iter().position(|tab| {
                tab.request == request
                    && matches!(tab.title.control, TitleControl::Menu(_))
                    && tab.can_read_history()
            }) else {
                return Task::none();
            };
            self.leave_tab();
            self.active = Some(request);
            let tab = &mut self.tabs[index];
            if tab.search.open {
                tab.search.close();
                tab.revision = tab.revision.wrapping_add(1);
            }
            tab.history = Some(snapshot(tab.parser.screen_mut()));
            return tab.focus_screen();
        }
        let Some(tab) = self.active_tab_mut().filter(|tab| {
            tab.request == request && matches!(tab.title.control, TitleControl::Closed)
        }) else {
            return Task::none();
        };
        if let Some(history) = &mut tab.history {
            match action {
                HistoryAction::Navigate(action) if !action.is_edit() => history.perform(action),
                HistoryAction::Close => {
                    tab.history = None;
                    return tab.focus_screen();
                }
                _ => {}
            }
        }
        Task::none()
    }
}

fn snapshot(screen: &mut vt100::Screen) -> Content {
    let mut text = String::new();
    super::super::visit_rows(screen, |_, _, _, contents, end| {
        text.push_str(contents);
        if end {
            text.push('\n');
        }
    });
    let mut content = Content::with_text(text.trim_end_matches('\n'));
    content.perform(Action::Move(Motion::DocumentEnd));
    content
}
