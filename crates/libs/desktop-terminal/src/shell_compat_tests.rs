#[test]
fn unix_shell_identifiers_and_labels_are_stable() {
    assert_eq!(<&'static str>::from(crate::Shell::Bash), "/bin/bash");
    assert_eq!(<&'static str>::from(crate::Shell::Zsh), "/bin/zsh");
    assert_eq!(crate::Shell::Bash.to_string(), "bash");
    assert_eq!(crate::Shell::Zsh.to_string(), "zsh");
    assert_eq!(crate::TerminalTheme::System.to_string(), "跟随系统");
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn dropped_paths_are_shell_arguments_without_terminal_control_characters() {
    use crate::Shell;
    use std::path::PathBuf;

    let paths = [PathBuf::from("/tmp/文 件's"), PathBuf::from("/tmp/line\nbreak")];
    assert_eq!(Shell::Zsh.format_paste_paths(&paths), "'/tmp/文 件'\\''s' ");

    let paths = [PathBuf::from(r"C:\Work\文 件's")];
    assert_eq!(Shell::PowerShell.format_paste_paths(&paths), r"'C:\Work\文 件''s' ");
    assert_eq!(
        Shell::Cmd.format_paste_paths(&paths),
        "\"C:\\Work\\文 件's\" ",
    );
    assert!(Shell::Cmd.format_paste_paths(&[PathBuf::from(r"C:\Work\%VAR%")]).is_empty());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn interactive_bash_loads_the_login_profile_before_its_rc() {
    use crate::Shell;

    let Some((shell, executable)) = Shell::resolve("/bin/bash") else {
        return;
    };
    let home = tempfile::tempdir().unwrap();
    std::fs::write(
        home.path().join(".bash_profile"),
        "SHIJU_PROFILE_ORDER=1\n. \"$HOME/.bashrc\"\n",
    )
    .unwrap();
    std::fs::write(home.path().join(".bashrc"), "SHIJU_PROFILE_ORDER+=2\n").unwrap();
    let output = std::process::Command::new(executable)
        .args(shell.interactive_args())
        .args(["-c", "[[ $SHIJU_PROFILE_ORDER == 12 ]]"])
        .env("HOME", home.path())
        .env_remove("SHIJU_PROFILE_ORDER")
        .output()
        .unwrap();

    assert!(output.status.success(), "bash did not run the login profile before the rc file");
}

#[cfg(windows)]
#[test]
fn legacy_unix_shell_preferences_use_an_installed_windows_shell() {
    use crate::Shell;

    let selected = Shell::from_config("zsh");
    assert_eq!(selected, Shell::from_config("bash"));
    assert!(matches!(selected, Shell::WindowsPowerShell | Shell::PowerShell | Shell::Cmd));
    assert!(selected.interactive_args().is_empty());
    assert!(Shell::resolve(<&str>::from(selected)).is_some_and(|(_, path)| path.is_absolute()));
    assert!(Shell::resolve("/bin/zsh").is_none());
    assert!(Shell::resolve("unrecognized.exe").is_none());
}

#[cfg(windows)]
#[test]
fn project_workspace_reopens_legacy_unix_tabs_with_a_windows_shell() {
    use crate::{Shell, TerminalState, TerminalTheme};

    let temp = tempfile::tempdir().unwrap();
    let snapshot = temp.path().join("workspace.json");
    let shell = Shell::from_config("zsh");
    let state = || {
        TerminalState::blank_with_settings(
            true,
            shell,
            TerminalTheme::System,
            "monospace".into(),
            14.0,
            200.0,
        )
    };

    let mut original = state();
    assert!(original.add_terminal(Some(temp.path().to_owned())));
    original.save_workspace(&snapshot).unwrap();
    drop(original);

    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&snapshot).unwrap()).unwrap();
    saved["tabs"][0]["shell"] = serde_json::json!("/bin/zsh");
    std::fs::write(&snapshot, serde_json::to_vec(&saved).unwrap()).unwrap();

    let mut restored = state();
    assert!(restored.restore_workspace(&snapshot, temp.path()).unwrap());
    assert_eq!(restored.tabs.len(), 1);
    assert_eq!(restored.tabs[0].shell_program, <&str>::from(shell));
    assert_eq!(restored.tabs[0].term.working_directory().as_deref(), Some(temp.path()));
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn interactive_zsh_loads_user_profiles_in_order() {
    use crate::Shell;

    let Some((shell, executable)) = Shell::resolve("/bin/zsh") else {
        assert_eq!(Shell::from_config("zsh"), Shell::from_config(""));
        assert_ne!(Shell::from_config("zsh"), Shell::Zsh);
        return;
    };
    let dotdir = tempfile::tempdir().unwrap();
    for (file, number) in [(".zshenv", 1), (".zprofile", 2), (".zshrc", 3), (".zlogin", 4)] {
        std::fs::write(dotdir.path().join(file), format!("SHIJU_PROFILE_ORDER+={number}\n"))
            .unwrap();
    }
    let output = std::process::Command::new(executable)
        .args(shell.interactive_args())
        .args(["-c", "[[ $SHIJU_PROFILE_ORDER == 1234 ]]"])
        .env("ZDOTDIR", dotdir.path())
        .env_remove("SHIJU_PROFILE_ORDER")
        .output()
        .unwrap();

    assert!(output.status.success(), "zsh did not load the user profiles in login order");
}
