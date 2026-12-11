use super::*;

fn git_command(root: &Path, arguments: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .args(arguments)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn repository() -> (tempfile::TempDir, PathBuf) {
    let temporary = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(temporary.path()).unwrap();
    git_command(&root, &["init", "-q"]);
    git_command(&root, &["config", "user.name", "Test"]);
    git_command(&root, &["config", "user.email", "test@example.invalid"]);
    git_command(&root, &["config", "commit.gpgSign", "false"]);
    (temporary, root)
}

#[tokio::test]
async fn stages_only_one_change_and_keeps_other_index_changes() {
    let (_temp, root) = repository();
    let relative = "unicode café source.txt";
    let before = "first\nseparator A\nsecond\nseparator B\nthird\n";
    let path = root.join(relative);
    std::fs::write(&path, before).unwrap();
    git_command(&root, &["add", "--", relative]);
    git_command(&root, &["commit", "-qm", "Add file"]);
    let first = "already staged\nextra inserted line\nseparator A\nsecond\nseparator B\nthird\n";
    std::fs::write(&path, first).unwrap();
    git_command(&root, &["add", "--", relative]);
    let working =
        "already staged\nextra inserted line\nseparator A\nselected\nseparator B\nstill unstaged\n";
    std::fs::write(&path, working).unwrap();
    stage_change(StageChange {
        directory: root.clone(),
        path: path.clone(),
        before: Arc::new(before.into()),
        working: Some(working.into()),
        old: 2..3,
        new: 3..4,
    })
    .await
    .unwrap();
    assert_eq!(
        git_command(&root, &["show", &format!(":{relative}")]),
        first.replace("second", "selected")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), working);
    let result = stage_change(StageChange {
        directory: root.clone(),
        path,
        before: Arc::new(before.into()),
        working: Some(working.into()),
        old: 2..3,
        new: 3..4,
    })
    .await;
    assert!(
        result.is_err(),
        "an overlapping staged change cannot be replaced"
    );
}

#[tokio::test]
async fn stage_handles_untracked_files_and_deletion_without_rewriting_the_worktree() {
    let (_temp, root) = repository();
    let relative = "new.txt";
    let path = root.join(relative);
    let before = "first\nsecond without newline";
    std::fs::write(&path, before).unwrap();
    stage_change(StageChange {
        directory: root.clone(),
        path: path.clone(),
        before: Arc::new(String::new()),
        working: Some(before.into()),
        old: 0..0,
        new: 0..2,
    })
    .await
    .unwrap();
    assert_eq!(git_command(&root, &["show", ":new.txt"]), before);
    git_command(&root, &["commit", "-qm", "Add file"]);
    std::fs::remove_file(&path).unwrap();
    stage_change(StageChange {
        directory: root.clone(),
        path: path.clone(),
        before: Arc::new(before.into()),
        working: None,
        old: 0..2,
        new: 0..0,
    })
    .await
    .unwrap();
    assert_eq!(
        git_command(&root, &["diff", "--cached", "--name-status"]),
        "D\tnew.txt\n"
    );
    assert!(!path.exists());
}
