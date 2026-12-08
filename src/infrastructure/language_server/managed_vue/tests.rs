use super::*;

#[test]
fn publish_replaces_a_partial_installation_and_reuses_a_complete_one() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let runtime = [root.to_owned()];
    fs::write(root.join(NODE), "").unwrap();
    let destination = root.join("installed");
    fs::create_dir(&destination).unwrap();
    let stage = root.join("stage");
    let package = stage.join("node_modules").join(PACKAGE);
    fs::create_dir_all(&package).unwrap();
    fs::write(package.join("server.js"), "").unwrap();
    let metadata = serde_json::json!({
        "name": PACKAGE, "version": VERSION.to_string(), "bin": {(PROGRAM): "server.js"}
    });
    fs::write(package.join("package.json"), metadata.to_string()).unwrap();
    assert!(!usable(&destination, &runtime));
    publish(&stage, &destination, &runtime).unwrap();
    assert!(usable(&destination, &runtime));
    assert!(!stage.exists());

    fs::create_dir(&stage).unwrap();
    publish(&stage, &destination, &runtime).unwrap();
    assert!(stage.is_dir());
    assert!(usable(&destination, &runtime));
}

#[test]
fn runtime_finds_the_npm_script_next_to_the_node_executable() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let search = [root.to_owned()];
    let node = root.join(NODE);
    fs::write(&node, "").unwrap();
    assert!(runtime(&search).is_none());

    let npm = root.join("node_modules/npm/bin/npm-cli.js");
    fs::create_dir_all(npm.parent().unwrap()).unwrap();
    fs::write(&npm, "").unwrap();
    assert_eq!(runtime(&search), Some((node, npm)));
}
