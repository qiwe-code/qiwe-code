use super::*;
#[test]
fn regex_respects_case_and_rejects_invalid_patterns() {
    let mut f = State::default();
    f.flags.insert(Flag::Regex);
    f.compile("^fix");
    assert!(f.regex.as_ref().unwrap().is_match("Fix"));
    f.flags.insert(Flag::Case);
    f.compile("^fix");
    assert!(!f.regex.as_ref().unwrap().is_match("Fix"));
    f.compile("[");
    assert!(f.regex.is_none());
}
