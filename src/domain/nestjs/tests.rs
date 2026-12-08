use super::{Flag, parse_flags};

#[test]
fn accepts_typed_flags_and_project_arguments() {
    let (options, project) =
        parse_flags("--dry-run --flat --no-flat --no-spec --skip-import --project=api").unwrap();
    assert_eq!(project.as_deref(), Some("api"));
    assert_eq!(
        options.arguments().collect::<Vec<_>>(),
        ["--dry-run", "--no-flat", "--no-spec", "--skip-import"]
    );
    assert_eq!(
        parse_flags("-d -p 'api-v2'").unwrap().1.as_deref(),
        Some("api-v2")
    );
    let (custom, _) = parse_flags("--collection @scope/nest --spec-file-suffix=unit").unwrap();
    assert_eq!(
        custom.arguments().collect::<Vec<_>>(),
        ["--collection", "@scope/nest", "--spec-file-suffix", "unit"]
    );
    for invalid in [
        "--unknown",
        "--project",
        "--project --spec",
        "--flat=true",
        "&& run",
        "'",
        "--collection 'custom; command'",
        "--prefix '@app/$value'",
    ] {
        assert!(parse_flags(invalid).is_none(), "{invalid}");
    }
}

#[test]
fn accepts_nest_twelve_flags_without_altering_older_default_arguments() {
    let (resource, _) =
        parse_flags("--dry-run --type=rest --crud false --format --no-interactive").unwrap();
    assert_eq!(
        resource.arguments().collect::<Vec<_>>(),
        [
            "--dry-run",
            "--format",
            "--no-interactive",
            "--no-crud",
            "--type",
            "rest"
        ]
    );
    let (library, _) = parse_flags("--prefix @company --no-interactive").unwrap();
    assert_eq!(
        library.arguments().collect::<Vec<_>>(),
        ["--no-interactive", "--prefix", "@company"]
    );
    assert!(parse_flags("--crud sometimes").is_none());
    assert_eq!(parse_flags("").unwrap().0.arguments().count(), 0);
}

#[test]
fn completes_the_last_flag_and_preserves_earlier_arguments() {
    let input = "--project api --NO-";
    assert_eq!(
        Flag::suggestions(input, true).collect::<Vec<_>>(),
        [Flag::NoFlat, Flag::NoSpec]
    );
    assert_eq!(Flag::NoSpec.complete(input), "--project api --no-spec ");
    assert_eq!(Flag::suggestions("--pr", false).count(), 0);
    assert_eq!(Flag::suggestions("--project api ", true).count(), 0);
}
