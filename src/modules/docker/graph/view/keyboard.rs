//! Follow the stable inventory lanes even after manual layout changes.
use super::{Event, Interaction, Node, Project, Rectangle, Size, Vector, iced};
use iced::keyboard::{self, Key, Modifiers, key::Named};

pub(super) fn command(
    project: &Project,
    busy: bool,
    size: Size,
    event: &keyboard::Event,
) -> Option<Event> {
    let keyboard::Event::KeyPressed {
        key: Key::Named(key),
        modifiers,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    let camera = &project.viewport;
    let nodes = &project.data.nodes;
    let bounds = Rectangle::with_size(size);
    let selected = camera.selected.as_ref().and_then(|id| {
        nodes
            .binary_search_by(|node| node.id.cmp(id))
            .ok()
            .map(|i| &nodes[i])
    });
    let delta = match key {
        Named::ArrowLeft => Vector::new(-16., 0.),
        Named::ArrowRight => Vector::new(16., 0.),
        Named::ArrowUp => Vector::new(0., -16.),
        Named::ArrowDown => Vector::new(0., 16.),
        _ => Vector::ZERO,
    };
    if !modifiers.is_empty() {
        if delta == Vector::ZERO {
            return None;
        }
        return match *modifiers {
            Modifiers::SHIFT => Some(Event::Diagram(Interaction::Pan(delta * 2.))),
            Modifiers::ALT => Some(Event::Diagram(Interaction::Move(
                selected?.id.clone(),
                delta * (1. / camera.scale(bounds)),
            ))),
            _ => None,
        };
    }
    let interaction = match key {
        Named::Enter if !busy && !repeat => return Some(Event::OpenNode(selected?.id.clone())),
        Named::Backspace if !repeat => Interaction::Reset,
        Named::PageUp | Named::PageDown => {
            let anchor = selected
                .map(|node| camera.rect(node, bounds).center())
                .filter(|point| bounds.contains(*point))
                .unwrap_or_else(|| bounds.center());
            Interaction::Zoom(if *key == Named::PageUp { 1.25 } else { 0.8 }, anchor)
        }
        Named::Home
        | Named::End
        | Named::ArrowLeft
        | Named::ArrowRight
        | Named::ArrowUp
        | Named::ArrowDown => {
            let node = target(nodes, selected, *key)?;
            let rect = camera.rect(node, bounds);
            let reveal = |start: f32, length: f32, extent: f32| {
                if length + 16. > extent {
                    (extent - length) * 0.5 - start
                } else {
                    start.clamp(8., extent - length - 8.) - start
                }
            };
            Interaction::Navigate(
                node.id.clone(),
                Vector::new(
                    reveal(rect.x, rect.width, size.width),
                    reveal(rect.y, rect.height, size.height),
                ),
            )
        }
        _ => return None,
    };
    Some(Event::Diagram(interaction))
}

fn target<'a>(nodes: &'a [Node], selected: Option<&'a Node>, key: Named) -> Option<&'a Node> {
    let position = |node: &Node| (node.id.lane(), node.slot);
    let first = || nodes.iter().min_by_key(|node| position(node));
    let last = || nodes.iter().max_by_key(|node| position(node));
    let Some(current) = selected else {
        return if matches!(key, Named::End | Named::ArrowUp | Named::ArrowLeft) {
            last()
        } else {
            first()
        };
    };
    let (lane, slot) = position(current);
    match key {
        Named::Home => first(),
        Named::End => last(),
        Named::ArrowUp => nodes
            .iter()
            .filter(|node| position(node) < (lane, slot))
            .max_by_key(|node| position(node)),
        Named::ArrowDown => nodes
            .iter()
            .filter(|node| position(node) > (lane, slot))
            .min_by_key(|node| position(node)),
        Named::ArrowLeft | Named::ArrowRight => nodes
            .iter()
            .filter(|node| {
                if key == Named::ArrowLeft {
                    node.id.lane() < lane
                } else {
                    node.id.lane() > lane
                }
            })
            .min_by_key(|node| {
                (
                    node.id.lane().abs_diff(lane),
                    node.slot.abs_diff(slot),
                    node.slot,
                )
            }),
        _ => None,
    }
    .or(Some(current))
}
