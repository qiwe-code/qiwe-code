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
        focus: Some(focus),
        depth: 0,
        expanded: None,
        toggle: None,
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
        focus: None,
        depth,
        expanded,
        toggle,
        activate: |message, _| message,
    })
}

struct Focus {
    id: Id,
    active: bool,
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
    focus: Option<fn(Id) -> M>,
    depth: usize,
    expanded: Option<bool>,
    toggle: Option<M>,
    activate: F,
}

impl<M: Clone, F: Fn(M, Rectangle) -> M> Widget<M, Theme, Renderer> for Control<'_, M, F> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Focus {
            id: self.id.clone(),
            active: false,
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        if tree.state.downcast_ref::<Focus>().id != self.id {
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
        if self.focus.is_none() {
            operation.custom(
                Some(&self.id),
                layout.bounds(),
                &mut super::RowInfo {
                    depth: self.depth,
                    expanded: self.expanded,
                    focused: tree.state.downcast_ref::<Focus>().active,
                },
            );
        }
        if self.action.is_some() || tree.state.downcast_ref::<Focus>().active {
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
            if self.action.is_some()
                && bounds
                    .intersection(viewport)
                    .is_some_and(|visible| cursor.is_over(visible))
            {
                if let Some(focus) = self.focus {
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
                ..
            }) = event
            && modifiers.is_empty()
        {
            use keyboard::key::Named;
            let action = match key {
                Named::Space if self.focus.is_none() => &self.toggle,
                Named::Space | Named::Enter => &self.action,
                Named::ArrowLeft if self.expanded == Some(true) => &self.action,
                Named::ArrowRight if self.expanded == Some(false) => &self.action,
                _ => &None,
            };
            if let Some(action) = action {
                shell.publish((self.activate)(action.clone(), bounds));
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
        if tree.state.downcast_ref::<Focus>().active
            && let Some(clip) = layout.bounds().intersection(viewport)
        {
            renderer.with_layer(clip, |renderer| {
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: layout.bounds(),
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
