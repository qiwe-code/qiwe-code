use self::iced::widget::{Id, container, space, stack};
use super::*;

#[derive(Debug, Clone, PartialEq)]
enum Message {
    Place(Placement),
    Outside,
}

fn view(anchor: Anchor, placement: Placement) -> Element<'static, Message> {
    let outside = iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
        .on_press(Message::Outside);
    stack![
        outside,
        panel(
            container(space().height(100.))
                .id("floating-test")
                .width(Length::Fill)
                .into(),
            placement,
            Bounds {
                width: 200.,
                height: None,
                minimum: Size::new(150., 80.),
                anchor,
            },
            Message::Place,
        ),
    ]
    .into()
}

fn drag(ui: &mut iced_test::Simulator<'_, Message, Theme>, start: Point, end: Point) {
    ui.point_at(start);
    ui.simulate([Event::Mouse(mouse::Event::ButtonPressed(
        mouse::Button::Left,
    ))]);
    ui.point_at(end);
    ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: end }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
    ]);
}

#[test]
fn drag_clamps_the_surface_to_its_workspace() {
    let anchor = Anchor::Center { top: 48. };
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (500., 350.),
        view(anchor, Placement::default()),
    );
    drag(&mut ui, Point::new(167., 60.), Point::new(-100., 500.));
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::Place(Placement {
            origin: Some(Point::new(12., 238.)),
            size: None,
        })],
    );
}

#[test]
fn resizing_the_right_aligned_surface_keeps_its_right_edge() {
    let anchor = Anchor::Right { top: 48. };
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (500., 350.),
        view(anchor, Placement::default()),
    );
    drag(&mut ui, Point::new(293., 142.), Point::new(203., 192.));
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::Place(Placement {
            origin: Some(Point::new(198., 48.)),
            size: Some(Size::new(290., 150.)),
        })],
    );
}

#[test]
fn reduced_workspace_keeps_a_manually_placed_surface_visible() {
    let placement = Placement {
        origin: Some(Point::new(800., 650.)),
        size: Some(Size::new(400., 300.)),
    };
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (220., 170.),
        view(Anchor::Center { top: 48. }, placement),
    );
    let bounds = ui
        .find(Id::from("floating-test"))
        .unwrap()
        .visible_bounds()
        .unwrap();
    assert_eq!(
        bounds,
        Rectangle::new(Point::new(12., 12.), Size::new(196., 146.))
    );
}

#[test]
fn clicking_the_surface_does_not_trigger_the_backdrop() {
    let mut ui = iced_test::Simulator::with_size(
        iced::Settings::default(),
        (500., 350.),
        view(Anchor::Center { top: 48. }, Placement::default()),
    );
    for p in [Point::new(200., 115.), Point::new(25., 250.)] {
        ui.point_at(p);
        ui.simulate([
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
    }
    assert_eq!(
        ui.into_messages().collect::<Vec<_>>(),
        vec![Message::Outside]
    );
}
