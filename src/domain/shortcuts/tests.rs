use super::*;

#[test]
fn assignments_reject_effective_defaults_and_keep_previous_binding() {
    let mut shortcuts = Shortcuts::default();
    let original = shortcuts.binding(Command::GoToLine);
    assert_eq!(
        shortcuts.assign(Command::GoToLine, shortcuts.binding(Command::Copy)),
        Err(Rejection::Conflict)
    );
    assert_eq!(shortcuts.binding(Command::GoToLine), original);
    let mut custom = original;
    custom.key = "K".into();
    shortcuts.assign(Command::GoToLine, custom.clone()).unwrap();
    assert_eq!(
        shortcuts.assign(Command::CloseTab, custom.clone()),
        Err(Rejection::Conflict)
    );
    assert_eq!(shortcuts.assign(Command::GoToLine, custom), Ok(()));
}

#[test]
fn assignments_survive_serialization_and_allow_distinct_modifiers() {
    let mut shortcuts = Shortcuts::default();
    let mut custom = Command::Copy.default_binding();
    custom.alt = true;
    shortcuts.assign(Command::GoToLine, custom.clone()).unwrap();
    let mut restored: Shortcuts =
        serde_json::from_str(&serde_json::to_string(&shortcuts).unwrap()).unwrap();
    restored.normalize();
    assert_eq!(restored.binding(Command::GoToLine), custom);
    assert_eq!(
        restored.binding(Command::Copy),
        Command::Copy.default_binding()
    );
}

#[test]
fn invalid_bindings_and_native_menu_conflicts_are_rejected() {
    let mut shortcuts = Shortcuts::default();
    for key in ["a", "Escape", "F0", "F13", "F01", "Control", ""] {
        let mut binding = Command::Copy.default_binding();
        binding.key = key.into();
        assert_eq!(
            shortcuts.assign(Command::Copy, binding),
            Err(Rejection::Invalid)
        );
    }
    let mut binding = Command::Copy.default_binding();
    binding.key = "Comma".into();
    assert_eq!(
        shortcuts.assign(Command::Copy, binding),
        Err(Rejection::Conflict)
    );
    let mut binding = Command::Copy.default_binding();
    binding.control = false;
    binding.super_key = false;
    assert_eq!(
        shortcuts.assign(Command::Copy, binding),
        Err(Rejection::Invalid)
    );
    if cfg!(target_os = "macos") {
        let mut binding = Command::Copy.default_binding();
        binding.key = "Q".into();
        assert_eq!(
            shortcuts.assign(Command::Copy, binding),
            Err(Rejection::Conflict)
        );
    }
}

#[test]
fn built_in_editing_and_window_keys_reject_new_bindings_but_keep_existing_settings() {
    let mut protected = vec![];
    for (key, shift) in [("X", false), ("V", false), ("Z", false), ("Z", true)] {
        protected.push(Binding {
            key: key.into(),
            shift,
            ..Command::Copy.default_binding()
        });
    }
    let close = Binding {
        key: "F4".into(),
        control: false,
        super_key: false,
        alt: true,
        shift: false,
    };
    assert_eq!(close.built_in(), !cfg!(target_os = "macos"));
    if !cfg!(target_os = "macos") {
        protected.push(close);
    }
    for binding in protected {
        let mut shortcuts = Shortcuts::default();
        assert_eq!(
            shortcuts.assign(Command::GoToLine, binding.clone()),
            Err(Rejection::Conflict)
        );
        assert_eq!(
            shortcuts.binding(Command::GoToLine),
            Command::GoToLine.default_binding()
        );
        let saved = Shortcuts(BTreeMap::from([(Command::GoToLine, binding.clone())]));
        let mut loaded: Shortcuts =
            serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        loaded.normalize();
        assert_eq!(loaded.binding(Command::GoToLine), binding);
    }
    for command in Command::ALL {
        assert!(!command.default_binding().built_in(), "{command:?}");
    }
}

#[test]
fn loading_conflicts_restores_unique_effective_bindings() {
    let mut shortcuts = Shortcuts(BTreeMap::from([
        (Command::GoToLine, Command::Copy.default_binding()),
        (Command::CloseTab, Command::GoToLine.default_binding()),
    ]));
    shortcuts.normalize();
    for command in Command::ALL {
        for other in Command::ALL {
            if command != other {
                assert_ne!(shortcuts.binding(command), shortcuts.binding(other));
            }
        }
    }
    let workspace: crate::domain::workspace::Workspace = serde_json::from_str("{}").unwrap();
    assert_eq!(
        workspace.preferences.shortcuts.binding(Command::Copy),
        Command::Copy.default_binding()
    );
}

#[test]
fn go_to_file_defaults_follow_jetbrains_platform_keys() {
    let binding = Command::GoToFile.default_binding();
    assert_eq!(
        binding.key,
        if cfg!(target_os = "macos") { "O" } else { "N" }
    );
    assert!(binding.shift);
    assert!(!binding.alt);
    assert_eq!(binding.super_key, cfg!(target_os = "macos"));
    assert_eq!(binding.control, !cfg!(target_os = "macos"));
    assert_eq!(Shortcuts::default().binding(Command::GoToFile), binding);
}

#[test]
fn deployment_defaults_use_shift_and_preserve_custom_assignments() {
    let mut shortcuts = Shortcuts::default();
    for (command, key) in [
        (Command::DeploymentCompare, "C"),
        (Command::DeploymentUpload, "A"),
    ] {
        let binding = shortcuts.binding(command);
        assert_eq!(binding.key, key);
        assert!(binding.shift);
        assert!(!binding.alt);
        assert_eq!(binding.super_key, cfg!(target_os = "macos"));
        assert_eq!(binding.control, !cfg!(target_os = "macos"));
    }
    let mut custom = Command::DeploymentUpload.default_binding();
    custom.key = "U".into();
    shortcuts
        .assign(Command::DeploymentUpload, custom.clone())
        .unwrap();
    let mut restored: Shortcuts =
        serde_json::from_str(&serde_json::to_string(&shortcuts).unwrap()).unwrap();
    restored.normalize();
    assert_eq!(restored.binding(Command::DeploymentUpload), custom);
}

#[test]
fn legacy_search_override_survives_new_project_shortcut_conflict() {
    let custom = Command::FindInFiles.default_binding();
    let mut shortcuts = Shortcuts(BTreeMap::from([(Command::Search, custom.clone())]));
    shortcuts.normalize();
    assert_eq!(shortcuts.binding(Command::Search), custom);
    assert!(shortcuts.conflict(Command::FindInFiles));
    let restored: Shortcuts =
        serde_json::from_str(&serde_json::to_string(&shortcuts).unwrap()).unwrap();
    assert!(restored.conflict(Command::FindInFiles));
}

#[test]
fn window_zoom_shortcuts_cannot_be_assigned_to_editor_commands() {
    let mut shortcuts = Shortcuts::default();
    for key in ["0", "Equal", "Minus", "NumpadAdd", "NumpadSubtract"] {
        let mut binding = Command::Copy.default_binding();
        binding.key = key.to_owned();
        assert!(binding.reserved());
        assert!(shortcuts.assign(Command::Copy, binding).is_err());
    }
}

#[test]
fn restoring_defaults_never_displaces_a_user_assignment() {
    let mut shortcuts = Shortcuts::default();
    let default = Command::Terminal.default_binding();
    let mut custom = default.clone();
    custom.key = "F8".into();
    shortcuts.assign(Command::Terminal, custom.clone()).unwrap();
    shortcuts.assign(Command::Git, default.clone()).unwrap();
    assert_eq!(
        shortcuts.assign(Command::Terminal, default.clone()),
        Err(Rejection::Conflict)
    );
    assert_eq!(shortcuts.binding(Command::Terminal), custom);
    shortcuts
        .assign(Command::Git, Command::Git.default_binding())
        .unwrap();
    shortcuts.assign(Command::Terminal, default).unwrap();
    assert!(shortcuts.0.is_empty());
}

#[test]
fn existing_bindings_override_new_search_defaults_across_reloads() {
    for command in [
        Command::NextMatch,
        Command::PreviousMatch,
        Command::ReplaceInFile,
    ] {
        let custom = command.default_binding();
        assert!(custom.valid() && !custom.reserved());
        let mut shortcuts = Shortcuts(BTreeMap::from([(Command::Search, custom.clone())]));
        shortcuts.normalize();
        let restored: Shortcuts =
            serde_json::from_str(&serde_json::to_string(&shortcuts).unwrap()).unwrap();
        assert_eq!(restored.binding(Command::Search), custom);
        assert!(restored.conflict(command));
    }
}
