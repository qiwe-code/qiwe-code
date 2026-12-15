//! Render declarative panels described by external modules.

use crate::ui::theme::iced;
use crate::{
    app::modules::external,
    domain::modules::{ButtonStyle, TextStyle, WidgetAction, WidgetNode},
    ui::{
        focus::{self, KeyboardButton},
        theme,
    },
};
use iced::{
    Alignment, Element, Length,
    widget::{column, container, progress_bar, row, scrollable, space, text},
};

fn message(module: &str, widget: &str, action: WidgetAction) -> crate::app::Message {
    crate::app::Message::Module(crate::app::modules::Event::External(
        external::Event::Widget(module.to_owned(), widget.to_owned(), action),
    ))
}

// A scrollable with no enabled controls still needs a keyboard target.
fn has_focus_target(node: &WidgetNode) -> bool {
    match node {
        WidgetNode::Column { children, .. } | WidgetNode::Row { children, .. } => {
            children.iter().any(has_focus_target)
        }
        WidgetNode::TextInput { disabled, .. }
        | WidgetNode::Button { disabled, .. }
        | WidgetNode::Toggle { disabled, .. } => !disabled,
        WidgetNode::Checkbox { .. } | WidgetNode::Scroll { .. } => true,
        WidgetNode::Text { .. }
        | WidgetNode::Progress { .. }
        | WidgetNode::Separator
        | WidgetNode::Spacer => false,
    }
}

fn panel_scroll<'a>(
    module: &str,
    node: &'a WidgetNode,
    content: Element<'a, crate::app::Message>,
    index: usize,
) -> Element<'a, crate::app::Message> {
    let panel = scrollable(content)
        .style(theme::scroll)
        .height(Length::Fill);
    let panel = if index == 0 {
        panel.width(Length::Fill)
    } else {
        panel
    };
    if has_focus_target(node) {
        panel.into()
    } else {
        focus::reading(format!("external-scroll:{module}:{index}"), panel)
    }
}

/// Render one widget tree with the shared application theme.
pub(crate) fn render<'a>(
    module: &'a str,
    node: &'a WidgetNode,
) -> Element<'a, crate::app::Message> {
    render_node(module, node, &mut 0)
}

fn render_node<'a>(
    module: &'a str,
    node: &'a WidgetNode,
    scroll_index: &mut usize,
) -> Element<'a, crate::app::Message> {
    let content: Element<'_, crate::app::Message> = match node {
        WidgetNode::Column { children, spacing } => column(
            children
                .iter()
                .map(|child| render_node(module, child, scroll_index))
                .collect::<Vec<_>>(),
        )
        .spacing(f32::from(*spacing))
        .into(),
        WidgetNode::Row { children, spacing } => row(children
            .iter()
            .map(|child| render_node(module, child, scroll_index))
            .collect::<Vec<_>>())
        .spacing(f32::from(*spacing))
        .into(),
        WidgetNode::Text { content, style } => match style {
            TextStyle::Heading => text(content)
                .size(16)
                .font(theme::semibold())
                .shaping(text::Shaping::Advanced)
                .into(),
            TextStyle::Body => text(content)
                .size(13)
                .shaping(text::Shaping::Advanced)
                .into(),
            TextStyle::Caption => text(content)
                .size(12)
                .shaping(text::Shaping::Advanced)
                .into(),
            TextStyle::Muted => text(content)
                .size(13)
                .style(theme::MUTED.text())
                .shaping(text::Shaping::Advanced)
                .into(),
            TextStyle::Danger => text(content)
                .size(13)
                .style(theme::RED.text())
                .shaping(text::Shaping::Advanced)
                .into(),
        },
        WidgetNode::Button {
            id,
            label,
            style,
            disabled,
        } => theme::text_button(label)
            .style(match style {
                ButtonStyle::Primary => theme::primary,
                ButtonStyle::Secondary => theme::secondary,
                ButtonStyle::Danger => theme::danger,
            })
            .keyboard_action(
                format!("external:{module}:{id}"),
                (!disabled).then(|| message(module, id, WidgetAction::Click)),
            ),
        WidgetNode::TextInput {
            id,
            value,
            placeholder,
            disabled,
        } => {
            let widget = id.clone();
            let module_id = module.to_owned();
            theme::text_field(placeholder, value)
                .id(format!("external:{module}:{id}"))
                .on_input_maybe((!disabled).then_some(move |input: String| {
                    message(&module_id, &widget, WidgetAction::Change { value: input })
                }))
                .into()
        }
        WidgetNode::Checkbox { id, label, checked } => {
            let widget = id.clone();
            let module_id = module.to_owned();
            focus::setting(
                format!("external:{module}:{id}"),
                theme::checkbox(*checked)
                    .label(label.clone())
                    .on_toggle(move |value: bool| {
                        message(&module_id, &widget, WidgetAction::Toggle { value })
                    })
                    .text_size(13),
                message(module, id, WidgetAction::Toggle { value: !checked }),
            )
        }
        WidgetNode::Toggle {
            id,
            checked,
            disabled,
        } => {
            let widget = id.clone();
            let module_id = module.to_owned();
            let switch = theme::switch(*checked).on_toggle_maybe((!disabled).then_some(
                move |value: bool| message(&module_id, &widget, WidgetAction::Toggle { value }),
            ));
            if *disabled {
                switch.into()
            } else {
                focus::setting(
                    format!("external:{module}:{id}"),
                    switch,
                    message(module, id, WidgetAction::Toggle { value: !checked }),
                )
            }
        }
        WidgetNode::Progress { value } => container(
            progress_bar(0.0..=1.0, *value)
                .girth(6)
                .style(theme::source_progress),
        )
        .width(Length::Fill)
        .into(),
        WidgetNode::Separator => crate::ui::presentation::divider(),
        WidgetNode::Scroll { child } => {
            *scroll_index += 1;
            let index = *scroll_index;
            panel_scroll(
                module,
                child,
                render_node(module, child, scroll_index),
                index,
            )
        }
        WidgetNode::Spacer => space().into(),
    };
    content
}

/// Zone panel with a tab row when several modules share one zone.
pub(crate) fn zone_panel<'a>(
    app: &'a crate::app::App,
    zone: crate::domain::modules::Placement,
) -> Element<'a, crate::app::Message> {
    let modules = app.external_zone_modules(zone);
    let mut tabs = row![].spacing(4).align_y(Alignment::Center);
    let mut active_panel: Option<(&'a str, Option<&'a WidgetNode>)> = None;
    let active_id = app.modules.external.active.get(&zone);
    for module in &modules {
        let selected = active_id == Some(&module.manifest.id);
        let name = module
            .manifest
            .name
            .resolve(app.i18n.language().code())
            .to_owned();
        let select = crate::app::Message::Module(crate::app::modules::Event::External(
            external::Event::SelectZone(zone, module.manifest.id.clone()),
        ));
        tabs = tabs.push(
            theme::compact_button(name)
                .style(theme::action(selected))
                .keyboard_action(format!("module-tab:{}", module.manifest.id), select),
        );
        let panel = app
            .modules
            .external
            .sessions
            .get(&module.manifest.id)
            .and_then(|state| state.panel.as_ref());
        if selected || active_panel.is_none() {
            active_panel = Some((module.manifest.id.as_str(), panel));
        }
    }
    if modules.is_empty()
        && let Some(outgoing) = app.outgoing_zone(zone)
    {
        tabs = tabs.push(theme::compact_button(outgoing.title.as_str()).style(theme::action(true)));
        active_panel = Some((&outgoing.id, outgoing.panel.as_ref()));
    }
    let body = match active_panel {
        Some((id, Some(panel @ WidgetNode::Scroll { .. }))) => render(id, panel),
        Some((id, Some(panel))) => panel_scroll(id, panel, render(id, panel), 0),
        _ => container(space()).into(),
    };
    let tabs = scrollable(tabs)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .style(theme::scroll);
    let content = column![
        container(focus::inline_strip(tabs))
            .padding([6, 12])
            .width(Length::Fill),
        crate::ui::presentation::divider(),
        container(body).padding(12).width(Length::Fill),
    ]
    .width(Length::Fill);
    if modules.is_empty() {
        // A sliding panel can still display its last frame after the module stops.
        content.into()
    } else {
        focus::toolbar(content)
    }
}

/// Compact header strip for modules placed in the workspace header.
pub(crate) fn header_panel<'a>(app: &'a crate::app::App) -> Element<'a, crate::app::Message> {
    let modules = app.external_zone_modules(crate::domain::modules::Placement::Header);
    let mut strip = row![].spacing(12).align_y(Alignment::Center);
    let mut has_content = false;
    let mut interactive = false;
    for module in &modules {
        if let Some(state) = app.modules.external.sessions.get(&module.manifest.id)
            && let Some(panel) = &state.panel
        {
            has_content = true;
            interactive |= has_focus_target(panel);
            strip = strip.push(render(&module.manifest.id, panel));
        }
    }
    let bar = || scrollable::Scrollbar::default().width(3).scroller_width(3);
    let controls = scrollable::Scrollable::with_direction(
        strip,
        scrollable::Direction::Both {
            horizontal: bar(),
            vertical: bar(),
        },
    )
    .style(theme::scroll);
    let controls = if has_content && !interactive {
        focus::reading("external-header-scroll", controls)
    } else {
        controls.into()
    };
    focus::header_form(
        container(controls)
            .max_width(320)
            .max_height(theme::WORKSPACE_HEADER_HEIGHT),
    )
}
