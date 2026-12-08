use super::*;

#[test]
fn php_files_share_the_language_package_mark() {
    for name in [
        "index.php",
        ".section.php",
        "article.PHP",
        "page.pHtMl",
        "resources/views/home.blade.php",
    ] {
        assert_eq!(kind(FilePath::new(name)).theme_key(), "file-php", "{name}");
    }
    assert_eq!(extension_kind("php").theme_key(), "file-php");
    assert_eq!(
        kind(FilePath::new("index.php.txt")).theme_key(),
        "file-text"
    );
}

#[test]
fn nest_file_symbols_recognize_roles_and_test_variants() {
    for (role, mark) in [
        ("controller", "C"),
        ("service", "S"),
        ("module", "M"),
        ("filter", "F"),
        ("guard", "G"),
        ("interceptor", "I"),
        ("middleware", "W"),
        ("pipe", "P"),
        ("gateway", "B"),
        ("resolver", "R"),
    ] {
        assert!(
            nest_kind(FilePath::new(&format!("items.{role}.ts"))) == Some(Kind::Nest(mark, false))
        );
        assert!(
            nest_kind(FilePath::new(&format!("items.{role}.spec.TS")))
                == Some(Kind::Nest(mark, true))
        );
    }
    assert!(nest_kind(FilePath::new("nest-cli.json")) == Some(Kind::Nest("N", false)));
    assert!(nest_kind(FilePath::new("items.service.ts.bak")).is_none());
    assert!(nest_kind(FilePath::new("custom.spec.ts")).is_none());
}
