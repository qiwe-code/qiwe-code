//! Anchor context menus to right-click positions without tracking every pointer movement.

use crate::ui::theme::iced;
mod item;
pub(crate) use item::{ICON_COLUMN_WIDTH, action, action_style, icon_label, label};

use iced::advanced::Renderer as _;
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Transformation, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Operation, Tree, tree},
    },
    keyboard,
    widget::{container, mouse_area, opaque, responsive, space, stack},
};
use std::time::{Duration, Instant};

pub(crate) fn trigger<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_open: impl Fn(Point) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content: content.into(),
        on_open: Some(Box::new(move |point, _| on_open(point))),
        on_key: None,
        window_anchor: None,
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: false,
        fallback: false,
    })
}

/// Convert a focused control's content coordinates to window coordinates.
#[derive(Default)]
struct FocusPoint {
    offset: Vector,
    entering: Vector,
    point: Option<Point>,
}

impl Operation for FocusPoint {
    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: Rectangle,
        _: Rectangle,
        offset: Vector,
        _: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        self.entering = offset;
    }

    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        let previous = self.offset;
        self.offset += std::mem::take(&mut self.entering);
        visit(self);
        self.offset = previous;
    }

    fn focusable(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        field: &mut dyn iced::advanced::widget::operation::Focusable,
    ) {
        if field.is_focused() {
            self.point = Some(bounds.center() - self.offset);
        }
    }
}

/// Resolve popup anchors before a scrollable translates pointer or keyboard events.
pub(crate) fn window_anchor<'a, Message: 'a>(
    content: Element<'a, Message>,
    map: fn(Message, Point) -> Message,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content,
        on_open: None,
        on_key: None,
        window_anchor: Some(map),
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: false,
        fallback: false,
    })
}

/// Include the content-relative position for widgets that perform hit testing.
pub(crate) fn positioned<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_open: impl Fn(Point, Option<Point>) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content: content.into(),
        on_open: Some(Box::new(on_open)),
        on_key: None,
        window_anchor: None,
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: false,
        fallback: false,
    })
}

pub(crate) fn fallback<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_open: impl Fn(Point) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content: content.into(),
        on_open: Some(Box::new(move |point, _| on_open(point))),
        on_key: None,
        window_anchor: None,
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: false,
        fallback: true,
    })
}

pub(crate) fn anchored<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    on_open: impl Fn(Point) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content: content.into(),
        on_open: Some(Box::new(move |point, _| on_open(point))),
        on_key: None,
        window_anchor: None,
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: true,
        fallback: false,
    })
}

type KeyHandler<'a, Message> = Box<dyn Fn(&keyboard::Event) -> Option<Message> + 'a>;

/// Handle popup keys before focused content can consume them.
pub(crate) fn on_key<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    handler: impl Fn(&keyboard::Event) -> Option<Message> + 'a,
) -> Element<'a, Message> {
    key_handler(content.into(), false, Box::new(handler))
}

/// Intercept shortcuts only while a field inside the content owns keyboard focus.
pub(crate) fn on_focused_key<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    handler: impl Fn(&keyboard::Event) -> Option<Message> + 'a,
) -> Element<'a, Message> {
    key_handler(content.into(), true, Box::new(handler))
}

fn key_handler<'a, Message: 'a>(
    content: Element<'a, Message>,
    focused_only: bool,
    handler: KeyHandler<'a, Message>,
) -> Element<'a, Message> {
    Element::new(Trigger {
        content,
        on_open: None,
        on_key: Some((focused_only, handler)),
        window_anchor: None,
        popup_position: None,
        animate: false,
        leave_submenu: None,
        anchored: false,
        fallback: false,
    })
}

pub(crate) fn dismiss_on_escape<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
    dismiss: Message,
) -> Element<'a, Message> {
    on_key(content, move |event| {
        matches!(
            event,
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }
        )
        .then(|| dismiss.clone())
    })
}

struct SubmenuExit<'a, Message> {
    standalone: bool,
    dismiss: Box<dyn Fn() -> Message + 'a>,
}

/// Keyboard triggers have an anchor but no pointer hit in the underlying content.
type OpenHandler<'a, M> = Box<dyn Fn(Point, Option<Point>) -> M + 'a>;

struct Trigger<'a, Message> {
    content: Element<'a, Message>,
    on_open: Option<OpenHandler<'a, Message>>,
    on_key: Option<(bool, KeyHandler<'a, Message>)>,
    window_anchor: Option<fn(Message, Point) -> Message>,
    popup_position: Option<Placement>,
    animate: bool,
    leave_submenu: Option<SubmenuExit<'a, Message>>,
    anchored: bool,
    fallback: bool,
}

struct Entrance {
    placement: Placement,
    start: Option<Instant>,
}

impl Entrance {
    fn new(placement: Placement, animate: bool) -> Self {
        Self {
            placement,
            start: animate.then(Instant::now),
        }
    }

    fn scale(&self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            return 1.;
        };
        let duration = super::theme::CONTEXT_MENU_ENTRANCE.as_secs_f32();
        let progress = (now.saturating_duration_since(start).as_secs_f32() / duration).min(1.);
        1. - 0.04 * (1. - progress).powi(3)
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Trigger<'_, Message> {
    fn tag(&self) -> tree::Tag {
        if self.popup_position.is_some() {
            tree::Tag::of::<Entrance>()
        } else {
            tree::Tag::stateless()
        }
    }
    fn state(&self) -> tree::State {
        self.popup_position.map_or(tree::State::None, |placement| {
            tree::State::new(Entrance::new(placement, self.animate))
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        if let Some(placement) = self.popup_position {
            let entrance = tree.state.downcast_mut::<Entrance>();
            if entrance.placement != placement {
                *entrance = Entrance::new(placement, self.animate);
            }
        }
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let Some(position) = self.popup_position else {
            return node;
        };
        let available = limits.max();
        let panel = node.size();
        node.move_to(position.origin(panel, available))
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if self.popup_position.is_some()
            && let Event::Window(iced::window::Event::RedrawRequested(now)) = event
        {
            let entrance = tree.state.downcast_ref::<Entrance>();
            if let Some(start) = entrance.start {
                let end = start + super::theme::CONTEXT_MENU_ENTRANCE;
                if *now < end {
                    shell.request_redraw_at((*now + Duration::from_millis(16)).min(end));
                }
            }
        }
        if let Some(Placement::Beside { anchor, .. }) = self.popup_position
            && let Some(exit) = &self.leave_submenu
        {
            if exit.standalone
                && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
                && !cursor.is_over(anchor)
                && !cursor.is_over(layout.bounds())
            {
                shell.publish((exit.dismiss)());
                shell.capture_event();
                return;
            }
            let outside = match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    !inside_submenu(anchor, layout.bounds(), *position)
                }
                Event::Mouse(mouse::Event::CursorLeft) => true,
                Event::Mouse(mouse::Event::WheelScrolled { .. }) => {
                    !cursor.is_over(layout.bounds())
                }
                Event::Window(iced::window::Event::RedrawRequested(_)) => cursor
                    .position()
                    .is_some_and(|point| !inside_submenu(anchor, layout.bounds(), point)),
                _ => false,
            };
            if outside {
                shell.publish((exit.dismiss)());
            }
        }
        if !self.anchored
            && !self.fallback
            && self.on_open.is_some()
            && let Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                modifiers,
                repeat: false,
                ..
            }) = event
            && ((*key == keyboard::key::Named::F10 && *modifiers == keyboard::Modifiers::SHIFT)
                || (*key == keyboard::key::Named::ContextMenu && modifiers.is_empty()))
        {
            use iced::advanced::widget::operation::{self, Outcome, focusable};
            let mut count = focusable::count();
            self.operate(
                tree,
                layout,
                renderer,
                &mut operation::black_box(&mut count),
            );
            if let Some(open) = &self.on_open
                && matches!(count.finish(), Outcome::Some(count) if count.focused.is_some())
            {
                let bounds = layout.bounds();
                let point = bounds.intersection(viewport).unwrap_or(bounds).center();
                shell.publish(open(point, None));
                shell.capture_event();
                return;
            }
        }
        if let Event::Keyboard(event) = event
            && let Some((focused_only, handler)) = &self.on_key
            && let Some(message) = handler(event)
        {
            use iced::advanced::widget::operation::{self, Outcome, focusable};
            let focused = !focused_only || {
                let mut count = focusable::count();
                self.operate(
                    tree,
                    layout,
                    renderer,
                    &mut operation::black_box(&mut count),
                );
                matches!(count.finish(), Outcome::Some(count) if count.focused.is_some())
            };
            if focused {
                shell.publish(message);
                shell.capture_event();
                return;
            }
        }
        let anchor = self.window_anchor.and_then(|map| {
            let point = match event {
                Event::Mouse(mouse::Event::ButtonPressed(
                    mouse::Button::Right | mouse::Button::Left,
                )) => cursor.position()?,
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key:
                        keyboard::Key::Named(
                            keyboard::key::Named::F10
                            | keyboard::key::Named::ContextMenu
                            | keyboard::key::Named::Enter
                            | keyboard::key::Named::Space,
                        ),
                    ..
                }) => {
                    let mut focused = FocusPoint::default();
                    self.operate(tree, layout, renderer, &mut focused);
                    focused.point?
                }
                _ => return None,
            };
            Some((map, point))
        });
        let mut update_child = |shell: &mut Shell<'_, Message>| {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        };
        if let Some((map, point)) = anchor {
            let mut messages = Vec::new();
            let mut child_shell = Shell::new(&mut messages);
            update_child(&mut child_shell);
            shell.merge(child_shell, |message| map(message, point));
            return;
        }
        if self.fallback {
            update_child(shell);
            if shell.is_event_captured() {
                return;
            }
        }
        let button = if self.anchored {
            mouse::Button::Left
        } else {
            mouse::Button::Right
        };
        if matches!(event, Event::Mouse(mouse::Event::ButtonPressed(pressed)) if *pressed == button)
            && let Some(on_open) = &self.on_open
            && let Some(position) = cursor
                .position()
                .filter(|point| layout.bounds().contains(*point) && viewport.contains(*point))
        {
            let position = if self.anchored {
                let bounds = layout.bounds();
                Point::new(bounds.x, bounds.y + bounds.height + 6.)
            } else {
                position
            };
            shell.publish(on_open(
                position,
                Some(Point::new(
                    position.x - layout.bounds().x,
                    position.y - layout.bounds().y,
                )),
            ));
            shell.capture_event();
            return;
        }
        if !self.fallback {
            update_child(shell);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.anchored && cursor.is_over(layout.bounds()) && cursor.is_over(*viewport) {
            return mouse::Interaction::Pointer;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let draw = |renderer: &mut Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        };
        if let Some(placement) = self.popup_position {
            let scale = tree.state.downcast_ref::<Entrance>().scale(Instant::now());
            if scale < 1. {
                let pivot = placement.pivot(layout.bounds());
                let transform = Transformation::translate(pivot.x, pivot.y)
                    * Transformation::scale(scale)
                    * Transformation::translate(-pivot.x, -pivot.y);
                renderer.with_transformation(transform, draw);
                return;
            }
        }
        draw(renderer);
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

pub(crate) use super::presentation::divider as separator;

pub(crate) const ROW_PADDING: [u16; 2] = [5, 8];
pub(crate) const TEXT_SIZE: f32 = 13.;
pub(crate) const SURFACE_PADDING: u16 = 6;

pub(crate) struct MenuButton<'a, M> {
    button: iced::widget::Button<'a, M>,
    focus_id: iced::widget::Id,
    action: Option<M>,
    submenu: Option<M>,
}

impl<'a, M: Clone + 'a> MenuButton<'a, M> {
    pub(crate) fn focus_id(mut self, id: impl Into<iced::widget::Id>) -> Self {
        self.focus_id = id.into();
        self
    }

    pub(crate) fn on_press(self, action: M) -> Self {
        self.on_press_maybe(Some(action))
    }

    pub(crate) fn on_press_maybe(mut self, action: Option<M>) -> Self {
        self.action = action;
        self
    }

    pub(crate) fn height(mut self, height: impl Into<Length>) -> Self {
        self.button = self.button.height(height);
        self
    }

    pub(crate) fn style(
        mut self,
        style: impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style + 'a,
    ) -> Self {
        self.button = self.button.style(style);
        self
    }
}

impl<'a, M: Clone + 'a> From<MenuButton<'a, M>> for Element<'a, M> {
    fn from(item: MenuButton<'a, M>) -> Self {
        let Some(action) = item.action else {
            return item.button.into();
        };
        super::focus::menu_row_with_id(
            item.focus_id,
            item.button.on_press(action.clone()).into(),
            action,
            item.submenu,
        )
    }
}

pub(crate) fn row<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> MenuButton<'a, Message> {
    MenuButton {
        focus_id: "menu-item".into(),
        button: iced::widget::button(content)
            .padding(ROW_PADDING)
            .width(Length::Fill)
            .style(super::theme::action(false)),
        action: None,
        submenu: None,
    }
}

pub(crate) fn text_row<'a, Message: Clone + 'a>(label: String) -> MenuButton<'a, Message> {
    row(iced::widget::text(label)
        .size(TEXT_SIZE)
        .wrapping(iced::widget::text::Wrapping::None))
}

pub(crate) fn branch<'a, Message: Clone + 'a>(
    id: iced::widget::Id,
    key: crate::i18n::Key,
    title: String,
    selected: bool,
    hover: Option<Message>,
    press: Option<Message>,
) -> Element<'a, Message> {
    let mut control = row(label(key, title).push(super::icons::sized_icon(
        super::icons::Icon::Right,
        super::theme::MUTED,
        12.,
    )))
    .style(super::theme::action(selected))
    .on_press_maybe(press);
    control.submenu = hover.clone();
    let area = mouse_area(container(control).id(id));
    match hover {
        Some(message) => area.on_enter(message).into(),
        None => area.into(),
    }
}

pub(crate) fn surface<'a, Message: 'a>(
    content: Element<'a, Message>,
    width: f32,
) -> Element<'a, Message> {
    styled_surface(content, width, super::theme::context_menu)
}

fn styled_surface<'a, Message: 'a>(
    content: Element<'a, Message>,
    width: f32,
    style: impl Fn(&Theme) -> container::Style + 'a,
) -> Element<'a, Message> {
    opaque(
        container(content)
            .padding(SURFACE_PADDING)
            .width(width)
            .style(style),
    )
}

fn popup_origin(anchor: f32, extent: f32, available: f32) -> f32 {
    let anchor = anchor.clamp(0., available);
    if anchor + extent <= available {
        anchor
    } else if extent <= anchor {
        anchor - extent
    } else {
        (available - extent).max(0.)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Cursor(Point),
    Beside { anchor: Rectangle, x: f32 },
}

impl Placement {
    fn pivot(self, bounds: Rectangle) -> Point {
        let point = match self {
            Self::Cursor(point) => point,
            Self::Beside { anchor, .. } => anchor.center(),
        };
        Point::new(
            point.x.clamp(bounds.x, bounds.x + bounds.width),
            point.y.clamp(bounds.y, bounds.y + bounds.height),
        )
    }

    fn origin(self, panel: Size, available: Size) -> Point {
        match self {
            Self::Cursor(point) => Point::new(
                popup_origin(point.x, panel.width, available.width),
                popup_origin(point.y, panel.height, available.height),
            ),
            Self::Beside { anchor, x } => Point::new(
                x,
                anchor
                    .y
                    .clamp(0., (available.height - panel.height).max(0.)),
            ),
        }
    }
}

impl Placement {
    fn beside(anchor: Rectangle, width: f32, available: f32, overlap: f32) -> Self {
        let right = anchor.x + anchor.width - overlap;
        let left = anchor.x - width + overlap;
        let max_x = (available - width).max(0.);
        let x = if right <= max_x || (left < 0. && right - max_x <= -left) {
            right
        } else {
            left
        };
        Self::Beside {
            anchor,
            x: x.clamp(0., max_x),
        }
    }
}

fn inside_submenu(anchor: Rectangle, panel: Rectangle, point: Point) -> bool {
    anchor.contains(point) || panel.contains(point)
}

/// Match the base widget's position in a menu or a centered dialog.
pub(crate) fn idle<'a, Message: 'a>(base: Element<'a, Message>) -> Element<'a, Message> {
    on_key(stack![base], |_| None)
}

/// Keep the same base widget when the popup can use several different layouts.
pub(crate) fn slot<'a, Message: 'a>(
    base: Element<'a, Message>,
    popup: Option<impl FnOnce(Element<'a, Message>) -> Element<'a, Message>>,
) -> Element<'a, Message> {
    stack![base]
        .extend(popup.map(|popup| popup(space().width(Length::Fill).height(Length::Fill).into())))
        .into()
}

pub(crate) fn overlay<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    position: Point,
    size: Size,
    content: impl Fn() -> Element<'a, Message> + 'a,
    dismiss: Message,
) -> Element<'a, Message> {
    overlay_with(
        base,
        position,
        move |available| surface(content(), size.width.min(available)),
        dismiss,
    )
}

/// Position a module-styled menu using the same event handling and screen bounds.
pub(crate) fn overlay_with<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    position: Point,
    content: impl Fn(f32) -> Element<'a, Message> + 'a,
    dismiss: Message,
) -> Element<'a, Message> {
    modal(
        base,
        panel(
            move |width| (Placement::Cursor(position), content(width)),
            None,
        ),
        dismiss,
    )
}

pub(crate) fn beside<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    active: Option<(Rectangle, Message)>,
    width: f32,
    content: impl Fn() -> Element<'a, Message> + 'a,
    has_parent: bool,
) -> Element<'a, Message> {
    let mut layers = stack![base];
    if let Some((anchor, dismiss)) = &active {
        let padding = if has_parent {
            f32::from(SURFACE_PADDING)
        } else {
            0.
        };
        let anchor = Rectangle {
            x: anchor.x - padding,
            width: anchor.width + padding * 2.,
            ..*anchor
        };

        layers = layers.push(panel(
            move |available| {
                let width = width.min(available);
                let overlap = if has_parent {
                    super::theme::CONTEXT_SUBMENU_OVERLAP
                } else {
                    0.
                };
                let placement = Placement::beside(anchor, width, available, overlap);
                (
                    placement,
                    styled_surface(content(), width, super::theme::context_submenu),
                )
            },
            Some((!has_parent, dismiss.clone())),
        ));
    }
    on_key(layers, move |event| {
        if matches!(
            event,
            keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(
                    keyboard::key::Named::Escape | keyboard::key::Named::ArrowLeft
                ),
                ..
            }
        ) {
            active.as_ref().map(|(_, dismiss)| dismiss.clone())
        } else {
            None
        }
    })
}

fn panel<'a, Message: Clone + 'a>(
    place: impl Fn(f32) -> (Placement, Element<'a, Message>) + 'a,
    leave: Option<(bool, Message)>,
) -> Element<'a, Message> {
    let animate = super::motion::current().map_or_else(
        || !crate::app::windows::reduce_motion(),
        |presentation| presentation.animate,
    );
    responsive(move |available| {
        let (placement, content) = place(available.width);
        Element::new(Trigger {
            content: super::focus::menu(content),
            on_open: None,
            on_key: None,
            window_anchor: None,
            popup_position: Some(placement),
            animate,
            leave_submenu: leave.clone().map(|(standalone, message)| SubmenuExit {
                standalone,
                dismiss: Box::new(move || message.clone()),
            }),
            anchored: false,
            fallback: false,
        })
    })
    .into()
}

fn modal<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    popup: Element<'a, Message>,
    dismiss: Message,
) -> Element<'a, Message> {
    let content = stack![
        base,
        opaque(
            mouse_area(popup)
                .on_press(dismiss.clone())
                .on_right_press(dismiss.clone())
        )
    ];
    dismiss_on_escape(content, dismiss)
}

#[cfg(test)]
mod tests;
