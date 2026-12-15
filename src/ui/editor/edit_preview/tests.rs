use super::*;

#[test]
fn pages_preserve_each_changed_byte_across_unicode_boundaries_and_crlf() {
    let inserted = format!("{}\r\n{}", "🚀".repeat(180), "é".repeat(280));
    let source = format!("unrelated\r\ncall({inserted});\r\nother");
    let start = source.find("🚀").unwrap();
    let change = start..start + inserted.len();
    let mut joined = String::new();
    for page in 0..change.len().div_ceil(PAGE_BYTES) {
        let part = excerpt(&source, &change, page);
        joined.push_str(&part.text[part.changed]);
        assert!(!part.text.contains("unrelated"));
        assert!(!part.text.contains("other"));
    }
    assert_eq!(joined, inserted);
    let point = excerpt(&source, &(start..start), 0);
    assert!(point.changed.is_empty());
    assert!(point.text.starts_with("call("));
}

#[test]
fn keyboard_review_reaches_long_lists_changes_pages_and_cancel_before_apply() {
    use super::iced::keyboard::key::Named::*;
    use crate::{
        app::editor::Event::Menu,
        i18n::{I18n, Language},
        infrastructure::editor::workspace_edits::Change,
    };
    use std::rc::Rc;
    let before = Arc::new("x".repeat(605));
    let plan = Arc::new(Plan {
        root: "project".into(),
        relocation: None,
        files: (0..40)
            .map(|n| FileEdit {
                path: format!("project/file{n}.rs").into(),
                before: before.clone(),
                saved: before.clone(),
                after: Arc::new("y".repeat(605)),
                created: false,
                changes: vec![
                    Change {
                        before: 0..600,
                        after: 0..600,
                    },
                    Change {
                        before: 600..605,
                        after: 600..605,
                    },
                ],
            })
            .collect(),
    });
    for language in [Language::English, Language::Russian, Language::Spanish] {
        let app = App::new(Rc::new(I18n::new(language)));
        let view = overlay(
            &app,
            iced::widget::space().into(),
            &plan,
            "Review".into(),
            Key::EditorRenameLocal,
            message(Event::ApplyRename),
            message(Event::RenameCancel),
        );
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (840., 480.), view);
        for key in [
            Tab, End, Enter, F6, PageDown, Tab, ArrowRight, Tab, ArrowRight, F6, Enter, Tab, Enter,
        ] {
            ui.tap_key(key);
        }
        let actions = ui
            .into_messages()
            .filter_map(|msg| match msg {
                Message::Editor(Menu(event)) => Some(event),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(
            matches!(
                actions.as_slice(),
                [
                    Event::Review(_, 39, 0, 0),
                    Event::Review(_, 0, 1, 0),
                    Event::Review(_, 0, 0, 1),
                    Event::RenameCancel,
                    Event::ApplyRename
                ]
            ),
            "{:?}",
            actions
                .iter()
                .map(|event| match event {
                    Event::Review(_, i, j, k) => format!("{i}/{j}/{k}"),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
        );
    }
}
