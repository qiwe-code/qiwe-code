use super::*;
use crate::infrastructure::language_server::dependencies;
use std::fs;

fn write(root: &Path, path: &str, contents: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

async fn load(root: &Path, file: &Path) -> dependencies::Model {
    let model = dependencies::read(root, file, &[], None, &BTreeMap::new(), &[])
        .await
        .unwrap()
        .expect("a supported project");
    assert!(model.reader.is_none());
    assert!(!model.graph.manages_dependencies);
    model
}

fn dependency<'a>(graph: &'a Graph, member: &str, name: &str) -> (&'a Package, &'a Edge) {
    let project = graph
        .members
        .iter()
        .map(|id| &graph.packages[id])
        .find(|p| p.name == member)
        .expect("workspace member");
    let edge = project
        .dependencies
        .iter()
        .find(|edge| graph.packages[&edge.package].name == name)
        .expect("declared dependency");
    (&graph.packages[&edge.package], edge)
}

#[tokio::test]
async fn projects_load_before_a_source_file_opens_for_every_builtin_ecosystem() {
    let fixture = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(fixture.path()).unwrap();
    for (folder, manifest, source, member, name, resolved) in [
        (
            "rust",
            "Cargo.toml",
            "[package]\nname='sample-rust'\n[dependencies]\nserde='1'\n",
            "sample-rust",
            "serde",
            "1.0.228",
        ),
        (
            "go",
            "go.mod",
            "module example.test/go\nrequire (\n example.test/lib v1.1.0\n)\n",
            "example.test/go",
            "example.test/lib",
            "v1.1.0",
        ),
        (
            "php",
            "composer.json",
            r#"{"name":"example/test","require":{"example/lib":"^1.1"}}"#,
            "example/test",
            "example/lib",
            "1.1.2",
        ),
        (
            "node",
            "package.json",
            r#"{"name":"sample-web","dependencies":{"react":"^19.0.0"}}"#,
            "sample-web",
            "react",
            "19.1.0",
        ),
        (
            "python",
            "pyproject.toml",
            "[project]\nname='sample-python'\ndependencies=['Some_Package[extra]>=2; python_version > \"3.9\"']\n",
            "sample-python",
            "some-package",
            "2.1.0",
        ),
    ] {
        let project = root.join(folder);
        write(&project, manifest, source);
        match folder {
            "rust" => write(
                &project,
                "Cargo.lock",
                "[[package]]\nname='serde'\nversion='1.0.228'\n",
            ),
            "php" => write(
                &project,
                "composer.lock",
                r#"{"packages":[{"name":"example/lib","version":"1.1.2"}]}"#,
            ),
            "node" => write(
                &project,
                "package-lock.json",
                r#"{"packages":{"node_modules/react":{"version":"19.1.0"}}}"#,
            ),
            "python" => write(
                &project,
                "uv.lock",
                "[[package]]\nname='some-package'\nversion='2.1.0'\n",
            ),
            _ => {}
        }
        let model = load(&project, &project).await;
        let (package, edge) = dependency(&model.graph, member, name);
        assert_eq!(package.version, resolved, "{folder}");
        assert!(edge.declared());
        assert!(edge.requirement.is_some());
    }
}

#[tokio::test]
async fn source_language_routes_a_mixed_repository_to_its_own_manifest() {
    let fixture = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(fixture.path()).unwrap();
    write(
        &root,
        "package.json",
        r#"{"name":"website","dependencies":{"react":"^19"}}"#,
    );
    write(
        &root,
        "services/site/package.json",
        r#"{"name":"nested-web","dependencies":{"svelte":"^5"}}"#,
    );
    write(
        &root,
        "services/requirements.txt",
        "-r requirements/base.txt\n# comments\n",
    );
    write(&root, "services/requirements/base.txt", "django==5.2.1\n");
    for (file, member, package) in [
        ("services/site/admin.py", "services", "django"),
        ("services/site/client.js", "nested-web", "svelte"),
        ("services/site/component.tsx", "nested-web", "svelte"),
    ] {
        let model = load(&root, &root.join(file)).await;
        let _ = dependency(&model.graph, member, package);
    }
    let empty = root.join("notes");
    fs::create_dir(&empty).unwrap();
    assert!(
        dependencies::read(&empty, &empty, &[], None, &BTreeMap::new(), &[])
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn virtual_workspaces_link_declared_modules_and_nested_roots() {
    let fixture = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(fixture.path()).unwrap();
    write(
        &root,
        "repo/Cargo.toml",
        "[workspace]\nmembers=['crates/*']\n[workspace.dependencies]\nserde='1'\n",
    );
    write(
        &root,
        "repo/crates/tool/Cargo.toml",
        "[package]\nname='tool'\n[dependencies]\nserde.workspace=true\n",
    );
    write(
        &root,
        "repo/Cargo.lock",
        "[[package]]\nname='serde'\nversion='1.0.228'\n",
    );
    let cargo = load(&root, &root).await;
    assert_eq!(cargo.graph.members.len(), 1);
    let (package, edge) = dependency(&cargo.graph, "tool", "serde");
    assert_eq!(package.version, "1.0.228");
    assert_eq!(edge.requirement.as_deref(), Some("1"));
    assert!(
        cargo
            .graph
            .member_for(&root.join("repo/crates/tool/src/lib.rs"))
            .is_some()
    );

    write(
        &root,
        "services/go.work",
        "go 1.24\nuse (\n ./one\n ./two\n)\n",
    );
    write(
        &root,
        "services/one/go.mod",
        "module example.test/one\nrequire example.test/lib v1.0.0\n",
    );
    write(
        &root,
        "services/two/go.mod",
        "module example.test/two\nrequire example.test/lib v2.0.0\n",
    );
    let services = root.join("services");
    let go = load(&services, &services).await;
    assert_eq!(go.graph.members.len(), 2);
    assert_eq!(
        dependency(&go.graph, "example.test/two", "example.test/lib")
            .0
            .version,
        "v2.0.0"
    );
}

#[tokio::test]
async fn pnpm_workspaces_respect_exclusions_without_a_language_adapter() {
    let fixture = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(fixture.path()).unwrap();
    write(
        &root,
        "package.json",
        r#"{"name":"workspace","private":true}"#,
    );
    write(
        &root,
        "pnpm-workspace.yaml",
        "packages:\n  - 'apps/*'\n  - '!apps/excluded'\n",
    );
    write(
        &root,
        "apps/first/package.json",
        r#"{"name":"first","dependencies":{"react":"^19"}}"#,
    );
    write(
        &root,
        "apps/excluded/package.json",
        r#"{"name":"excluded","dependencies":{"svelte":"^5"}}"#,
    );
    let model = load(&root, &root).await;
    assert!(
        model
            .graph
            .packages
            .values()
            .all(|package| package.name != "excluded")
    );
    assert_eq!(
        dependency(&model.graph, "first", "react")
            .1
            .requirement
            .as_deref(),
        Some("^19")
    );
}
