//! Keep a movable surface inside its workspace and preserve the child widget state.

use super::theme::{self, iced};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer,
        widget::{Operation, Tree, tree},
    },
    window,
};

const MARGIN: f32 = 12.;
const HEADER: f32 = 38.;
const HEADER_ACTION: f32 = 44.;
const GRIP: f32 = 18.;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Placement {
    pub origin: Option<Point>,
    pub size: Option<Size>,
}

#[derive(Clone, Copy)]
pub(crate) enum Anchor {
    Center { top: f32 },
    Right { top: f32 },
}

#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub width: f32,
    pub height: Option<f32>,
    pub minimum: Size,
    pub anchor: Anchor,
}

pub(crate) fn panel<'a, Message: 'a>(
    content: Element<'a, Message>,
    placement: Placement,
    bounds: Bounds,
    on_change: impl Fn(Placement) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Panel {
        content,
        placement,
        bounds,
        on_change: Box::new(on_change),
    })
}

struct Panel<'a, Message> {
    content: Element<'a, Message>,
    placement: Placement,
    bounds: Bounds,
    on_change: Box<dyn Fn(Placement) -> Message + 'a>,
}

#[derive(Clone, Copy, PartialEq)]
enum Handle {
    Title,
    Corner,
}

struct Drag {
    handle: Handle,
    pointer: Point,
    panel: Rectangle,
}

impl Bounds {
    pub(crate) fn title_id(self) -> &'static str {
        if self.right_anchored() {
            "floating-right-title"
        } else {
            "floating-center-title"
        }
    }

    fn keyboard_drag(self, event: &Event) -> Option<(Handle, Vector)> {
        use iced::keyboard::{Event as KeyEvent, Key, Modifiers, key::Named};
        let Event::Keyboard(KeyEvent::KeyPressed {
            key: Key::Named(key),
            modifiers,
            ..
        }) = event
        else {
            return None;
        };
        let handle = if modifiers.is_empty() {
            Handle::Title
        } else if *modifiers == Modifiers::SHIFT {
            Handle::Corner
        } else {
            return None;
        };
        let mut delta = match key {
            Named::ArrowUp => Vector::new(0., -16.),
            Named::ArrowDown => Vector::new(0., 16.),
            Named::ArrowLeft => Vector::new(-16., 0.),
            Named::ArrowRight => Vector::new(16., 0.),
            _ => return None,
        };
        if handle == Handle::Corner && self.right_anchored() {
            delta.x = -delta.x;
        }
        Some((handle, delta))
    }

    fn right_anchored(self) -> bool {
        matches!(self.anchor, Anchor::Right { .. })
    }

    fn grip(self, panel: Rectangle) -> Rectangle {
        Rectangle {
            x: if self.right_anchored() {
                panel.x
            } else {
                panel.x + (panel.width - GRIP).max(0.)
            },
            y: panel.y + (panel.height - GRIP).max(0.),
            width: GRIP.min(panel.width),
            height: GRIP.min(panel.height),
        }
    }

    fn handle(self, panel: Rectangle, point: Point) -> Option<Handle> {
        if self.grip(panel).contains(point) {
            Some(Handle::Corner)
        } else if panel.contains(point)
            && point.y < panel.y + HEADER
            && point.x < panel.x + panel.width - HEADER_ACTION
        {
            Some(Handle::Title)
        } else {
            None
        }
    }

    fn initial_origin(self, available: Rectangle, size: Size) -> Point {
        let (x, y) = match self.anchor {
            Anchor::Center { top } => ((available.width - size.width) / 2., top),
            Anchor::Right { top } => (available.width - size.width - MARGIN, top),
        };
        Point::new(x, y)
    }
}

fn safe_area(size: Size) -> Rectangle {
    let x = MARGIN.min(size.width / 2.);
    let y = MARGIN.min(size.height / 2.);
    Rectangle {
        x,
        y,
        width: (size.width - 2. * x).max(0.),
        height: (size.height - 2. * y).max(0.),
    }
}

fn fit_origin(origin: Point, size: Size, area: Rectangle) -> Point {
    Point::new(
        origin
            .x
            .clamp(area.x, area.x + (area.width - size.width).max(0.)),
        origin
            .y
            .clamp(area.y, area.y + (area.height - size.height).max(0.)),
    )
}

impl Drag {
    fn placement(
        &self,
        point: Point,
        area: Rectangle,
        bounds: Bounds,
        current: Placement,
    ) -> Placement {
        let delta = point - self.pointer;
        let size = self.panel.size();
        let origin = self.panel.position();
        match self.handle {
            Handle::Title => Placement {
                origin: Some(fit_origin(origin + delta, size, area)),
                ..current
            },
            Handle::Corner => {
                let from_left = bounds.right_anchored();
                let right = origin.x + size.width;
                let maximum_width = if from_left {
                    right - area.x
                } else {
                    area.x + area.width - origin.x
                }
                .max(0.);
                let maximum_height = (area.y + area.height - origin.y).max(0.);
                let width = (size.width + if from_left { -delta.x } else { delta.x })
                    .clamp(bounds.minimum.width.min(maximum_width), maximum_width);
                let height = (size.height + delta.y)
                    .clamp(bounds.minimum.height.min(maximum_height), maximum_height);
                Placement {
                    origin: Some(Point::new(
                        if from_left { right - width } else { origin.x },
                        origin.y,
                    )),
                    size: Some(Size::new(width, height)),
                }
            }
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Panel<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<Drag>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(None::<Drag>)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let available = limits.max();
        let area = safe_area(available);
        let width = self
            .placement
            .size
            .map_or(self.bounds.width, |size| size.width)
            .clamp(self.bounds.minimum.width.min(area.width), area.width);
        let minimum = self.bounds.minimum.height.min(area.height);
        let height = self
            .placement
            .size
            .map(|size| size.height)
            .or(self.bounds.height)
            .map(|height| height.clamp(minimum, area.height));
        let limits = layout::Limits::new(
            Size::new(width, height.unwrap_or(minimum)),
            Size::new(width, height.unwrap_or(area.height)),
        );
        let node = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &limits);
        let size = node.size();
        let origin = self.placement.origin.unwrap_or_else(|| {
            self.bounds
                .initial_origin(Rectangle::with_size(available), size)
        });
        layout::Node::with_children(
            available,
            vec![node.move_to(fit_origin(origin, size, area))],
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(
            &mut tree.children[0],
            layout.children().next().unwrap(),
            renderer,
            operation,
        );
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
        let child = layout.children().next().unwrap();
        let panel = child.bounds();
        let local = Rectangle::new(
            Point::ORIGIN + (panel.position() - layout.position()),
            panel.size(),
        );
        if let Some((handle, delta)) = self.bounds.keyboard_drag(event) {
            use iced::advanced::widget::operation::{self, Outcome, focusable};
            let mut focused = focusable::find_focused();
            self.operate(
                tree,
                layout,
                renderer,
                &mut operation::black_box(&mut focused),
            );
            if matches!(focused.finish(),Outcome::Some(id) if id==iced::widget::Id::new(self.bounds.title_id()))
            {
                let change = Drag {
                    handle,
                    pointer: Point::ORIGIN,
                    panel: local,
                };
                let placement = change.placement(
                    Point::ORIGIN + delta,
                    safe_area(layout.bounds().size()),
                    self.bounds,
                    self.placement,
                );
                if placement != self.placement {
                    shell.publish((self.on_change)(placement));
                }
                shell.capture_event();
                return;
            }
        }
        let drag = tree.state.downcast_mut::<Option<Drag>>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pointer) = cursor.position().filter(|point| viewport.contains(*point))
                    && let Some(handle) = self.bounds.handle(panel, pointer)
                {
                    *drag = Some(Drag {
                        handle,
                        pointer,
                        panel: local,
                    });
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(drag) = drag {
                    let placement = drag.placement(
                        *position,
                        safe_area(layout.bounds().size()),
                        self.bounds,
                        self.placement,
                    );
                    if placement != self.placement {
                        shell.publish((self.on_change)(placement));
                    }
                    shell.capture_event();
                    return;
                }
            }
            Event::Mouse(
                mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft,
            )
            | Event::Window(window::Event::Unfocused) => {
                if drag.take().is_some() {
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            child,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
        ) && cursor.is_over(panel)
        {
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
        let child = layout.children().next().unwrap();
        let active = tree
            .state
            .downcast_ref::<Option<Drag>>()
            .as_ref()
            .map(|drag| drag.handle);
        let handle = active.or_else(|| self.bounds.handle(child.bounds(), cursor.position()?));
        match handle {
            Some(Handle::Title) if active.is_some() => mouse::Interaction::Grabbing,
            Some(Handle::Title) => mouse::Interaction::Grab,
            Some(Handle::Corner) if self.bounds.right_anchored() => {
                mouse::Interaction::ResizingDiagonallyUp
            }
            Some(Handle::Corner) => mouse::Interaction::ResizingDiagonallyDown,
            None => self.content.as_widget().mouse_interaction(
                &tree.children[0],
                child,
                cursor,
                viewport,
                renderer,
            ),
        }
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
        use iced::advanced::Renderer as _;
        let child = layout.children().next().unwrap();
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            child,
            cursor,
            viewport,
        );
        let panel = child.bounds();
        let grip = self.bounds.grip(panel);
        if !viewport.intersects(&grip) || grip.width < GRIP || grip.height < GRIP {
            return;
        }
        let color = theme::MUTED.resolve(theme);
        for offset in [5., 8., 11.] {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x: if self.bounds.right_anchored() {
                            grip.x + offset
                        } else {
                            grip.x + GRIP - offset - 2.
                        },
                        y: grip.y + GRIP - offset - 2.,
                        width: 2.,
                        height: 2.,
                    },
                    ..Default::default()
                },
                color,
            );
        }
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
            layout.children().next().unwrap(),
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
mod tests;
