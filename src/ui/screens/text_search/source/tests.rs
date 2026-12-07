use super::*;
use crate::{domain::text_search, ui::theme::syntax};

#[test]
fn rust_result_keeps_syntax_and_marks_the_selected_unicode_match() {
    let source = "    let word = \"кот кот\";";
    let pattern = text_search::compile("кот", &text_search::Options::default()).unwrap();
    let found = text_search::matches(source, &pattern, 20);
    let snippet = Snippet::for_match(Path::new("source.rs"), &found[1]);
    let visible: String = snippet
        .colors
        .iter()
        .map(|(part, _)| part.as_str())
        .collect();
    assert_eq!(visible, source.trim_start());
    assert!(
        snippet
            .colors
            .iter()
            .any(|(text, tone)| text == "let" && *tone != syntax::TEXT)
    );
    assert_eq!(snippet.matches.len(), 1);
    assert_eq!(&visible[snippet.matches[0].clone()], "кот");
    assert_eq!(
        snippet.matches[0].end,
        visible.rfind("кот").unwrap() + "кот".len()
    );
}

#[test]
fn long_line_excerpt_starts_near_the_actual_match() {
    let source = format!("{}needle", "ж".repeat(1200));
    let pattern = text_search::compile("needle", &text_search::Options::default()).unwrap();
    let found = text_search::matches(&source, &pattern, 20);
    let snippet = Snippet::for_match(Path::new("unknown.no-grammar"), &found[0]);
    let visible: String = snippet
        .colors
        .iter()
        .map(|(part, _)| part.as_str())
        .collect();
    assert!(visible.starts_with("… "));
    assert_eq!(&visible[snippet.matches[0].clone()], "needle");
    assert!(snippet.colors.iter().all(|(_, tone)| *tone == syntax::TEXT));
}

#[test]
fn preview_keeps_line_numbers_out_of_source_highlights() {
    let mut excerpt = Excerpt::new(40);
    excerpt.push("let value = 42;");
    excerpt.push("    // comment");
    let pattern = text_search::compile("42", &text_search::Options::default()).unwrap();
    let preview = Preview::new(PathBuf::from("source.rs"), 41, excerpt, &pattern);
    assert_eq!((preview.first_line, preview.line_count), (41, 2));
    let value: String = preview
        .code
        .colors
        .iter()
        .map(|(part, _)| part.as_str())
        .collect();
    assert_eq!(value, "let value = 42;\n    // comment");
    assert_eq!(preview.code.matches.len(), 1);
    assert_eq!(&value[preview.code.matches[0].clone()], "42");
    assert!(
        preview
            .code
            .colors
            .iter()
            .any(|(_, tone)| *tone != syntax::TEXT)
    );
}
