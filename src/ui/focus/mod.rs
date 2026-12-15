//! Move focus between form fields or tree rows and keep the focused item visible.

mod control;
pub(crate) use control::{control, tree_row};

use crate::ui::theme::iced;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{
            Operation, Tree,
            operation::{self, Outcome, focusable},
        },
    },
    keyboard::{self, key::Named},
};

pub(crate) fn modal_scope<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        content,
        scope: Scope::Modal,
    })
}

pub(crate) fn form<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        content,
        scope: Scope::Form,
    })
}

const FILE_TREE: &str = "workspace-file-tree";

pub(crate) fn focus_after_preview<M: Send + 'static>(editor: String) -> iced::Task<M> {
    let rows = operation::scope(FILE_TREE.into(), focusable::count());
    iced::advanced::widget::operate(rows).then(move |count| {
        if count.focused.is_some() {
            iced::Task::none()
        } else {
            iced::widget::operation::focus(editor.clone())
        }
    })
}

pub(crate) fn tree<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(Input {
        content: iced::widget::container(content).id(FILE_TREE).into(),
        scope: Scope::Tree,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    Modal,
    Form,
    Tree,
}

struct Input<'a, Message> {
    content: Element<'a, Message>,
    scope: Scope,
}

impl<Message> Widget<Message, Theme, Renderer> for Input<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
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
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(key),
            modifiers,
            ..
        }) = event
        {
            let target = match (self.scope, key) {
                (
                    Scope::Tree,
                    Named::ArrowUp | Named::ArrowDown | Named::ArrowLeft | Named::ArrowRight,
                ) if modifiers.is_empty() => {
                    let mut rows = TreeRows::default();
                    self.operate(tree, layout, renderer, &mut rows);
                    rows.target(*key)
                }
                (Scope::Form | Scope::Modal, Named::Tab)
                    if modifiers.is_empty() || *modifiers == keyboard::Modifiers::SHIFT =>
                {
                    let mut count = focusable::count();
                    self.operate(
                        tree,
                        layout,
                        renderer,
                        &mut operation::black_box(&mut count),
                    );
                    match count.finish() {
                        Outcome::Some(count)
                            if count.total > 0
                                && (self.scope == Scope::Modal || count.focused.is_some()) =>
                        {
                            Some(if modifiers.shift() {
                                (count.focused.unwrap_or(0) + count.total - 1) % count.total
                            } else {
                                count.focused.map_or(0, |index| (index + 1) % count.total)
                            })
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(target) = target {
                let mut focus = FocusField {
                    target,
                    ..Default::default()
                };
                self.operate(tree, layout, renderer, &mut focus);
                if !focus.offsets.is_empty() {
                    self.operate(
                        tree,
                        layout,
                        renderer,
                        &mut Reveal {
                            next: 0,
                            offsets: focus.offsets,
                        },
                    );
                }
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        }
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
        if self.scope == Scope::Modal && !matches!(event, Event::Window(_)) {
            shell.capture_event();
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

struct RowInfo {
    depth: usize,
    expanded: Option<bool>,
    focused: bool,
}

#[derive(Default)]
struct TreeRows {
    depths: Vec<usize>,
    focused: Option<(usize, Option<bool>)>,
}

impl Operation for TreeRows {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn custom(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if let Some(row) = state.downcast_ref::<RowInfo>() {
            if row.focused {
                self.focused = Some((self.depths.len(), row.expanded));
            }
            self.depths.push(row.depth);
        }
    }
}

impl TreeRows {
    fn target(&self, key: Named) -> Option<usize> {
        let (index, expanded) = self.focused?;
        let depth = self.depths[index];
        match key {
            Named::ArrowUp => Some(index.saturating_sub(1)),
            Named::ArrowDown => Some((index + 1).min(self.depths.len() - 1)),
            Named::ArrowLeft if expanded != Some(true) => self.depths[..index]
                .iter()
                .rposition(|parent| *parent < depth),
            Named::ArrowRight if expanded == Some(true) => self
                .depths
                .get(index + 1)
                .filter(|child| **child > depth)
                .map(|_| index + 1),
            // Let the focused folder handle expansion and collapse.
            _ => None,
        }
    }
}

#[derive(Default)]
struct FocusField {
    index: usize,
    target: usize,
    next_scroll: usize,
    entering: Option<ScrollArea>,
    ancestors: Vec<ScrollArea>,
    offsets: Vec<(usize, f32)>,
}

struct ScrollArea {
    index: usize,
    bounds: Rectangle,
    offset: f32,
    maximum: f32,
}

impl Operation for FocusField {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        if let Some(scroll) = self.entering.take() {
            self.ancestors.push(scroll);
            visit(self);
            self.ancestors.pop();
        } else {
            visit(self);
        }
    }

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        offset: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        self.entering = Some(ScrollArea {
            index: self.next_scroll,
            bounds,
            offset: offset.y,
            maximum: (content.height - bounds.height).max(0.),
        });
        self.next_scroll += 1;
    }

    fn focusable(
        &mut self,
        _: Option<&iced::widget::Id>,
        mut bounds: Rectangle,
        field: &mut dyn focusable::Focusable,
    ) {
        if self.index == self.target {
            field.focus();
            for scroll in self.ancestors.iter().rev() {
                let top = bounds.y - scroll.bounds.y;
                let last = top - (scroll.bounds.height - bounds.height).max(0.);
                let offset = scroll.offset.clamp(last, top).clamp(0., scroll.maximum);
                if offset != scroll.offset {
                    self.offsets.push((scroll.index, offset));
                }
                bounds.y -= offset;
            }
        } else {
            field.unfocus();
        }
        self.index += 1;
    }
}

struct Reveal {
    next: usize,
    offsets: Vec<(usize, f32)>,
}

impl Operation for Reveal {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }

    fn scrollable(
        &mut self,
        _: Option<&iced::widget::Id>,
        _: Rectangle,
        _: Rectangle,
        _: Vector,
        state: &mut dyn operation::Scrollable,
    ) {
        if let Some((_, y)) = self.offsets.iter().find(|(index, _)| *index == self.next) {
            state.scroll_to(operation::scrollable::AbsoluteOffset {
                x: None,
                y: Some(*y),
            });
        }
        self.next += 1;
    }
}

#[cfg(test)]
mod tests;
