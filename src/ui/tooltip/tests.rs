use super::*;
use crate::ui::theme::iced;
use iced::{
    Event, Point, Rectangle, Renderer, Size, Vector,
    advanced::{Layout, Shell, layout, mouse, widget::Tree},
    widget::{button, container, text},
};
use iced_test::core::{clipboard, renderer::Headless};

fn hint_bounds(
    renderer: &Renderer,
    position: Position,
    origin: Point,
) -> (Rectangle, Rectangle, Point) {
    let viewport = Rectangle::with_size(Size::new(480., 320.));
    let mut element: Element<'_, ()> = view(
        button("Project").on_press(()).width(100).height(40),
        text("/projects/company/backend").size(12),
        position,
    )
    .into();
    let mut tree = Tree::new(&element);
    let node = element
        .as_widget_mut()
        .layout(
            &mut tree,
            renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        )
        .move_to(origin);
    let control = node.bounds();
    let pointer = control.center();
    let cursor = mouse::Cursor::Available(pointer);
    let mut messages = Vec::new();
    element.as_widget_mut().update(
        &mut tree,
        &Event::Mouse(mouse::Event::CursorMoved { position: pointer }),
        Layout::new(&node),
        cursor,
        renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &viewport,
    );
    let hint = element
        .as_widget_mut()
        .overlay(
            &mut tree,
            Layout::new(&node),
            renderer,
            &viewport,
            Vector::ZERO,
        )
        .expect("hover opens a hint")
        .as_overlay_mut()
        .layout(renderer, viewport.size())
        .children()[0]
        .bounds();
    for event in [
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ] {
        element.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(event),
            Layout::new(&node),
            cursor,
            renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &viewport,
        );
    }
    assert_eq!(messages, vec![()], "hover must preserve button actions");
    (control, hint, pointer)
}

#[tokio::test]
async fn keyboard_hints_follow_focus_without_overriding_pointer_delay_or_showing_twice() {
    use iced::{advanced::widget::operation, widget::tooltip::FocusGroup};
    use std::time::Duration;
    let renderer = Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    let viewport = Rectangle::with_size(Size::new(480., 320.));
    let group = FocusGroup::default();
    let mut buttons = [("first", 20., 0), ("second", 100., 60)].map(|(id, y, delay)| {
        let control = crate::ui::focus::setting(id, button(id).width(80).height(40), ());
        let mut element: Element<'_, ()> = view(control, text(id), Position::Right)
            .show_on_focus(&group)
            .delay(Duration::from_secs(delay))
            .into();
        let mut tree = Tree::new(&element);
        let layout = element
            .as_widget_mut()
            .layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, viewport.size()),
            )
            .move_to(Point::new(20., y));
        (element, tree, layout)
    });
    let mut hints = |focus: Option<&'static str>, event: Event, cursor| {
        for (element, tree, node) in &mut buttons {
            let widget = element.as_widget_mut();
            let layout = Layout::new(node);
            if let Some(id) = focus {
                widget.operate(
                    tree,
                    layout,
                    &renderer,
                    &mut operation::focusable::focus(id.into()),
                );
            }
            widget.update(
                tree,
                &event,
                layout,
                cursor,
                &renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut Vec::new()),
                &viewport,
            );
        }
        buttons.each_mut().map(|(element, tree, node)| {
            element
                .as_widget_mut()
                .overlay(tree, Layout::new(node), &renderer, &viewport, Vector::ZERO)
                .is_some()
        })
    };
    let redraw = || {
        Event::Window(iced::window::Event::RedrawRequested(
            iced::time::Instant::now(),
        ))
    };
    let pointer = mouse::Cursor::Available(Point::new(40., 40.));
    let away = mouse::Cursor::Unavailable;
    assert_eq!(hints(None, redraw(), pointer), [true, false]);
    assert_eq!(hints(Some("second"), redraw(), pointer), [false, true]);
    assert_eq!(hints(Some("first"), redraw(), away), [true, false]);
    assert_eq!(hints(Some("menu"), redraw(), away), [false, false]);
    assert_eq!(hints(Some("second"), redraw(), away), [false, true]);
    assert_eq!(
        hints(None, Event::Window(iced::window::Event::Unfocused), away),
        [false, false]
    );
    let over_second = mouse::Cursor::Available(Point::new(40., 120.));
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    assert_eq!(hints(None, press, over_second), [false, false]);
    assert_eq!(hints(None, redraw(), over_second), [false, false]);
}

#[tokio::test]
async fn hover_hints_keep_a_visible_gap_in_every_direction() {
    let renderer = Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    for position in [
        Position::Top,
        Position::Bottom,
        Position::Left,
        Position::Right,
        Position::FollowCursor,
    ] {
        let (control, hint, pointer) = hint_bounds(&renderer, position, Point::new(190., 140.));
        let gap = match position {
            Position::Top => control.y - hint.y - hint.height,
            Position::Bottom => hint.y - control.y - control.height,
            Position::Left => control.x - hint.x - hint.width,
            Position::Right => hint.x - control.x - control.width,
            Position::FollowCursor => pointer.y - hint.y - hint.height,
        };
        assert!((gap - 8.).abs() < 0.1, "{position:?}: gap={gap}");
    }
}

#[tokio::test]
async fn hover_hints_remain_inside_the_window_at_its_edges() {
    let renderer = Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    for (position, origin) in [
        (Position::Top, Point::ORIGIN),
        (Position::Left, Point::ORIGIN),
        (Position::Bottom, Point::new(380., 280.)),
        (Position::Right, Point::new(380., 280.)),
        (Position::FollowCursor, Point::ORIGIN),
    ] {
        let (_, hint, _) = hint_bounds(&renderer, position, origin);
        assert!(hint.x >= 0. && hint.y >= 0., "{position:?}: {hint:?}");
        assert!(hint.x + hint.width <= 480. && hint.y + hint.height <= 320.);
    }
}

#[test]
fn tooltip_snapshot() {
    let Some(output) = crate::infrastructure::paths::render_dir().map(std::path::PathBuf::from)
    else {
        return;
    };
    let element: Element<'_, ()> = container(view(
        button(text("iwe").size(16))
            .width(220)
            .height(48)
            .style(super::super::theme::action(true))
            .on_press(()),
        text("/Users/v_adamets/projects/iwe").size(12),
        Position::Right,
    ))
    .padding(60)
    .into();
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (620., 180.), element);
    ui.point_at((100., 80.));
    ui.simulate([Event::Mouse(mouse::Event::CursorMoved {
        position: Point::new(100., 80.),
    })]);
    for (theme, name) in [(iced::Theme::Dark, "dark"), (iced::Theme::Light, "light")] {
        ui.snapshot(&theme)
            .unwrap()
            .matches_image(output.join(format!("tooltip-gap-{name}")))
            .unwrap();
    }
}

#[tokio::test]
async fn rebuilt_toolbar_repositions_the_keyboard_hint_once_for_the_same_focus() {
    use iced::{advanced::widget::operation, widget::tooltip::FocusGroup};
    let renderer = Renderer::new(iced::Font::DEFAULT, 16.into(), Some("tiny-skia"))
        .await
        .unwrap();
    let viewport = Rectangle::with_size(Size::new(480., 320.));
    let mut tree = Tree::empty();
    for first in [true, false] {
        let control = crate::ui::focus::setting("tool", button("Tool").width(80).height(40), ());
        let mut element: Element<'_, ()> = view(control, text("Open"), Position::Right)
            .show_on_focus(&FocusGroup::default())
            .into();
        tree.diff(&element);
        let widget = element.as_widget_mut();
        let node = widget.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        );
        let layout = Layout::new(&node);
        if first {
            widget.operate(
                &mut tree,
                layout,
                &renderer,
                &mut operation::focusable::focus("tool".into()),
            );
        }
        for expect_layout in [true, false] {
            let mut messages = Vec::new();
            let mut shell = Shell::new(&mut messages);
            widget.update(
                &mut tree,
                &Event::Window(iced::window::Event::RedrawRequested(
                    iced::time::Instant::now(),
                )),
                layout,
                mouse::Cursor::Unavailable,
                &renderer,
                &mut clipboard::Null,
                &mut shell,
                &viewport,
            );
            assert_eq!(shell.is_layout_invalid(), expect_layout);
            assert!(
                widget
                    .overlay(&mut tree, layout, &renderer, &viewport, Vector::ZERO)
                    .is_some()
            );
        }
    }
}
