//! Render the workspace tool buttons and their visibility menu.

use crate::{
    app::{
        App, Message, modules,
        toolbar::{Event, Item, bottom_tools},
    },
    domain::workspace::FilePanel,
    i18n::Key,
    modules::ModuleId,
    ui::{
        context_menu, focus,
        icons::{Icon, sized_icon},
        presentation::{IconButton, vertical_divider},
        reorder,
        theme::{self, iced},
        tooltip,
    },
};
use iced::{
    Element, Length, Size,
    widget::{Column, column, container, row, scrollable, space, stack, text, tooltip::FocusGroup},
};

fn module_tool(id: ModuleId) -> (Icon, Key, &'static str) {
    match id {
        ModuleId::Terminal => (Icon::Terminal, Key::Terminal, "nav-terminal"),
        ModuleId::Kubernetes => (Icon::Kubernetes, Key::Kubernetes, "nav-kubernetes"),
        ModuleId::Docker => (Icon::Docker, Key::Docker, "nav-docker"),
        ModuleId::Git => (Icon::Branch, Key::Git, "nav-git"),
        ModuleId::Pipelines => (Icon::Play, Key::Pipelines, "nav-pipelines"),
        ModuleId::Deployment => (Icon::Server, Key::Deployment, "nav-deployment"),
    }
}

fn file_tool(panel: FilePanel) -> (Icon, Key, &'static str) {
    match panel {
        FilePanel::Structure => (Icon::Structure, Key::Structure, "file-panel-structure"),
        FilePanel::Bookmarks => (Icon::Bookmark, Key::Bookmarks, "file-panel-bookmarks"),
        FilePanel::Project => (Icon::Folder, Key::ProjectFiles, "file-panel-project"),
        FilePanel::Changes => (Icon::Changes, Key::WorkingChanges, "file-panel-changes"),
        FilePanel::Dependencies => (Icon::Cube, Key::Dependencies, "file-panel-dependencies"),
        FilePanel::Problems => (Icon::Warning, Key::Problems, "file-panel-problems"),
    }
}

fn tool_button<'a>(
    app: &'a App,
    hints: Option<&FocusGroup>,
    item: Item,
    info: (Icon, Key, &'static str),
    active: bool,
    message: Message,
) -> Element<'a, Message> {
    let (icon, label, id) = info;
    let button = focus::tree_row(
        item.button_id(),
        container(IconButton::Inline(theme::FILE_PANEL_TOOL_SIZE).button(
            icon,
            Some(message.clone()),
            active,
        ))
        .id(id),
        message.clone(),
        0,
        None,
        Some(message),
    );
    let row = tooltip::view(
        button,
        text(app.i18n.text(label)).size(12),
        tooltip::Position::Right,
    );
    let row = if let Some(group) = hints {
        row.show_on_focus(group)
    } else {
        row
    };
    context_menu::trigger(row, move |point| {
        Message::Toolbar(Event::MenuFrom(item, point))
    })
}

fn file_button<'a>(
    app: &'a App,
    panel: FilePanel,
    hints: Option<&FocusGroup>,
) -> Element<'a, Message> {
    let (icon, label, id) = file_tool(panel);
    let active = (app.file_panel_visible && app.file_panel == panel)
        || app.lower_file_panel() == Some(panel);
    tool_button(
        app,
        hints,
        Item::File(panel),
        (icon, if active { Key::HidePanel } else { label }, id),
        active,
        Message::ToggleFilePanel(panel),
    )
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let displayed = |item: Item| item.available(app) && item.visible(app);
    let panels: Vec<_> = app
        .workspace
        .preferences
        .file_panels
        .iter()
        .copied()
        .map(Item::File)
        .filter(|&item| displayed(item))
        .collect();
    let modules: Vec<_> = bottom_tools(app)
        .into_iter()
        .map(Item::Module)
        .filter(|&item| displayed(item))
        .collect();
    // Keep both groups reachable at high zoom. Each list scrolls from its first item.
    let top_height = Length::FillPortion(panels.len().max(1) as u16);
    let bottom_height = Length::FillPortion(modules.len().max(1) as u16);
    let hints = (app.menu_actions_enabled()
        && app.toolbar_menu.is_none()
        && app.search_everywhere.dialog.is_none())
    .then(FocusGroup::default);
    let top = scrollable(toolbar_group(panels, app, hints.as_ref()))
        .height(top_height)
        .style(theme::scroll);
    let bottom =
        container(scrollable(toolbar_group(modules, app, hints.as_ref())).style(theme::scroll))
            .align_bottom(bottom_height);
    let buttons = container(column![top, bottom])
        .id("workspace-toolbar")
        .width(theme::FILE_PANEL_TOOLBAR_WIDTH - 1.)
        .height(Length::Fill)
        .padding(iced::Padding {
            right: theme::FILE_PANEL_TOOL_INSET - 1.,
            ..iced::Padding::new(theme::FILE_PANEL_TOOL_INSET)
        })
        .style(theme::sidebar);
    let buttons = context_menu::window_anchor(buttons.into(), |message, point| match message {
        Message::Toolbar(Event::MenuFrom(item, _)) => {
            Message::Toolbar(Event::MenuFrom(item, point))
        }
        message => message,
    });
    let buttons =
        context_menu::fallback(buttons, |point| Message::Toolbar(Event::Menu(Some(point))));
    row![
        focus::rows(focus::form(buttons)),
        container(vertical_divider()).id("file-toolbar-divider"),
    ]
    .into()
}

fn toolbar_group<'a>(
    items: Vec<Item>,
    app: &'a App,
    hints: Option<&FocusGroup>,
) -> Element<'a, Message> {
    let buttons = Column::with_children(items.iter().copied().enumerate().map(|(index, item)| {
        let button = match item {
            Item::File(panel) => file_button(app, panel, hints),
            Item::Module(id) => tool_button(
                app,
                hints,
                item,
                module_tool(id),
                app.module_open(id),
                Message::Module(modules::Event::Toggle(id)),
            ),
        };
        let previous = index.checked_sub(1).map(|i| items[i]);
        let next = items.get(index + 1).copied();
        reorder::keyboard_row(&app.workspace.preferences.shortcuts, button, move |down| {
            let target = if down { next } else { previous }?;
            Some(Message::Toolbar(Event::Move(item, target)))
        })
    }))
    .spacing(theme::FILE_PANEL_TOOL_INSET)
    .width(theme::FILE_PANEL_TOOL_SIZE);
    reorder::fixed_column(buttons, move |from, to| {
        Message::Toolbar(Event::Move(items[from], items[to]))
    })
}

pub(super) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let layers = stack![base];
    let Some(point) = app.toolbar_menu else {
        return layers.into();
    };
    layers
        .push(context_menu::overlay(
            space().width(Length::Fill).height(Length::Fill).into(),
            point,
            Size::new(244., 320.),
            || {
                let mut options = Column::with_children(
                    app.workspace
                        .preferences
                        .file_panels
                        .iter()
                        .copied()
                        .filter_map(|panel| {
                            let (icon, label, _) = file_tool(panel);
                            menu_item(app, Item::File(panel), icon, label)
                        }),
                );
                let bottom: Vec<_> = bottom_tools(app)
                    .into_iter()
                    .filter_map(|module| {
                        let (icon, label, _) = module_tool(module);
                        menu_item(app, Item::Module(module), icon, label)
                    })
                    .collect();
                if !bottom.is_empty() {
                    options = options.push(context_menu::separator()).extend(bottom);
                }
                scrollable(options).style(theme::scroll).into()
            },
            Message::Toolbar(Event::Menu(None)),
        ))
        .into()
}

fn menu_item(app: &App, item: Item, icon: Icon, label: Key) -> Option<Element<'_, Message>> {
    let key = item.key().filter(|_| item.available(app))?;
    let check: Element<'_, Message> = if item.visible(app) {
        container(sized_icon(Icon::Check, theme::BLUE, 16.))
            .id(format!("toolbar-checked-{key}"))
            .into()
    } else {
        space().width(16).into()
    };
    Some(
        container(
            context_menu::row(
                context_menu::icon_label(Some(icon), app.i18n.text(label)).push(check),
            )
            .focus_id(item.option_id())
            .on_press(Message::Toolbar(Event::Toggle(item))),
        )
        .id(format!("toolbar-toggle-{key}"))
        .into(),
    )
}
