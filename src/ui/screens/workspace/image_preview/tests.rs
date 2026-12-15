use super::iced::{Vector, event::Status, widget::Id};
use super::*;
use iced_test::{Simulator, selector::Target};

fn screen(handle: &image::Handle, zoom: i8) -> Simulator<'_, Message, iced::Theme> {
    let content = focus::panels(view(7, handle, zoom), &Default::default());
    Simulator::with_size(iced::Settings::default(), (352., 272.), content)
}

#[test]
fn image_preview_fits_without_upscaling_and_scrolls_both_axes_after_zoom() {
    let small = image::Handle::from_rgba(16, 8, vec![255; 16 * 8 * 4]);
    let large = image::Handle::from_rgba(640, 480, vec![255; 640 * 480 * 4]);
    for (handle, zoom, expected) in [
        (&small, 0, Size::new(16., 8.)),
        (&small, 1, Size::new(20., 10.)),
        (&large, 0, Size::new(320., 240.)),
    ] {
        let mut ui = screen(handle, zoom);
        let bounds = ui.find(Id::new("image-content")).unwrap().bounds();
        assert_eq!(bounds.size(), expected);
        assert_eq!(bounds.center(), iced::Point::new(176., 136.));
    }
    let mut ui = screen(&large, 2);
    assert_eq!(ui.tap_key(Named::F6), Status::Captured);
    for key in [Named::ArrowRight, Named::ArrowDown] {
        assert_eq!(ui.tap_key(key), Status::Captured);
    }
    let offset = |ui: &mut Simulator<'_, Message, iced::Theme>| {
        let Target::Scrollable { translation, .. } = ui.find(Id::from(image_scroll_id(7))).unwrap()
        else {
            panic!("expected a scrollable image");
        };
        translation
    };
    let moved = offset(&mut ui);
    assert!(moved.x > 0. && moved.y > 0.);
    ui.tap_key(Named::End);
    assert!(offset(&mut ui).y > moved.y);
    ui.tap_key(Named::Home);
    ui.tap_key(Named::ArrowLeft);
    assert_eq!(offset(&mut ui), Vector::ZERO);
}

#[test]
fn image_preview_only_handles_local_zoom_keys_when_focused() {
    let image = image::Handle::from_rgba(1, 1, vec![255; 4]);
    let mut ui = screen(&image, 0);
    ui.typewrite("+");
    ui.tap_key(Named::F6);
    ui.typewrite("+-0");
    ui.tap_key(Named::Backspace);
    ui.simulate([iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character("=".into()),
        modified_key: Key::Character("=".into()),
        physical_key: Physical::Code(Code::Equal),
        modifiers: Modifiers::COMMAND,
        location: keyboard::Location::Standard,
        repeat: false,
        text: None,
    })]);
    let changes: Vec<_> = ui
        .into_messages()
        .map(|msg| {
            let Message::ZoomImage(7, zoom) = msg else {
                panic!("unexpected message")
            };
            zoom
        })
        .collect();
    assert_eq!(
        changes,
        [
            ImageZoom::In,
            ImageZoom::Out,
            ImageZoom::Reset,
            ImageZoom::Reset
        ]
    );
}
