use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    use std::collections::HashMap;

    #[test]
    fn native_name() {
        assert_eq!(NativeRuntime::new().name(), "native");
    }

    #[test]
    fn native_has_shell_access() {
        assert_eq!(NativeRuntime::new().has_shell_access(), detect_native_shell().is_some());
    }

    #[test]
    fn native_has_filesystem_access() {
        assert!(NativeRuntime::new().has_filesystem_access());
    }

    #[test]
    fn native_supports_long_running() {
        assert!(NativeRuntime::new().supports_long_running());
    }

    #[test]
    fn native_memory_budget_unlimited() {
        assert_eq!(NativeRuntime::new().memory_budget(), 0);
    }

    #[test]
    fn native_storage_path_contains_shiju_agent() {
        let path = NativeRuntime::new().storage_path();
        let expected = directories::UserDirs::new()
            .map(|dirs| dirs.home_dir().join(config_runtime_paths::HOME_CONFIG_DIR_NAME))
            .unwrap_or_else(|| PathBuf::from(config_runtime_paths::HOME_CONFIG_DIR_NAME));
        assert_eq!(path, expected);
    }

    #[test]
    fn storage_path_from_home_dir_uses_home_when_available_or_relative_fallback() {
        let home = Path::new("/tmp/vibewindow-home");

        assert_eq!(
            storage_path_from_home_dir(Some(home)),
            config_runtime_paths::home_config_dir(home)
        );
        assert_eq!(
            storage_path_from_home_dir(None),
            PathBuf::from(config_runtime_paths::HOME_CONFIG_DIR_NAME)
        );
    }

    #[test]
    fn selected_shell_accessors_return_injected_shell_metadata() {
        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Sh,
            program: PathBuf::from("/bin/sh"),
        }));

        assert_eq!(runtime.selected_shell_kind(), Some("sh"));
        assert_eq!(runtime.selected_shell_program(), Some(Path::new("/bin/sh")));
    }

    #[test]
    fn shell_kind_names_cover_every_supported_variant() {
        let cases = [
            (ShellKind::Zsh, "zsh"),
            (ShellKind::Sh, "sh"),
            (ShellKind::Bash, "bash"),
            (ShellKind::Pwsh, "pwsh"),
            (ShellKind::PowerShell, "powershell"),
            (ShellKind::Cmd, "cmd"),
        ];

        for (kind, expected) in cases {
            assert_eq!(kind.as_str(), expected);
        }
    }

    #[test]
    fn shell_kind_launch_styles_match_shell_argument_contracts() {
        let cases = [
            (ShellKind::Zsh, ShellLaunchStyle::ZshLoginInteractive),
            (ShellKind::Sh, ShellLaunchStyle::Posix),
            (ShellKind::Bash, ShellLaunchStyle::BashLogin),
            (ShellKind::Pwsh, ShellLaunchStyle::PowerShell),
            (ShellKind::PowerShell, ShellLaunchStyle::PowerShell),
            (ShellKind::Cmd, ShellLaunchStyle::Cmd),
        ];

        for (kind, expected) in cases {
            assert_eq!(kind.launch_style(), expected);
        }
    }

    #[test]
    fn selected_shell_accessors_return_none_without_shell() {
        let runtime = NativeRuntime::new_for_test(None);

        assert!(runtime.selected_shell_kind().is_none());
        assert!(runtime.selected_shell_program().is_none());
    }

    #[test]
    fn native_as_any_supports_native_runtime_downcast() {
        let runtime = NativeRuntime::new_for_test(None);

        assert!(runtime.as_any().downcast_ref::<NativeRuntime>().is_some());
    }

    #[test]
    fn detect_shell_windows_prefers_git_bash() {
        let mut map = HashMap::new();
        map.insert("bash", r"C:\Program Files\Git\bin\bash.exe");
        map.insert("powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        map.insert("cmd", r"C:\Windows\System32\cmd.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("windows shell should be detected");

        assert_eq!(shell.kind, ShellKind::Bash);
    }

    #[test]
    fn shell_candidate_lists_preserve_platform_detection_priority() {
        assert_eq!(
            windows_shell_candidates().map(|(name, kind)| (name, kind.as_str())),
            [
                ("bash", "bash"),
                ("sh", "sh"),
                ("pwsh", "pwsh"),
                ("powershell", "powershell"),
                ("cmd", "cmd"),
                ("cmd.exe", "cmd"),
            ]
        );
        assert_eq!(
            unix_shell_candidates().map(|(name, kind)| (name, kind.as_str())),
            [("zsh", "zsh"), ("bash", "bash"), ("sh", "sh")]
        );
    }

    #[test]
    fn detect_shell_windows_falls_back_to_powershell_then_cmd() {
        let mut map = HashMap::new();
        map.insert("powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("windows shell should be detected");

        assert_eq!(shell.kind, ShellKind::PowerShell);

        let cmd_shell = detect_native_shell_with(
            true,
            |_name| None,
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("cmd fallback should be detected");
        assert_eq!(cmd_shell.kind, ShellKind::Cmd);
    }

    #[test]
    fn detect_shell_windows_prefers_pwsh_over_windows_powershell() {
        let mut map = HashMap::new();
        map.insert("pwsh", r"C:\Program Files\PowerShell\7\pwsh.exe");
        map.insert("powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("pwsh should be detected");

        assert_eq!(shell.kind, ShellKind::Pwsh);
    }

    #[test]
    fn detect_shell_windows_prefers_sh_over_powershell_variants() {
        let mut map = HashMap::new();
        map.insert("sh", r"C:\Program Files\Git\bin\sh.exe");
        map.insert("pwsh", r"C:\Program Files\PowerShell\7\pwsh.exe");
        map.insert("powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("sh should be detected before PowerShell variants");

        assert_eq!(shell.kind, ShellKind::Sh);
        assert_eq!(shell.program, PathBuf::from(r"C:\Program Files\Git\bin\sh.exe"));
    }

    #[test]
    fn detect_shell_windows_uses_cmd_exe_alias_before_comspec() {
        let shell = detect_native_shell_with(
            true,
            |name| (name == "cmd.exe").then(|| PathBuf::from(r"C:\Tools\cmd.exe")),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("cmd.exe alias should be detected");

        assert_eq!(shell.kind, ShellKind::Cmd);
        assert_eq!(shell.program, PathBuf::from(r"C:\Tools\cmd.exe"));
    }

    #[test]
    fn detect_shell_windows_returns_none_without_candidates_or_comspec() {
        let shell = detect_native_shell_with(true, |_name| None, None, None);

        assert!(shell.is_none());
    }

    #[test]
    fn detect_shell_windows_skips_system32_bash_wsl_launcher() {
        let mut map = HashMap::new();
        map.insert("bash", r"C:\Windows\System32\bash.exe");
        map.insert("powershell", r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe");
        map.insert("cmd", r"C:\Windows\System32\cmd.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("windows shell should be detected");

        assert_eq!(shell.kind, ShellKind::PowerShell);
        assert_eq!(
            shell.program,
            PathBuf::from(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        );
    }

    #[test]
    fn detect_shell_windows_uses_cmd_when_only_wsl_bash_exists() {
        let mut map = HashMap::new();
        map.insert("bash", r"C:\Windows\Sysnative\bash.exe");

        let shell = detect_native_shell_with(
            true,
            |name| map.get(name).map(PathBuf::from),
            Some(PathBuf::from(r"C:\Windows\System32\cmd.exe")),
            None,
        )
        .expect("cmd fallback should be detected");

        assert_eq!(shell.kind, ShellKind::Cmd);
        assert_eq!(shell.program, PathBuf::from(r"C:\Windows\System32\cmd.exe"));
    }

    #[test]
    fn wsl_launcher_detection_matches_known_paths() {
        assert!(is_windows_wsl_bash_launcher(Path::new(r"C:\Windows\System32\bash.exe")));
        assert!(is_windows_wsl_bash_launcher(Path::new(r"C:\Windows\Sysnative\bash.exe")));
        assert!(!is_windows_wsl_bash_launcher(Path::new(r"C:\Program Files\Git\bin\bash.exe")));
    }

    #[test]
    fn wsl_launcher_detection_normalizes_case_and_path_separators() {
        assert!(is_windows_wsl_bash_launcher(Path::new("C:/WINDOWS/System32/BASH.EXE")));
        assert!(is_windows_wsl_bash_launcher(Path::new("D:/Windows/Sysnative/bash.exe")));
        assert!(!is_windows_wsl_bash_launcher(Path::new("C:/Windows/System32/bash.exe.backup")));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn resolve_shell_on_path_returns_none_for_missing_executable_name() {
        assert!(resolve_shell_on_path("__vibewindow_missing_shell_for_native_runtime__").is_none());
    }

    #[test]
    fn detect_shell_unix_prefers_user_shell() {
        let shell =
            detect_native_shell_with(false, |_name| None, None, Some(PathBuf::from("/bin/zsh")))
                .expect("unix user shell should be detected");

        assert_eq!(shell.kind, ShellKind::Zsh);
        assert_eq!(shell.program, PathBuf::from("/bin/zsh"));
    }

    #[test]
    fn detect_shell_unix_prefers_existing_supported_user_shell_over_resolver() {
        let dir = tempfile::tempdir().unwrap();
        let user_shell = dir.path().join("custom-bash");
        std::fs::write(&user_shell, b"").unwrap();

        let shell = detect_native_shell_with(
            false,
            |name| (name == "zsh").then(|| PathBuf::from("/fallback/zsh")),
            None,
            Some(user_shell.clone()),
        )
        .expect("existing supported user shell should be selected");

        assert_eq!(shell.kind, ShellKind::Bash);
        assert_eq!(shell.program, user_shell);
    }

    #[test]
    fn detect_shell_unix_falls_back_by_priority() {
        let mut map = HashMap::new();
        map.insert("zsh", "/bin/zsh");
        map.insert("sh", "/bin/sh");
        map.insert("bash", "/usr/bin/bash");

        let shell =
            detect_native_shell_with(false, |name| map.get(name).map(PathBuf::from), None, None)
                .expect("unix shell should be detected");

        assert_eq!(shell.kind, ShellKind::Zsh);
    }

    #[test]
    fn detect_shell_unix_falls_back_to_bash_when_user_shell_is_missing() {
        let process_id = std::process::id();
        let missing_user_shell = std::env::temp_dir()
            .join(format!("vibewindow-native-runtime-{process_id}"))
            .join("zsh");

        let shell = detect_native_shell_with(
            false,
            |name| (name == "bash").then(|| PathBuf::from("/usr/bin/bash")),
            None,
            Some(missing_user_shell),
        )
        .expect("bash fallback should be detected");

        assert_eq!(shell.kind, ShellKind::Bash);
        assert_eq!(shell.program, PathBuf::from("/usr/bin/bash"));
    }

    #[test]
    fn detect_shell_unix_returns_none_without_user_or_system_shell() {
        let shell = detect_native_shell_with(false, |_name| None, None, None);

        assert!(shell.is_none());
    }

    #[test]
    fn classify_unix_shell_program_handles_case_wrappers_and_missing_names() {
        assert_eq!(
            classify_unix_shell_program(Path::new("/usr/local/bin/ZSH")),
            Some(ShellKind::Zsh)
        );
        assert_eq!(
            classify_unix_shell_program(Path::new("/opt/tools/bash-wrapper")),
            Some(ShellKind::Bash)
        );
        assert_eq!(classify_unix_shell_program(Path::new("/bin/sh")), Some(ShellKind::Sh));
        assert!(classify_unix_shell_program(Path::new("/bin/dash")).is_none());
        assert!(classify_unix_shell_program(Path::new("/")).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn classify_unix_shell_program_rejects_non_utf8_file_name() {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let program = PathBuf::from(OsString::from_vec(vec![b'z', b's', b'h', 0xff]));

        assert!(classify_unix_shell_program(&program).is_none());
    }

    #[test]
    fn unix_user_shell_is_ignored_when_unknown_or_missing() {
        let shell = detect_native_shell_with(
            false,
            |name| (name == "sh").then(|| PathBuf::from("/bin/sh")),
            None,
            Some(PathBuf::from("/tmp/not-a-supported-shell")),
        )
        .expect("fallback shell should be detected");

        assert_eq!(shell.kind, ShellKind::Sh);
        assert_eq!(classify_unix_shell_program(Path::new("/bin/fish")), None);
        assert_eq!(
            classify_unix_shell_program(Path::new("/usr/local/bin/bash")),
            Some(ShellKind::Bash)
        );
    }

    #[test]
    fn native_without_shell_disables_shell_access() {
        let runtime = NativeRuntime::new_for_test(None);
        assert!(!runtime.has_shell_access());

        let err = runtime
            .build_shell_command("echo hello", Path::new("."))
            .expect_err("build should fail without available shell")
            .to_string();
        assert!(err.contains("could not find a usable shell"));
    }

    #[test]
    fn native_builds_powershell_command() {
        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::PowerShell,
            program: PathBuf::from("powershell"),
        }));

        let command = runtime
            .build_shell_command("Get-Location", Path::new("."))
            .expect("powershell command should build");
        let debug = format!("{command:?}");

        assert!(debug.contains("powershell"));
        assert!(debug.contains("-NoProfile"));
        assert!(debug.contains("-Command"));
        assert!(debug.contains("Get-Location"));
    }

    #[test]
    fn native_builds_cmd_command() {
        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Cmd,
            program: PathBuf::from("cmd"),
        }));

        let command = runtime
            .build_shell_command("echo hello", Path::new("."))
            .expect("cmd command should build");
        let debug = format!("{command:?}");

        assert!(debug.contains("cmd"));
        assert!(debug.contains("/C"));
        assert!(debug.contains("echo hello"));
    }

    #[test]
    fn native_builds_zsh_command_with_startup_files_and_job_control_disabled() {
        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Zsh,
            program: PathBuf::from("/bin/zsh"),
        }));

        let command = runtime
            .build_shell_command("echo hello", Path::new("."))
            .expect("zsh command should build");
        let command = command.as_std();
        assert_eq!(command.get_program(), "/bin/zsh");
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-l", "-i", "+m", "-c", "echo hello"]);
    }

    #[test]
    fn native_builds_bash_command_with_login_flag() {
        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Bash,
            program: PathBuf::from("/bin/bash"),
        }));

        let command = runtime
            .build_shell_command("echo hello", Path::new("."))
            .expect("bash command should build");
        let debug = format!("{command:?}");

        assert!(debug.contains("/bin/bash"));
        assert!(debug.contains("-l"));
        assert!(debug.contains("-c"));
        assert!(debug.contains("echo hello"));
    }

    #[test]
    fn native_builds_sh_and_pwsh_commands() {
        let sh_runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Sh,
            program: PathBuf::from("/bin/sh"),
        }));
        let sh = sh_runtime.build_shell_command("echo sh", Path::new(".")).unwrap();
        let sh_debug = format!("{sh:?}");
        assert!(sh_debug.contains("/bin/sh"));
        assert!(sh_debug.contains("-c"));
        assert!(sh_debug.contains("echo sh"));
        assert!(!sh_debug.contains("-l"));

        let pwsh_runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Pwsh,
            program: PathBuf::from("pwsh"),
        }));
        let pwsh = pwsh_runtime.build_shell_command("Get-Date", Path::new(".")).unwrap();
        let pwsh_debug = format!("{pwsh:?}");
        assert!(pwsh_debug.contains("pwsh"));
        assert!(pwsh_debug.contains("-NoLogo"));
        assert!(pwsh_debug.contains("-NonInteractive"));
        assert!(pwsh_debug.contains("Get-Date"));
    }

    #[test]
    fn native_build_shell_command_preserves_program_arguments_and_workspace() {
        use std::ffi::OsStr;

        let runtime = NativeRuntime::new_for_test(Some(ShellProgram {
            kind: ShellKind::Sh,
            program: PathBuf::from("custom-sh"),
        }));
        let workspace = std::env::temp_dir().join("vibewindow-native-runtime-workspace");

        let command = runtime
            .build_shell_command("printf 'hello world'", &workspace)
            .expect("sh command should build");
        let command = command.as_std();

        assert_eq!(command.get_program(), OsStr::new("custom-sh"));
        let args = command.get_args().collect::<Vec<_>>();
        assert_eq!(args.len(), 2);
        assert_eq!(args[0], OsStr::new("-c"));
        assert_eq!(args[1], OsStr::new("printf 'hello world'"));
        assert_eq!(command.get_current_dir(), Some(workspace.as_path()));
    }

    #[test]
    fn native_builds_shell_command() {
        let runtime = NativeRuntime::new();
        if !runtime.has_shell_access() {
            return;
        }

        let cwd = std::env::temp_dir();
        let command = runtime.build_shell_command("echo hello", &cwd).unwrap();
        let debug = format!("{command:?}");
        assert!(debug.contains("echo hello"));
    }
}
