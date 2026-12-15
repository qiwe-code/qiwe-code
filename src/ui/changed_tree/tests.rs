use super::*;
use crate::i18n::Language;
use crate::ui::theme::iced;
use iced::widget::{container, scrollable};

#[derive(Clone, Debug, PartialEq)]
enum Message {
    Open(usize),
    Toggle(String),
}

#[test]
fn active_file_highlight_changes_when_the_active_file_changes() {
    let output = tempfile::tempdir().unwrap();
    let i18n = I18n::new(Language::English);
    let render = |selected| {
        let entries = ["first.rs", "second.rs"]
            .into_iter()
            .enumerate()
            .map(|(index, path)| Entry {
                original: None,
                inclusion: None,
                flat: false,
                path: path.into(),
                status: FileStatus::Modified,
                selected: Some(index) == selected,
                open: Message::Open(index),
            })
            .collect();
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (320., 120.),
            view(
                entries,
                &BTreeSet::new(),
                &i18n,
                Message::Toggle,
                536.,
                0,
                None,
            ),
        );
        ui.snapshot(&iced::Theme::Dark).unwrap()
    };
    let baseline = output.path().join("selected-first");
    assert!(render(Some(0)).matches_hash(&baseline).unwrap());
    assert!(!render(Some(1)).matches_hash(&baseline).unwrap());
    assert!(!render(None).matches_hash(&baseline).unwrap());
    assert!(render(Some(0)).matches_hash(&baseline).unwrap());
}

#[test]
fn compact_folders_show_localized_counts_and_open_the_correct_file_without_badges() {
    for (language, suffix) in [
        (Language::English, "en"),
        (Language::Russian, "ru"),
        (Language::Spanish, "es"),
    ] {
        let i18n = I18n::new(language);
        let entries = || {
            [
                ("tests/unit/apps/api/views/created.py", FileStatus::Added),
                ("tests/unit/apps/api/views/updated.py", FileStatus::Renamed),
                ("services/bank_accounts.py", FileStatus::Added),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (path, status))| Entry {
                original: (index == 1).then(|| "tests/unit/apps/api/views/old.py".into()),
                inclusion: None,
                flat: false,
                path: path.into(),
                status,
                selected: index == 1,
                open: Message::Open(index),
            })
            .collect()
        };
        let content = || {
            container(
                scrollable(view(
                    entries(),
                    &BTreeSet::new(),
                    &i18n,
                    Message::Toggle,
                    536.,
                    0,
                    None,
                ))
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default(),
                }),
            )
            .padding(12)
            .width(560)
            .height(300)
            .style(theme::surface)
        };
        let mut ui =
            iced_test::Simulator::with_size(iced::Settings::default(), (560., 300.), content());
        assert!(ui.find("tests/unit/apps/api/views").is_ok());
        assert!(
            ui.find("updated.py")
                .unwrap()
                .visible_bounds()
                .unwrap()
                .width
                > 0.
        );
        for badge in ["A", "M", "U"] {
            assert!(ui.find(badge).is_err());
        }
        let mut args = FluentArgs::new();
        args.set("path", "old.py");
        assert!(
            ui.find(i18n.format(Key::FileRenamedFrom, &args).as_str())
                .is_ok()
        );
        args.set("count", 2);
        assert!(ui.find(i18n.format(Key::FileCount, &args).as_str()).is_ok());
        if let Some(output) =
            crate::infrastructure::paths::render_dir().map(std::path::PathBuf::from)
        {
            ui.snapshot(&iced::Theme::Dark)
                .unwrap()
                .matches_image(output.join(format!("changed-tree-{suffix}")))
                .unwrap();
        }
        let file = ui.find("updated.py").unwrap().visible_bounds().unwrap();
        ui.point_at((540., file.center_y()));
        ui.simulate(iced_test::simulator::click());
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::Open(1)]);
        let collapsed = BTreeSet::from(["tests/unit/apps/api/views".into()]);
        let mut ui = iced_test::Simulator::with_size(
            iced::Settings::default(),
            (560., 300.),
            view(entries(), &collapsed, &i18n, Message::Toggle, 536., 0, None),
        );
        assert!(ui.find("updated.py").is_err());
        ui.click("tests/unit/apps/api/views").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Message::Toggle("tests/unit/apps/api/views".into())]
        );
    }
}

#[test]
fn wide_tree_reserves_scrollbar_space_below_the_last_file() {
    let i18n = I18n::new(Language::English);
    for (width, overflows) in [(80., true), (500., false)] {
        let entries = ["first.rs", "second-file-with-long-name.rs"]
            .into_iter()
            .enumerate()
            .map(|(index, path)| Entry {
                original: None,
                inclusion: None,
                flat: false,
                path: path.into(),
                status: FileStatus::Added,
                selected: false,
                open: Message::Open(index),
            })
            .collect();
        let tree = container(view(
            entries,
            &BTreeSet::new(),
            &i18n,
            Message::Toggle,
            width,
            0,
            None,
        ))
        .id("files");
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (600., 200.), tree);
        let bounds = ui
            .find(iced::widget::Id::new("files"))
            .unwrap()
            .visible_bounds()
            .unwrap();
        let last = ui
            .find("second-file-with-long-name.rs")
            .unwrap()
            .visible_bounds()
            .unwrap();
        let gap = bounds.y + bounds.height - last.y - last.height;
        assert_eq!(bounds.width > width, overflows);
        assert_eq!(gap >= 10., overflows);
    }
}

#[test]
fn commit_files_prioritize_vertical_scrolling_until_a_deliberate_pan() {
    use iced::{Event, keyboard, mouse};
    let i18n = I18n::new(Language::English);
    let entries = (0..30)
        .map(|index| Entry {
            path: format!("a-long-file-name-that-needs-horizontal-scrolling-{index}.rs"),
            original: None,
            status: FileStatus::Added,
            selected: false,
            open: scrollable::AbsoluteOffset::default(),
            inclusion: None,
            flat: false,
        })
        .collect();
    let tree = view(
        entries,
        &BTreeSet::new(),
        &i18n,
        |_| scrollable::AbsoluteOffset::default(),
        120.,
        0,
        None,
    );
    let files = scrollable(tree)
        .direction(scrollable::Direction::Both {
            vertical: Default::default(),
            horizontal: Default::default(),
        })
        .on_scroll(|v| v.absolute_offset())
        .width(120)
        .height(100);
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (120., 100.), files);
    ui.point_at((40., 40.));
    let pixels = |x, y| {
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x, y },
        })
    };
    ui.simulate([
        pixels(-12., -10.),
        pixels(-3., 0.),
        pixels(-2., 0.),
        pixels(-1., -10.),
        Event::Keyboard(keyboard::Event::ModifiersChanged(
            keyboard::Modifiers::SHIFT,
        )),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0., y: -1. },
        }),
    ]);
    let offsets: Vec<_> = ui
        .into_messages()
        .map(|offset| (offset.x, offset.y))
        .collect();
    assert_eq!(offsets, [(0., 10.), (5., 10.), (5., 20.), (65., 20.)]);
}

#[test]
fn nested_lists_route_alternating_gestures_to_the_matching_axis() {
    use iced::{Event, mouse};
    let strip: iced::widget::Scrollable<'_, scrollable::AbsoluteOffset> =
        scrollable(space().width(600).height(60))
            .direction(scrollable::Direction::Horizontal(Default::default()))
            .width(120)
            .height(60)
            .on_scroll(|v| v.absolute_offset());
    let list = scrollable(iced::widget::column![strip, space().height(600)])
        .width(120)
        .height(100)
        .on_scroll(|v| v.absolute_offset());
    let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), (120., 100.), list);
    ui.point_at((40., 20.));
    let pixels = |x, y| {
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x, y },
        })
    };
    ui.simulate([pixels(-4., -10.), pixels(-15., -1.), pixels(-3., -10.)]);
    let offsets: Vec<_> = ui
        .into_messages()
        .map(|offset| (offset.x, offset.y))
        .collect();
    assert_eq!(offsets, [(0., 10.), (15., 0.), (0., 20.)]);
}
