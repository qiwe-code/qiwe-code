//! Keep toolbar button visibility separate from module availability.

use super::{App, Message, Navigation, modules};
use crate::{domain::workspace::FilePanel, modules::ModuleId};
use iced::{Point, Task};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Item {
    File(FilePanel),
    Module(ModuleId),
}

impl Item {
    pub(crate) fn key(self) -> Option<&'static str> {
        match self {
            Self::File(panel) => panel.toolbar_key(),
            Self::Module(ModuleId::Deployment) => None,
            Self::Module(id) => Some(id.key()),
        }
    }

    pub(crate) fn available(self, app: &App) -> bool {
        match self {
            Self::File(FilePanel::Changes) => app.module_enabled(ModuleId::Git),
            Self::File(_) => true,
            Self::Module(id) => id.listed() && app.panel_available(id),
        }
    }

    pub(crate) fn visible(self, app: &App) -> bool {
        app.workspace.preferences.toolbar_item_visible(self.key())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Event {
    Menu(Option<Point>),
    Toggle(Item),
}

impl App {
    pub(super) fn update_toolbar(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Menu(point) => {
                self.toolbar_menu = point.filter(|_| {
                    self.loaded
                        && self.navigation != Navigation::Settings
                        && self.workspace.directory().is_some()
                });
                if self.toolbar_menu.is_some() {
                    self.spaces_sidebar_menu = None;
                    self.space_menu = None;
                    self.project_menu = None;
                    self.files.menu = None;
                    self.files.behavior_menu = None;
                }
            }
            Event::Toggle(item) if self.toolbar_menu.is_some() && item.available(self) => {
                let Some(key) = item.key() else {
                    return Task::none();
                };
                let hidden = &mut self.workspace.preferences.hidden_toolbar_items;
                if hidden.remove(key) {
                    return self.save();
                }
                hidden.insert(key.to_owned());
                let close = match item {
                    Item::File(panel) if self.file_panel == panel => {
                        self.file_panel_visible = false;
                        Task::none()
                    }
                    Item::Module(id) if self.module_open(id) => {
                        self.update_module(modules::Event::Toggle(id))
                    }
                    _ => Task::none(),
                };
                return Task::batch([close, self.save()]);
            }
            Event::Toggle(_) => {}
        }
        Task::none()
    }
}
