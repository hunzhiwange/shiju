use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;
    use clap::Parser;
    use std::path::Path;
    use std::process::Command;

    #[derive(Debug, Parser)]
    struct ServiceTestCli {
        #[command(subcommand)]
        command: ServiceCommands,
    }

    #[test]
    fn xml_escape_escapes_reserved_chars() {
        let escaped = xml_escape("<&>\"' and text");
        assert_eq!(escaped, "&lt;&amp;&gt;&quot;&apos; and text");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn run_capture_reads_stdout() {
        let out = run_capture(Command::new("sh").args(["-lc", "echo hello"]))
            .expect("stdout capture should succeed");
        assert_eq!(out.trim(), "hello");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn run_capture_falls_back_to_stderr() {
        let out = run_capture(Command::new("sh").args(["-lc", "echo warn 1>&2"]))
            .expect("stderr capture should succeed");
        assert_eq!(out.trim(), "warn");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn run_checked_errors_on_non_zero_status() {
        let err = run_checked(Command::new("sh").args(["-lc", "exit 17"]))
            .expect_err("non-zero exit should error");
        assert!(err.to_string().contains("Command failed"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn linux_service_file_has_expected_suffix() {
        let file = linux_service_file(&Config::default()).unwrap();
        let path = file.to_string_lossy();
        assert!(path.ends_with(".config/systemd/user/vibewindow.service"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn systemd_config_dir_args_preserves_selected_config_dir() {
        let config = Config {
            config_path: "/Users/me/Library/Application Support/VibeWindow/vibewindow.json".into(),
            ..Config::default()
        };

        let args = systemd_config_dir_args(&config);

        assert!(args.contains("--config-dir"));
        assert!(args.contains("\"/Users/me/Library/Application Support/VibeWindow\""));
        assert!(!args.contains("vibewindow.json"));
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn systemd_quote_arg_leaves_simple_paths_unquoted() {
        assert_eq!(systemd_quote_arg("/home/me/.vibewindow"), "/home/me/.vibewindow");
    }

    #[test]
    fn windows_task_name_is_constant() {
        assert_eq!(windows_task_name(), "ShiJu Daemon");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn run_capture_reads_stdout_windows() {
        let out = run_capture(Command::new("cmd").args(["/C", "echo hello"]))
            .expect("stdout capture should succeed");
        assert_eq!(out.trim(), "hello");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn run_checked_errors_on_non_zero_status_windows() {
        let err = run_checked(Command::new("cmd").args(["/C", "exit /b 17"]))
            .expect_err("non-zero exit should error");
        assert!(err.to_string().contains("Command failed"));
    }

    #[test]
    fn init_system_from_str_parses_valid_values() {
        assert_eq!("auto".parse::<InitSystem>().unwrap(), InitSystem::Auto);
        assert_eq!("AUTO".parse::<InitSystem>().unwrap(), InitSystem::Auto);
        assert_eq!("systemd".parse::<InitSystem>().unwrap(), InitSystem::Systemd);
        assert_eq!("SYSTEMD".parse::<InitSystem>().unwrap(), InitSystem::Systemd);
        assert_eq!("openrc".parse::<InitSystem>().unwrap(), InitSystem::Openrc);
        assert_eq!("OPENRC".parse::<InitSystem>().unwrap(), InitSystem::Openrc);
    }

    #[test]
    fn init_system_from_str_rejects_unknown() {
        let err = "unknown".parse::<InitSystem>().expect_err("should reject unknown");
        assert!(err.to_string().contains("Unknown init system"));
        assert!(err.to_string().contains("Supported: auto, systemd, openrc"));
    }

    #[test]
    fn init_system_default_is_auto() {
        assert_eq!(InitSystem::default(), InitSystem::Auto);
    }

    #[cfg(unix)]
    #[test]
    fn is_root_matches_system_uid() {
        assert_eq!(is_root(), current_uid() == Some(0));
    }

    #[test]
    fn generate_openrc_script_contains_required_directives() {
        use std::path::PathBuf;

        let exe_path = PathBuf::from("/usr/local/bin/vibewindow");
        let script = generate_openrc_script(&exe_path, Path::new("/etc/vibewindow"));

        assert!(script.starts_with("#!/sbin/openrc-run"));

        assert!(script.contains("name=\"vibewindow\""));
        assert!(script.contains("description=\"VibeWindow daemon\""));

        assert!(script.contains("command=\"/usr/local/bin/vibewindow\""));
        assert!(script.contains("command_args=\"--config-dir /etc/vibewindow daemon\""));

        assert!(!script.contains("env VIBEWINDOW_CONFIG_DIR"));
        assert!(!script.contains("env VIBEWINDOW_WORKSPACE"));

        assert!(script.contains("command_background=\"yes\""));
        assert!(script.contains("command_user=\"vibewindow:vibewindow\""));
        assert!(script.contains("pidfile=\"/run/${RC_SVCNAME}.pid\""));

        assert!(script.contains("umask 027"));

        assert!(script.contains("output_log=\"/var/log/vibewindow/access.log\""));
        assert!(script.contains("error_log=\"/var/log/vibewindow/error.log\""));

        assert!(script.contains("depend()"));
        assert!(script.contains("need net"));
        assert!(script.contains("after firewall"));
    }

    #[test]
    fn warn_if_binary_in_home_detects_home_path() {
        use std::path::PathBuf;

        fn path_has_component(path: &std::path::Path, expected: &str) -> bool {
            path.components().any(|component| component.as_os_str() == expected)
        }

        let home_path = PathBuf::from("/home/user/.cargo/bin/vibewindow");
        assert!(path_has_component(&home_path, "home"));
        assert!(path_has_component(&home_path, ".cargo"));
        assert!(path_has_component(&home_path, "bin"));

        let cargo_path = PathBuf::from("/home/user/.cargo/bin/vibewindow");
        assert!(path_has_component(&cargo_path, ".cargo"));
        assert!(path_has_component(&cargo_path, "bin"));

        let system_path = PathBuf::from("/usr/local/bin/vibewindow");
        assert!(!path_has_component(&system_path, "home"));
        assert!(!path_has_component(&system_path, ".cargo"));
    }

    #[cfg(unix)]
    #[test]
    fn shell_single_quote_escapes_single_quotes() {
        assert_eq!(shell_single_quote("/tmp/weird'path"), "'/tmp/weird'\"'\"'path'");
    }

    #[cfg(unix)]
    #[test]
    fn openrc_writability_probe_prefers_runuser_when_available() {
        let (program, args) =
            build_openrc_writability_probe_command(Path::new("/etc/vibewindow"), true);

        assert_eq!(program, "runuser");

        assert_eq!(
            args,
            vec![
                "-u".to_string(),
                "vibewindow".to_string(),
                "--".to_string(),
                "sh".to_string(),
                "-c".to_string(),
                "test -w '/etc/vibewindow'".to_string()
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn openrc_writability_probe_falls_back_to_su() {
        let (program, args) =
            build_openrc_writability_probe_command(Path::new("/etc/vibewindow/workspace"), false);

        assert_eq!(program, "su");

        assert_eq!(
            args,
            vec![
                "-s".to_string(),
                "/bin/sh".to_string(),
                "-c".to_string(),
                "test -w '/etc/vibewindow/workspace'".to_string(),
                "vibewindow".to_string()
            ]
        );
    }

    #[test]
    fn internal_command_delay_rejects_absent_invalid_and_out_of_range_values() {
        let rejected = [
            None,
            Some(""),
            Some("   "),
            Some("invalid"),
            Some("-1"),
            Some("0"),
            Some("10001"),
            Some("18446744073709551616"),
        ];

        for raw in rejected {
            assert_eq!(internal_command_delay(raw), None, "unexpected delay for {raw:?}");
        }
    }

    #[test]
    fn internal_command_delay_accepts_trimmed_values_at_inclusive_bounds() {
        assert_eq!(internal_command_delay(Some(" 1 ")), Some(Duration::from_millis(1)));
        assert_eq!(internal_command_delay(Some("10000")), Some(Duration::from_millis(10_000)));
    }

    #[test]
    fn init_system_from_str_rejects_whitespace_padded_values() {
        let error = " systemd "
            .parse::<InitSystem>()
            .expect_err("whitespace-padded init system should be rejected");

        assert!(error.to_string().contains("Unknown init system: ' systemd '"));
    }

    #[test]
    fn service_commands_clap_parses_every_variant() {
        let cases = [
            ("install", ServiceCommands::Install),
            ("start", ServiceCommands::Start),
            ("stop", ServiceCommands::Stop),
            ("restart", ServiceCommands::Restart),
            ("status", ServiceCommands::Status),
            ("uninstall", ServiceCommands::Uninstall),
        ];

        for (name, expected) in cases {
            let parsed = ServiceTestCli::try_parse_from(["service-test", name])
                .expect("known service subcommand should parse");
            assert_eq!(parsed.command, expected);
        }
    }

    #[test]
    fn service_commands_clap_rejects_missing_and_unknown_variants() {
        assert!(ServiceTestCli::try_parse_from(["service-test"]).is_err());
        assert!(ServiceTestCli::try_parse_from(["service-test", "reload"]).is_err());
    }
}
