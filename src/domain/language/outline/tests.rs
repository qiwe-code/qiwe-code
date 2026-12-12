use super::*;

#[test]
fn every_builtin_format_has_an_outline() {
    let mut seen = std::collections::HashSet::new();
    for (name, source, expected) in [
        ("a.rs", "pub struct User { name: String }", "User"),
        ("a.go", "package main\nfunc run() {}", "run"),
        (
            "a.php",
            "<?php class Demo { public function test() {} }",
            "test",
        ),
        ("a.ts", "interface A { key: number }", "key"),
        ("a.js", "class A { test() {} }", "test"),
        ("a.jsx", "const View = () => <App/>", "App"),
        ("a.tsx", "function View(){return <App/>}", "View"),
        ("a.py", "class User:\n    def run(self): pass", "User"),
        ("a.sh", "start() { echo hi; }", "start"),
        ("a.md", "# Intro", "Intro"),
        ("a.json", r#"{"data":1}"#, "data"),
        (".eslintrc", "{ // config\n \"test\":true}", "test"),
        ("a.yml", "group:\n  test: true", "test"),
        ("a.toml", "[package]\nname='app'", "package"),
        (".env", "KEY=value", "KEY"),
        ("a.html", "<main><header>Title</header></main>", "header"),
        ("a.css", ".app { color: red; }", ".app"),
    ] {
        let path = Path::new(name);
        seen.insert(Language::for_path(path).unwrap_or_else(|| panic!("{name}")));
        let items = parse(path, source);
        assert!(
            items.iter().any(|i| i.name == expected),
            "{name}: {items:?}"
        );
    }
    assert_eq!(seen.len(), 17);
}

#[test]
fn headings_ignore_code_and_keep_their_hierarchy() {
    let items = parse(
        Path::new("README.md"),
        "Title\n===\n## Данные\n~~~js\n# hidden\n~~~\n#### API\n## Next",
    );
    assert_eq!(
        items
            .iter()
            .map(|i| (i.name.as_str(), i.depth, i.position.line))
            .collect::<Vec<_>>(),
        [
            ("Title", 0, 0),
            ("Данные", 1, 2),
            ("API", 2, 6),
            ("Next", 1, 7)
        ]
    );
}

#[test]
fn tsx_groups_properties_and_components_with_utf16_columns() {
    let items = parse(
        Path::new("view.tsx"),
        "const metadata={title:'🌍',robots:true};\nexport function LoginPage(){return <Login/>}",
    );
    assert_eq!(
        items
            .iter()
            .map(|i| (i.name.as_str(), i.depth))
            .collect::<Vec<_>>(),
        [
            ("metadata", 0),
            ("title", 1),
            ("robots", 1),
            ("LoginPage", 0),
            ("Login", 1)
        ]
    );
    assert_eq!(
        items[2].position.character,
        "const metadata={title:'🌍',".encode_utf16().count() as u32
    );
}
