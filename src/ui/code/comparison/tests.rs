use super::*;

fn compare(before: &str, after: &str) -> Document {
    Document::from_source(
        Source {
            text: after.into(),
            previous: Some(before.into()),
            ..Source::default()
        },
        "py",
    )
}

#[test]
fn aligned_rows_preserve_both_sources_and_original_line_numbers() {
    let before = "keep\nold_a = 1\nold_b = 2\nsame\nremove\nend\n";
    let after = "insert\nkeep\nnew_a = 3\nsame\nend\nextra\n";
    let document = compare(before, after);
    let comparison = document.comparison.as_ref().unwrap();
    for (side, source) in [(Side::Before, before), (Side::After, after)] {
        let cells: Vec<_> = comparison
            .rows
            .iter()
            .filter_map(|row| row.cells[side.index()].as_ref())
            .collect();
        assert_eq!(
            cells.iter().map(|cell| cell.number).collect::<Vec<_>>(),
            (1..=source.lines().count()).collect::<Vec<_>>()
        );
        let actual: Vec<String> = cells
            .iter()
            .map(|cell| {
                document.lines[cell.index]
                    .iter()
                    .map(|(text, _)| text.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(actual, source.lines().collect::<Vec<_>>());
    }
    assert!(comparison.rows.iter().any(|row| row.cells[0].is_none()));
    assert!(comparison.rows.iter().any(|row| row.cells[1].is_none()));
    assert!(
        comparison
            .hunks
            .iter()
            .all(|hunk| hunk.start < hunk.end() && hunk.end() <= comparison.rows.len())
    );
}

#[test]
fn replacement_highlights_both_sides_and_unicode_words_without_splitting_characters() {
    let document = compare(
        "value = 'привет мир' + old_count\n",
        "value = 'пока мир' + new_count\n",
    );
    let comparison = document.comparison.as_ref().unwrap();
    let row = &comparison.rows[0];
    assert_eq!(row.change, Some(LineChange::Modified));
    for (side, expected) in [(Side::Before, "привет"), (Side::After, "пока")] {
        let cell = row.cells[side.index()].as_ref().unwrap();
        let text: String = document.lines[cell.index]
            .iter()
            .map(|(text, _)| text.as_str())
            .collect();
        let emphasized: String = cell
            .emphasis
            .iter()
            .map(|range| &text[range.clone()])
            .collect();
        assert!(emphasized.contains(expected));
        assert!(!emphasized.contains("value"));
    }
}

#[test]
fn added_deleted_and_empty_files_keep_the_missing_side_empty() {
    for (before, after, empty) in [("", "new\n", Side::Before), ("old\n", "", Side::After)] {
        let document = compare(before, after);
        let comparison = document.comparison.unwrap();
        assert!(
            comparison
                .rows
                .iter()
                .all(|row| row.cells[empty.index()].is_none())
        );
        assert_eq!(comparison.hunks[0].lengths[empty.index()], 0);
    }
    let document = Document::from_source(
        Source {
            text: "removed\n".into(),
            deleted: true,
            ..Source::default()
        },
        "txt",
    );
    let comparison = document.comparison.unwrap();
    assert!(comparison.rows[0].cells[0].is_some());
    assert!(comparison.rows[0].cells[1].is_none());
}

#[test]
fn unavailable_or_identical_baselines_do_not_offer_comparison() {
    for source in [
        Source {
            text: "text".into(),
            ..Source::default()
        },
        Source {
            text: "text".into(),
            previous: Some("text".into()),
            ..Source::default()
        },
        Source {
            text: "text".into(),
            previous: Some("old".into()),
            comparison_failed: true,
            ..Source::default()
        },
    ] {
        assert!(Document::from_source(source, "txt").comparison.is_none());
    }
}

#[test]
fn very_long_changed_lines_use_line_highlighting_without_word_work() {
    let before = "x".repeat(9000);
    let after = "y".repeat(9000);
    assert!(
        emphasis(
            &before,
            &after,
            Instant::now() + Duration::from_secs(1),
            Highlight::Words
        )
        .iter()
        .all(Vec::is_empty)
    );
}

#[test]
fn unified_rows_keep_both_line_numbers_and_share_word_highlights() {
    let document = compare(
        "start\nold value\nshared\nremoved\nend\n",
        "insert\nstart\nnew value\nshared\nend\n",
    );
    let comparison = document.comparison.as_ref().unwrap();
    let rows: Vec<_> = (0..document.lines.len())
        .map(|index| comparison.unified_line(index).unwrap())
        .collect();
    assert_eq!(
        rows.iter().map(|row| row.numbers).collect::<Vec<_>>(),
        vec![
            [None, Some(1)],
            [Some(1), Some(2)],
            [Some(2), None],
            [None, Some(3)],
            [Some(3), Some(4)],
            [Some(4), None],
            [Some(5), Some(5)],
        ]
    );
    assert_eq!(
        rows.iter().map(|row| row.change).collect::<Vec<_>>(),
        vec![
            Some(LineChange::Added),
            None,
            Some(LineChange::Modified),
            Some(LineChange::Added),
            None,
            Some(LineChange::Removed),
            None,
        ]
    );
    for (index, expected) in [(2, "old"), (3, "new")] {
        let text: String = document.lines[index]
            .iter()
            .map(|(text, _)| text.as_str())
            .collect();
        let highlighted: String = rows[index]
            .emphasis
            .iter()
            .map(|range| &text[range.clone()])
            .collect();
        assert_eq!(highlighted, expected);
    }
    assert!(comparison.unified_line(document.lines.len()).is_none());
}

fn configured(before: &str, after: &str, spaces: SpacePolicy, highlight: Highlight) -> Document {
    Document::new(after.into(), "txt").compare_with(
        Source {
            text: after.into(),
            previous: Some(before.into()),
            ..Default::default()
        },
        "txt",
        true,
        Options { spaces, highlight },
    )
}

#[test]
fn diff_toolbar_filters_preserve_original_lines_and_numbers() {
    let before = "  let x = 1;  \nhello world\nend\n";
    let after = "let x = 1;\nhelloworld\n\nend\n";
    let counts = [
        SpacePolicy::Exact,
        SpacePolicy::Trim,
        SpacePolicy::Ignore,
        SpacePolicy::IgnoreBlank,
    ]
    .map(|spaces| {
        let doc = configured(before, after, spaces, Highlight::Words);
        let c = doc.comparison.as_ref().unwrap();
        assert_eq!(c.before_text.as_str(), before);
        assert_eq!(doc.text, after);
        if spaces != SpacePolicy::Exact {
            assert_eq!(c.originals[&0].source.as_ref(), "  let x = 1;  ");
        }
        assert_eq!(c.after_line_at(c.rows.len() - 1), 3);
        c.rows.iter().filter(|row| row.change.is_some()).count()
    });
    assert_eq!(counts, [3, 2, 1, 0]);
    let doc = configured(
        "keep\nend\n",
        "keep\n\nadded\nend\n",
        SpacePolicy::IgnoreBlank,
        Highlight::Words,
    );
    let c = doc.comparison.unwrap();
    assert_eq!(c.hunks.len(), 1);
    assert_eq!(c.hunks[0].source_lines(Side::After), 2..3);
}
#[test]
fn diff_toolbar_emphasis_and_split_navigation_follow_the_selected_mode() {
    for mode in [
        Highlight::Words,
        Highlight::Characters,
        Highlight::Lines,
        Highlight::Split,
        Highlight::Off,
    ] {
        let doc = configured("alpha\nhello\n", "alpHa\nworld\n", SpacePolicy::Exact, mode);
        let c = doc.comparison.unwrap();
        let first = c.rows[0].cells[1].as_ref().unwrap();
        assert_eq!(c.hunks.len(), if mode == Highlight::Split { 2 } else { 1 });
        assert_eq!(
            c.unified_line(first.index).unwrap().change.is_none(),
            mode == Highlight::Off
        );
        match mode {
            Highlight::Words | Highlight::Split => {
                assert_eq!(first.emphasis.first(), Some(&(0..5)))
            }
            Highlight::Characters => assert_eq!(first.emphasis.first(), Some(&(3..4))),
            _ => assert!(first.emphasis.is_empty()),
        }
    }
}
