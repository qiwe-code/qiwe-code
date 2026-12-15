//! Keep toolbar button visibility separate from module availability.

use super::{App, Message, Navigation, modules};
use crate::{domain::workspace::FilePanel, modules::ModuleId, ui::focus::focus_and_reveal};
use iced::{Point, Task};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

    pub(crate) fn button_id(self) -> String {
        format!("toolbar-button-{self:?}")
    }

    pub(crate) fn option_id(self) -> String {
        format!("toolbar-option-{self:?}")
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum Event {
    Focus,
    MenuFrom(Item, Point),
    Menu(Option<Point>),
    Toggle(Item),
    Move(Item, Item),
}

const BOTTOM_TOOLS: [ModuleId; 5] = [
    ModuleId::Terminal,
    ModuleId::Kubernetes,
    ModuleId::Docker,
    ModuleId::Git,
    ModuleId::Pipelines,
];

pub(crate) fn bottom_tools(app: &App) -> Vec<ModuleId> {
    let mut ordered = Vec::with_capacity(BOTTOM_TOOLS.len());
    for key in &app.workspace.preferences.bottom_toolbar_order {
        if let Some(id) = BOTTOM_TOOLS.into_iter().find(|id| id.key() == key)
            && !ordered.contains(&id)
        {
            ordered.push(id);
        }
    }
    for id in BOTTOM_TOOLS {
        if !ordered.contains(&id) {
            ordered.push(id);
        }
    }
    ordered
}

fn move_visible<T: Copy + Eq>(
    order: &mut [T],
    from: T,
    to: T,
    visible: impl Fn(T) -> bool,
) -> bool {
    let indices: Vec<_> = (0..order.len()).filter(|&i| visible(order[i])).collect();
    let mut items: Vec<_> = indices.iter().map(|&i| order[i]).collect();
    let Some(from) = items.iter().position(|&item| item == from) else {
        return false;
    };
    let Some(to) = items.iter().position(|&item| item == to) else {
        return false;
    };
    if from == to {
        return false;
    }
    let moved = items.remove(from);
    items.insert(to, moved);
    for (index, item) in indices.into_iter().zip(items) {
        order[index] = item;
    }
    true
}

impl App {
    pub(super) fn toolbar_available(&self) -> bool {
        self.menu_actions_enabled()
            && self.navigation != Navigation::Settings
            && self.workspace.directory().is_some()
    }

    fn toolbar_items(&self) -> impl Iterator<Item = Item> {
        self.workspace
            .preferences
            .file_panels
            .iter()
            .copied()
            .map(Item::File)
            .chain(bottom_tools(self).into_iter().map(Item::Module))
            .filter(|item| item.available(self))
    }

    fn toolbar_target(&self, origin: Option<Item>) -> Option<Item> {
        let items: Vec<_> = self.toolbar_items().collect();
        let start = items
            .iter()
            .position(|item| Some(*item) == origin)
            .unwrap_or(0);
        // If the initiating button disappeared, prefer its next visible neighbor.
        items[start..]
            .iter()
            .chain(items[..start].iter().rev())
            .copied()
            .find(|item| item.visible(self))
    }

    fn open_toolbar_menu(&mut self, point: Point, origin: Option<Item>) -> Task<Message> {
        if !self.toolbar_available() {
            return Task::none();
        }
        let option = origin
            .filter(|item| item.key().is_some())
            .or_else(|| self.toolbar_items().find(|item| item.key().is_some()));
        let Some(option) = option else {
            return Task::none();
        };
        self.toolbar_menu = Some(point);
        self.toolbar_origin = origin;
        self.spaces_sidebar_menu = None;
        self.space_menu = None;
        self.project_menu = None;
        self.files.menu = None;
        self.files.behavior_menu = None;
        focus_and_reveal(option.option_id())
    }

    fn move_toolbar_item(&mut self, from: Item, to: Item) -> Task<Message> {
        let visible = |item: Item| item.available(self) && item.visible(self);
        match (from, to) {
            (Item::File(from), Item::File(to)) => {
                let mut order = self.workspace.preferences.file_panels.clone();
                if move_visible(&mut order, from, to, |panel| visible(Item::File(panel))) {
                    self.workspace.preferences.file_panels = order;
                    return Task::batch([
                        self.save(),
                        focus_and_reveal(Item::File(from).button_id()),
                    ]);
                }
            }
            (Item::Module(from), Item::Module(to)) => {
                let mut order = bottom_tools(self);
                if move_visible(&mut order, from, to, |id| visible(Item::Module(id))) {
                    self.workspace.preferences.bottom_toolbar_order =
                        order.into_iter().map(|id| id.key().to_owned()).collect();
                    return Task::batch([
                        self.save(),
                        focus_and_reveal(Item::Module(from).button_id()),
                    ]);
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn update_toolbar(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Focus if self.toolbar_available() && self.search_everywhere.dialog.is_none() => {
                if let Some(item) = self.toolbar_target(None) {
                    return focus_and_reveal(item.button_id());
                }
                return self.open_toolbar_menu(Point::ORIGIN, None);
            }
            Event::MenuFrom(item, point) if item.available(self) && item.visible(self) => {
                return self.open_toolbar_menu(point, Some(item));
            }
            Event::Menu(Some(point)) => return self.open_toolbar_menu(point, None),
            Event::Menu(None) => {
                let origin = self.toolbar_origin.take();
                if self.toolbar_menu.take().is_some()
                    && self.toolbar_available()
                    && let Some(item) = self.toolbar_target(origin)
                {
                    return focus_and_reveal(item.button_id());
                }
            }
            Event::Move(from, to) => return self.move_toolbar_item(from, to),
            Event::Toggle(item) if self.toolbar_menu.is_some() && item.available(self) => {
                let Some(key) = item.key() else {
                    return Task::none();
                };
                let hidden = &mut self.workspace.preferences.hidden_toolbar_items;
                if hidden.remove(key) {
                    return Task::batch([self.save(), focus_and_reveal(item.option_id())]);
                }
                hidden.insert(key.to_owned());
                let close = match item {
                    Item::File(panel) if self.outline.dock.selected() == Some(panel) => {
                        self.outline.dock.close();
                        Task::none()
                    }
                    Item::File(panel) if self.file_panel == panel => {
                        self.file_panel_visible = false;
                        Task::none()
                    }
                    Item::Module(id) if self.module_open(id) => {
                        self.update_module(modules::Event::Toggle(id))
                    }
                    _ => Task::none(),
                };
                return Task::batch([close, self.save(), focus_and_reveal(item.option_id())]);
            }
            Event::Focus | Event::MenuFrom(..) | Event::Toggle(_) => {}
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests;
