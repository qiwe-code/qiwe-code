use super::*;

fn versions() -> [String; 3] {
    [
        "const имя = 1;\nkeep\na\n",
        "let имя = 1;\nkeep\nb\n",
        "const имя = 2;\nkeep\nc\n",
    ]
    .map(String::from)
}

#[test]
fn resolves_only_independent_edits_and_keeps_manual_work() {
    let unresolved = "<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> topic\n";
    let text = format!(
        "manual\n<<<<<<< HEAD\nlet имя = 1;\n=======\nconst имя = 2;\n>>>>>>> topic\nkeep\n{unresolved}tail"
    );
    let result = resolve(&text, &versions()).unwrap();
    assert_eq!(
        result,
        format!("manual\nlet имя = 2;\nkeep\n{unresolved}tail")
    );
    assert!(resolve(&result, &versions()).is_none());
}

#[test]
fn checks_all_three_inputs_and_preserves_crlf() {
    let text = "<<<<<<< HEAD\r\nlet имя = 1;\r\n||||||| parent\r\nconst имя = 1;\r\n=======\r\nconst имя = 2;\r\n>>>>>>> topic\r\n";
    assert_eq!(resolve(text, &versions()).unwrap(), "let имя = 2;\r\n");
    for old in [
        "const имя = 1;",
        "let имя = 1;",
        "const имя = 2;",
        "=======",
    ] {
        assert!(resolve(&text.replace(old, "manual"), &versions()).is_none());
    }
}

#[test]
fn rejects_ambiguous_edits() {
    assert!(merge_line("count", "counts", "discount").is_none());
    assert!(merge_line("f()", "f(x)", "f(y)").is_none());
    let duplicated = versions().map(|s| s.repeat(2));
    assert!(
        resolve(
            "<<<<<<< HEAD\nlet имя = 1;\n=======\nconst имя = 2;\n>>>>>>> topic\n",
            &duplicated
        )
        .is_none()
    );
}

#[test]
fn combines_adjacent_lines_without_adding_a_final_newline() {
    let stages = ["x\ny", "X\ny", "x\nY"].map(String::from);
    let text = "<<<<<<< HEAD\nX\ny\n=======\nx\nY\n>>>>>>> topic\n";
    assert_eq!(resolve(text, &stages).unwrap(), "X\nY");
    let mut mixed = stages;
    mixed[2].push('\n');
    assert!(resolve(text, &mixed).is_none());
}
