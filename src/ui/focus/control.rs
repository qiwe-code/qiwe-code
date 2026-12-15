//! Give a control a visible keyboard focus and activate its action with Enter or Space.

use crate::ui::theme::iced;
use iced::{
    Element, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        renderer::Renderer as _,
        widget::{Operation, Tree, operation::Focusable, tree},
    },
    keyboard,
    widget::Id,
};

pub(crate) fn control<'a, M: Clone + 'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
    action: Option<M>,
    focus: fn(Id) -> M,
    activate: impl Fn(M, Rectangle) -> M + 'a,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action,
        role: Role::Control(focus),
        activate,
    })
}

pub(crate) fn tree_row<'a, M: Clone + 'a>(
    id: String,
    content: impl Into<Element<'a, M>>,
    action: M,
    depth: usize,
    expanded: Option<bool>,
    toggle: Option<M>,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action: Some(action),
        role: Role::Tree {
            identity: None,
            depth,
            expanded,
            toggle,
            fold: None,
        },
        activate: |message, _| message,
    })
}

/// Navigate by position but retain the same item when a live list is reordered.
pub(crate) fn indexed_row<'a, M: Clone + 'a>(
    id: String,
    identity: String,
    content: impl Into<Element<'a, M>>,
    action: M,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action: Some(action),
        role: Role::Tree {
            identity: Some(identity.into()),
            depth: 0,
            expanded: None,
            toggle: None,
            fold: None,
        },
        activate: |message, _| message,
    })
}

/// A declaration can both open a source location and contain child declarations.
pub(crate) fn tree_link<'a, M: Clone + 'a>(
    id: String,
    content: impl Into<Element<'a, M>>,
    open: M,
    depth: usize,
    expanded: bool,
    fold: M,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action: Some(open),
        role: Role::Tree {
            identity: None,
            depth,
            expanded: Some(expanded),
            toggle: Some(fold.clone()),
            fold: Some(fold),
        },
        activate: |message, _| message,
    })
}

pub(crate) fn menu_row<'a, M: Clone + 'a>(
    content: Element<'a, M>,
    action: M,
    submenu: Option<M>,
) -> Element<'a, M> {
    menu_row_with_id("menu-item".into(), content, action, submenu)
}

pub(crate) fn menu_row_with_id<'a, M: Clone + 'a>(
    id: Id,
    content: Element<'a, M>,
    action: M,
    submenu: Option<M>,
) -> Element<'a, M> {
    Element::new(Control {
        id,
        content,
        action: Some(action),
        role: Role::Menu(submenu),
        activate: |message, _| message,
    })
}

pub(crate) fn setting<'a, M: Clone + 'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
    action: M,
) -> Element<'a, M> {
    optional_setting(id, content, Some(action))
}

/// Keep existing focus when a control becomes temporarily unavailable.
pub(crate) fn optional_setting<'a, M: Clone + 'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
    action: Option<M>,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action,
        role: Role::Setting,
        activate: |message, _| message,
    })
}

pub(crate) fn menu_trigger<'a, M: Clone + 'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
    open: impl Fn(iced::Point) -> M + Clone + 'a,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: crate::ui::context_menu::anchored(content, open.clone()),
        action: None,
        role: Role::Anchor(Box::new(open)),
        activate: |message, _| message,
    })
}

pub(crate) fn adjustable<'a, M: Clone + 'a, A: Into<Option<M>>>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
    step: impl Fn(bool) -> A + 'a,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action: None,
        role: Role::Adjust(Box::new(move |forward| step(forward).into())),
        activate: |message, _| message,
    })
}

/// Give a read-only scrollable a tab stop without moving focus outside its dialog.
pub(crate) fn reading<'a, M: Clone + 'a>(
    id: impl Into<Id>,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    Element::new(Control {
        id: id.into(),
        content: content.into(),
        action: None,
        role: Role::Reading,
        activate: |message, _| message,
    })
}

pub(crate) struct ScrollText(pub(crate) keyboard::key::Named);

impl Operation for ScrollText {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        offset: Vector,
        state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        use keyboard::key::Named;
        if matches!(self.0, Named::ArrowLeft | Named::ArrowRight) {
            let delta = if self.0 == Named::ArrowRight {
                48.
            } else {
                -48.
            };
            state.scroll_to(
                iced::advanced::widget::operation::scrollable::AbsoluteOffset {
                    x: Some((offset.x + delta).clamp(0., (content.width - bounds.width).max(0.))),
                    y: None,
                },
            );
            return;
        }
        let max = (content.height - bounds.height).max(0.);
        let page = (bounds.height - 24.).max(1.);
        let target = match self.0 {
            Named::ArrowUp => offset.y - 24.,
            Named::ArrowDown => offset.y + 24.,
            Named::PageUp => offset.y - page,
            Named::PageDown => offset.y + page,
            Named::Home => 0.,
            Named::End => max,
            _ => return,
        };
        state.scroll_to(
            iced::advanced::widget::operation::scrollable::AbsoluteOffset {
                x: None,
                y: Some(target.clamp(0., max)),
            },
        );
    }
}

enum Role<'a, M> {
    Reading,
    Control(fn(Id) -> M),
    Setting,
    Anchor(Box<dyn Fn(iced::Point) -> M + 'a>),
    Adjust(Box<dyn Fn(bool) -> Option<M> + 'a>),
    Menu(Option<M>),
    Tree {
        identity: Option<Id>,
        depth: usize,
        expanded: Option<bool>,
        toggle: Option<M>,
        fold: Option<M>,
    },
}

struct Focus {
    id: Id,
    active: bool,
    row: bool,
}

/// Remember a row only while the current widget tree owns focus.
pub(super) fn focused_row(tree: &Tree) -> Option<(Id, usize)> {
    fn visit(tree: &Tree, index: &mut usize) -> Option<(Id, usize)> {
        if tree.tag == tree::Tag::of::<Focus>() {
            let field = tree.state.downcast_ref::<Focus>();
            if field.row {
                if field.active {
                    return Some((field.id.clone(), *index));
                }
                *index += 1;
            }
        }
        tree.children.iter().find_map(|child| visit(child, index))
    }
    visit(tree, &mut 0)
}

impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.active
    }
    fn focus(&mut self) {
        self.active = true;
    }
    fn unfocus(&mut self) {
        self.active = false;
    }
}

struct Control<'a, M, F> {
    id: Id,
    content: Element<'a, M>,
    action: Option<M>,
    role: Role<'a, M>,
    activate: F,
}

impl<M, F> Control<'_, M, F> {
    fn identity(&self) -> &Id {
        match &self.role {
            Role::Tree {
                identity: Some(id), ..
            } => id,
            _ => &self.id,
        }
    }
}

impl<M: Clone, F: Fn(M, Rectangle) -> M> Widget<M, Theme, Renderer> for Control<'_, M, F> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Focus {
            id: self.identity().clone(),
            active: false,
            row: matches!(self.role, Role::Tree { .. }),
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        if &tree.state.downcast_ref::<Focus>().id != self.identity() {
            tree.state = self.state();
            tree.children = self.children();
            return;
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
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let row = match self.role {
            Role::Tree {
                depth, expanded, ..
            } => Some((depth, expanded, false)),
            Role::Menu(_) => Some((0, None, true)),
            _ => None,
        };
        if let Some((depth, expanded, menu)) = row {
            operation.custom(
                Some(self.identity()),
                layout.bounds(),
                &mut super::RowInfo {
                    menu,
                    depth,
                    expanded,
                    focused: tree.state.downcast_ref::<Focus>().active,
                },
            );
        }
        if self.action.is_some()
            || matches!(self.role, Role::Adjust(_) | Role::Anchor(_) | Role::Reading)
            || tree.state.downcast_ref::<Focus>().active
        {
            operation.focusable(
                Some(&self.id),
                layout.bounds(),
                tree.state.downcast_mut::<Focus>(),
            );
        }
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let focused = tree.state.downcast_mut::<Focus>();
        if matches!(
            event,
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                | iced::Event::Touch(iced::touch::Event::FingerPressed { .. })
        ) {
            if (self.action.is_some()
                || matches!(self.role, Role::Adjust(_) | Role::Anchor(_) | Role::Reading))
                && bounds
                    .intersection(viewport)
                    .is_some_and(|visible| cursor.is_over(visible))
            {
                if let Role::Control(focus) = self.role {
                    shell.publish(focus(self.id.clone()));
                } else {
                    focused.focus();
                    shell.request_redraw();
                }
            } else if focused.active {
                focused.unfocus();
                shell.request_redraw();
            }
        }
        if focused.active
            && let iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                modifiers,
                repeat,
                ..
            }) = event
            && modifiers.is_empty()
            && !(*repeat
                && matches!(
                    key,
                    keyboard::key::Named::Enter | keyboard::key::Named::Space
                ))
        {
            use keyboard::key::Named;
            if matches!(self.role, Role::Reading)
                && matches!(
                    key,
                    Named::ArrowLeft
                        | Named::ArrowRight
                        | Named::ArrowUp
                        | Named::ArrowDown
                        | Named::PageUp
                        | Named::PageDown
                        | Named::Home
                        | Named::End
                )
            {
                self.content.as_widget_mut().operate(
                    &mut tree.children[0],
                    layout,
                    renderer,
                    &mut ScrollText(*key),
                );
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            let action = match (&self.role, key) {
                (Role::Adjust(step), Named::ArrowRight | Named::ArrowLeft) => {
                    step(*key == Named::ArrowRight)
                }
                (Role::Anchor(open), Named::Enter | Named::Space) => Some(open(iced::Point::new(
                    bounds.x,
                    bounds.y + bounds.height + 6.,
                ))),
                (Role::Menu(submenu), Named::ArrowRight) => submenu.clone(),
                (Role::Tree { toggle, .. }, Named::Space) => toggle.clone(),
                (
                    Role::Tree {
                        expanded: Some(true),
                        fold: Some(fold),
                        ..
                    },
                    Named::ArrowLeft,
                )
                | (
                    Role::Tree {
                        expanded: Some(false),
                        fold: Some(fold),
                        ..
                    },
                    Named::ArrowRight,
                ) => Some(fold.clone()),
                (_, Named::Space | Named::Enter)
                | (
                    Role::Tree {
                        expanded: Some(true),
                        ..
                    },
                    Named::ArrowLeft,
                )
                | (
                    Role::Tree {
                        expanded: Some(false),
                        ..
                    },
                    Named::ArrowRight,
                ) => self.action.clone(),
                _ => None,
            };
            if let Some(action) = action {
                shell.publish((self.activate)(action, bounds));
                shell.capture_event();
                return;
            }
        }
        let mut messages = Vec::new();
        let mut child = Shell::new(&mut messages);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut child,
            viewport,
        );
        shell.merge(child, |message| (self.activate)(message, bounds));
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        if tree.state.downcast_ref::<Focus>().active {
            draw_focus_ring(renderer, theme, layout.bounds(), viewport);
        }
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

pub(crate) fn draw_focus_ring(
    renderer: &mut Renderer,
    theme: &Theme,
    bounds: Rectangle,
    viewport: &Rectangle,
) {
    if let Some(clip) = bounds.intersection(viewport) {
        renderer.with_layer(clip, |renderer| {
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: iced::Border {
                        color: crate::ui::theme::BLUE.resolve(theme),
                        width: 1.,
                        radius: 3.0.into(),
                    },
                    ..renderer::Quad::default()
                },
                iced::Color::TRANSPARENT,
            )
        });
    }
}
