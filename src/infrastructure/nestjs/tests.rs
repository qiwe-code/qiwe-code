use super::*;
use crate::domain::nestjs::Options;
use std::fs;

#[test]
fn detects_the_selected_monorepo_member_and_preserves_nested_placement() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let nested = root.join("apps/api/src/billing");
    fs::create_dir_all(&nested).unwrap();
    fs::write(
        root.join(CONFIG),
        r#"{"sourceRoot":"apps/admin/src","projects":{"admin":{"sourceRoot":"apps/admin/src"},"api":{"sourceRoot":"apps/api/src"}}}"#,
    )
    .unwrap();
    let workspace = Workspace::discover(&root, &nested).unwrap();
    assert_eq!(workspace.default_project(), Some("api"));
    assert_eq!(
        workspace.destination(Schematic::Controller, Some("api")),
        nested
    );
    assert_eq!(
        workspace.destination(Schematic::Service, Some("admin")),
        root.join("apps/admin/src")
    );
    assert_eq!(workspace.destination(Schematic::Library, Some("api")), root);
}

#[test]
fn constructs_a_direct_command_to_the_installed_cli_with_separate_arguments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let project = root.join("workspace");
    let cli = root.join("node_modules/@nestjs/cli");
    let runtime = root.join("runtime");
    for directory in [&project, &cli, &runtime] {
        fs::create_dir_all(directory).unwrap();
    }
    fs::write(project.join(CONFIG), "{}").unwrap();
    fs::write(
        cli.join("package.json"),
        r#"{"name":"@nestjs/cli","bin":{"nest":"nest.js"}}"#,
    )
    .unwrap();
    fs::write(cli.join("nest.js"), "").unwrap();
    let node = runtime.join(if cfg!(windows) { "node.exe" } else { "node" });
    fs::write(&node, "").unwrap();
    let workspace = Workspace::discover(&root, &project).unwrap();
    let command = workspace
        .command_with_search(
            &root,
            Schematic::Controller,
            "billing/invoices".into(),
            Some("api"),
            &Options {
                dry_run: true,
                flat: Some(false),
                spec: Some(false),
                skip_import: true,
                ..Options::default()
            },
            &[runtime],
        )
        .unwrap();
    assert_eq!(command.directory, project);
    assert_eq!(command.program, node);
    assert_eq!(
        Path::new(&command.arguments[0]),
        dunce::simplified(&cli.join("nest.js"))
    );
    assert_eq!(
        &command.arguments[1..],
        [
            "generate",
            "controller",
            "billing/invoices",
            "--project",
            "api",
            "--dry-run",
            "--no-flat",
            "--no-spec",
            "--skip-import",
        ]
    );
    assert_eq!(
        workspace.command(
            &root,
            Schematic::Service,
            "../outside",
            None,
            &Options::default()
        ),
        Err(Error::Name),
    );
}

#[test]
fn rejects_generation_roots_outside_the_workspace() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join(CONFIG), r#"{"sourceRoot":"../other"}"#).unwrap();
    assert!(matches!(
        Workspace::discover(temp.path(), temp.path()),
        Err(Error::Configuration)
    ));
    assert!(!valid_name("billing//invoice"));
    assert!(!valid_name("--project=other"));
    assert!(!valid_name("billing/../invoice"));
}

#[test]
fn finds_the_module_under_the_selected_project_and_respects_flat_and_skip_import() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let source = root.join("apps/api/src");
    let area = source.join("billing");
    let nested = area.join("invoices/payment-service");
    fs::create_dir_all(&nested).unwrap();
    fs::write(
        root.join(CONFIG),
        r#"{"sourceRoot":"apps/api/src","projects":{"api":{"sourceRoot":"apps/api/src"}}}"#,
    )
    .unwrap();
    let outer_module = area.join("billing.module.ts");
    let inner_module = nested.join("payment.module.ts");
    for module in [&outer_module, &inner_module] {
        fs::write(module, "").unwrap();
    }
    let workspace = Workspace::discover(&root, &area).unwrap();
    let find = |options: &Options| {
        workspace
            .module_search_start(
                Schematic::Service,
                "invoices/PaymentService",
                Some("api"),
                options,
            )
            .map(|start| closest_module(&root, &start))
    };
    assert_eq!(
        find(&Options::default()),
        Some(ModuleTarget::Found(inner_module))
    );
    let flat = Options {
        flat: Some(true),
        ..Options::default()
    };
    assert_eq!(find(&flat), Some(ModuleTarget::Found(outer_module)));
    let skip = Options {
        skip_import: true,
        ..Options::default()
    };
    assert_eq!(find(&skip), None);
    fs::write(area.join("another.module.ts"), "").unwrap();
    assert_eq!(find(&flat), Some(ModuleTarget::Ambiguous));
    assert_eq!(
        closest_module(&root, &root.join("other")),
        ModuleTarget::Missing
    );
}
