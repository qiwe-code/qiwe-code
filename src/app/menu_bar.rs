//! Own the Windows header menu-bar identifiers and open-menu state.

use super::{App, Message, modules, project_add, spaces, windows};
use crate::modules::ModuleId;
use iced::{
    Point, Task,
    advanced::widget::{
        operate,
        operation::{self, focusable},
    },
    widget::{Id, selector},
};

pub(crate) const POPUP: &str = "menu-bar-items";

/// A top-level header menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Menu {
    File,
    View,
    Deployment,
    Help,
}

impl Menu {
    pub(crate) const ALL: [Menu; 4] = [Menu::File, Menu::View, Menu::Deployment, Menu::Help];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::File => "menu-bar-file",
            Self::View => "menu-bar-view",
            Self::Deployment => "menu-bar-deployment",
            Self::Help => "menu-bar-help",
        }
    }

    pub(crate) fn available(self, app: &App) -> bool {
        self != Self::Deployment || app.module_enabled(ModuleId::Deployment)
    }

    fn can_open(self, app: &App) -> bool {
        self.available(app)
            && app.menu_actions_enabled()
            && !app.panel_focus_blocked()
            && app.files.operations.draft.is_none()
            && app.whats_new.is_none()
    }

    pub(crate) fn adjacent(self, app: &App, next: bool) -> Self {
        let mut menus = Self::ALL.into_iter().filter(|menu| menu.available(app));
        if next {
            let _ = menus.find(|menu| *menu == self);
            menus.next().unwrap_or(Self::File)
        } else {
            let _ = menus.rfind(|menu| *menu == self);
            menus.next_back().unwrap_or(Self::Help)
        }
    }
}

impl App {
    pub(super) fn request_menu_bar(&mut self, menu: Menu) -> Task<Message> {
        if !menu.can_open(self) {
            return Task::none();
        }
        self.menu_bar_request = self.menu_bar_request.wrapping_add(1);
        let request = self.menu_bar_request;
        selector::find(Id::new(menu.id())).then(move |title| {
            let Some(bounds) = title.and_then(|item| item.visible_bounds()) else {
                return Task::none();
            };
            Task::done(Message::MenuBarAnchor(request, menu, bounds))
        })
    }

    pub(super) fn open_menu_bar(&mut self, menu: Menu, point: Point) -> Task<Message> {
        if !menu.can_open(self) {
            return Task::none();
        }
        self.space_menu = None;
        self.project_menu = None;
        self.files.menu = None;
        self.modules.git.git_actions.close_menu();
        self.modules.git.git_actions.bulk.menu = None;
        self.tabs.menu = None;
        self.repository_menu = None;
        self.header_projects = None;
        self.toolbar_menu = None;
        self.toolbar_origin = None;
        self.spaces_sidebar_menu = None;
        self.menu_bar_request = self.menu_bar_request.wrapping_add(1);
        self.menu_bar = Some((menu, point));
        // Scope keyboard focus to the popup. Closing it leaves the original field focused.
        operate(operation::scope(POPUP.into(), focusable::focus_next()))
    }

    pub(super) fn dismiss_stale_menu_bar(&mut self) {
        if self.menu_bar.is_some_and(|(menu, _)| !menu.can_open(self)) {
            self.close_menu_bar();
        }
    }

    pub(super) fn dismiss_menu_for(&mut self, message: &Message) {
        // Captured key events and background refreshes also reach the application subscription.
        let dismiss = match message {
            Message::WindowUnfocused(id) | Message::Window(windows::Event::Close(id)) => {
                self.window_id == Some(*id)
            }
            Message::CloseMenuBar
            | Message::MenuAbout
            | Message::Refresh
            | Message::SelectProject(..)
            | Message::Navigate(_)
            | Message::SelectSettingsTab(_)
            | Message::Space(spaces::Message::New)
            | Message::ProjectAdd(project_add::Message::Open(_))
            | Message::Module(modules::Event::Toggle(_)) => true,
            _ => false,
        };
        if dismiss {
            self.close_menu_bar();
        }
    }

    fn close_menu_bar(&mut self) {
        self.menu_bar_request = self.menu_bar_request.wrapping_add(1);
        self.menu_bar = None;
    }
}

#[cfg(test)]
mod tests;
