use super::*;
use crate::i18n::{I18n, Language};
use std::rc::Rc;

#[test]
fn camera_header_keeps_long_titles_and_actions_on_opposite_sides() {
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let mut app = App::new(Rc::new(I18n::new(language)));
        app.workspace.create_space(
            "A long workspace title that reaches the camera".into(),
            vec![Path::new("project-with-a-long-title").to_owned()],
        );
        for scale in [0.75, 1., 2.] {
            let view =
                workspace_header(&app, 640., Some([918. / scale, 918. / scale, 38. / scale]));
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                (2056. / scale, 100.),
                view,
            );
            let title = ui
                .find(iced::widget::Id::new("camera-header-title"))
                .unwrap()
                .visible_bounds()
                .unwrap();
            assert!(title.x + title.width <= 918. / scale);
            for id in ["window-header-action", "nav-settings"] {
                let bounds = ui
                    .find(iced::widget::Id::new(id))
                    .unwrap()
                    .visible_bounds()
                    .unwrap();
                assert!(bounds.x >= 1138. / scale && bounds.x + bounds.width <= 2056. / scale);
            }
            ui.click(iced::widget::Id::new("nav-settings")).unwrap();
            assert!(
                ui.into_messages()
                    .any(|message| matches!(message, Message::Navigate(Navigation::Settings)))
            );
        }
    }
}
