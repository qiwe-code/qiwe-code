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
    fn move_toolbar_item(&mut self, from: Item, to: Item) -> Task<Message> {
        let visible = |item: Item| item.available(self) && item.visible(self);
        match (from, to) {
            (Item::File(from), Item::File(to)) => {
                let mut order = self.workspace.preferences.file_panels.clone();
                if move_visible(&mut order, from, to, |panel| visible(Item::File(panel))) {
                    self.workspace.preferences.file_panels = order;
                    return self.save();
                }
            }
            (Item::Module(from), Item::Module(to)) => {
                let mut order = bottom_tools(self);
                if move_visible(&mut order, from, to, |id| visible(Item::Module(id))) {
                    self.workspace.preferences.bottom_toolbar_order =
                        order.into_iter().map(|id| id.key().to_owned()).collect();
                    return self.save();
                }
            }
            _ => {}
        }
        Task::none()
    }

    pub(super) fn update_toolbar(&mut self, event: Event) -> Task<Message> {
        match event {
            Event::Move(from, to) => return self.move_toolbar_item(from, to),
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
                return Task::batch([close, self.save()]);
            }
            Event::Toggle(_) => {}
        }
        Task::none()
    }
}
