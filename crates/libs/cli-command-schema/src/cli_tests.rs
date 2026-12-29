#![allow(unused_imports, dead_code)]

use clap::{CommandFactory, Parser};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

struct FlushFailWriter {
    bytes: Vec<u8>,
}

impl Write for FlushFailWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(buffer);
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("intentional flush failure"))
    }
}

#[test]
fn cli_definition_builds_without_panicking() {
    let command = crate::cli::Cli::command();
    assert_eq!(command.get_name(), "shiju");
}

#[test]
fn local_operations_commands_keep_parsing() {
    for args in [
        vec!["shiju", "cron", "list"],
        vec!["shiju", "integrations", "list"],
        vec!["shiju", "doctor"],
    ] {
        let cli = crate::cli::Cli::try_parse_from(args)
            .expect("existing local command must keep parsing");
        assert!(matches!(
            cli.command,
            crate::cli::Commands::Cron { .. }
                | crate::cli::Commands::Integrations { .. }
                | crate::cli::Commands::Doctor { .. }
        ));
    }
}

#[test]
fn cli_help_rejects_removed_query_command() {
    let removed_command = ["api", "ql"].concat();
    let error = crate::cli::Cli::command()
        .try_get_matches_from(["shiju"])
        .expect_err("a top-level command is required");
    let help = error.to_string();
    assert_eq!(help.matches("Commands:").count(), 1);
    assert!(!help.contains(&removed_command));
    assert!(help.contains("  server "));
    assert!(!help.contains("server install"));

    for arguments in [vec!["shiju", &removed_command], vec!["shiju", &removed_command, "list"]] {
        let error = crate::cli::Cli::command()
            .try_get_matches_from(arguments)
            .expect_err("removed command must be rejected");
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidSubcommand);
    }
}

#[test]
fn every_visible_nested_command_supports_contextual_help() {
    fn collect_paths(
        command: &clap::Command,
        prefix: &mut Vec<String>,
        paths: &mut Vec<Vec<String>>,
    ) {
        for subcommand in command.get_subcommands().filter(|command| !command.is_hide_set()) {
            prefix.push(subcommand.get_name().to_string());
            paths.push(prefix.clone());
            collect_paths(subcommand, prefix, paths);
            prefix.pop();
        }
    }

    let mut paths = Vec::new();
    collect_paths(&crate::cli::Cli::command(), &mut Vec::new(), &mut paths);
    assert!(paths.iter().any(|path| path == &["server", "install"]));

    for path in paths {
        let mut arguments = vec!["shiju".to_string(), "help".to_string()];
        arguments.extend(path.iter().cloned());
        let error = crate::cli::Cli::command()
            .try_get_matches_from(arguments)
            .expect_err("help should stop command execution");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::DisplayHelp,
            "contextual help failed for command path: {path:?}: {error}"
        );
    }
}

#[test]
fn completion_shell_names_parse_to_each_supported_variant() {
    use crate::cli::CompletionShell;

    for (name, expected) in [
        ("bash", CompletionShell::Bash),
        ("fish", CompletionShell::Fish),
        ("zsh", CompletionShell::Zsh),
        ("powershell", CompletionShell::PowerShell),
        ("elvish", CompletionShell::Elvish),
    ] {
        let cli = crate::cli::Cli::try_parse_from(["vibewindow", "completions", name])
            .expect("supported completion shell should parse");
        let crate::cli::Commands::Completions { shell } = cli.command else {
            panic!("expected completions command");
        };
        assert_eq!(shell, expected);
    }
}

#[test]
fn shell_completion_generation_covers_every_renderer() {
    use crate::cli::CompletionShell;

    let mut rendered_scripts = Vec::new();
    for shell in [
        CompletionShell::Bash,
        CompletionShell::Fish,
        CompletionShell::Zsh,
        CompletionShell::PowerShell,
        CompletionShell::Elvish,
    ] {
        let mut output = Vec::new();
        crate::cli::write_shell_completion(shell, &mut output)
            .expect("completion generation should write to memory");
        let script = String::from_utf8(output).expect("completion output should be UTF-8");
        assert!(script.contains("shiju"));
        rendered_scripts.push(script);
    }

    for (index, script) in rendered_scripts.iter().enumerate() {
        assert!(
            rendered_scripts[..index].iter().all(|other| other != script),
            "each shell should use a distinct completion renderer"
        );
    }
}

#[test]
fn shell_completion_propagates_writer_flush_failure() {
    let mut writer = FlushFailWriter { bytes: Vec::new() };

    let error = crate::cli::write_shell_completion(crate::cli::CompletionShell::Bash, &mut writer)
        .expect_err("flush failure should be returned");

    assert!(!writer.bytes.is_empty(), "generation should precede flushing");
    assert!(error.to_string().contains("intentional flush failure"));
}

#[test]
fn api_command_help_and_completions_cover_every_family() {
    let families = [
        "config",
        "provider",
        "control",
        "operations",
        "interactive",
        "project",
        "realtime",
        "knowledge",
        "task-pool",
        "task-lifecycle",
        "scheduler",
        "session",
        "session-content",
        "shiju-apps",
        "skill-market",
        "extensions",
        "desktop",
        "workflow",
        "workspace",
        "system",
    ];
    let command = crate::cli::Cli::command();
    let names = command
        .get_subcommands()
        .map(clap::Command::get_name)
        .collect::<std::collections::HashSet<_>>();
    for family in families {
        assert!(names.contains(family), "root help omits API family {family}");
    }

    let mut completion = Vec::new();
    crate::cli::write_shell_completion(crate::cli::CompletionShell::Bash, &mut completion)
        .expect("Bash completion");
    let completion = String::from_utf8(completion).expect("UTF-8 completion");
    for family in families {
        assert!(completion.contains(family), "completion omits api family {family}");
    }
}

#[test]
fn global_config_dir_parses_before_or_after_subcommand() {
    for arguments in [
        ["vibewindow", "--config-dir", "/tmp/config", "status"],
        ["vibewindow", "status", "--config-dir", "/tmp/config"],
    ] {
        let cli = crate::cli::Cli::try_parse_from(arguments)
            .expect("global config directory should parse in either position");
        assert_eq!(cli.config_dir.as_deref(), Some("/tmp/config"));
        assert!(matches!(cli.command, crate::cli::Commands::Status));
    }
}

#[test]
fn agent_command_preserves_defaults_and_explicit_values() {
    let defaults = crate::cli::Cli::try_parse_from(["vibewindow", "agent"])
        .expect("agent defaults should parse");
    let crate::cli::Commands::Agent {
        message,
        provider,
        model,
        temperature,
        peripheral,
        autonomy_level,
        max_iterations,
        max_history_messages,
        ..
    } = defaults.command
    else {
        panic!("expected agent command");
    };
    assert_eq!(message, None);
    assert_eq!(provider, None);
    assert_eq!(model, None);
    assert_eq!(temperature, 0.7);
    assert_eq!(peripheral, Vec::<String>::new());
    assert_eq!(autonomy_level, None);
    assert_eq!(max_iterations, None);
    assert_eq!(max_history_messages, None);

    let explicit = crate::cli::Cli::try_parse_from([
        "vibewindow",
        "agent",
        "--message",
        "hello",
        "--provider",
        "openai",
        "--model",
        "gpt-test",
        "--temperature",
        "2",
        "--peripheral",
        "board:/dev/one",
        "--peripheral",
        "board:/dev/two",
        "--max-iterations",
        "7",
        "--max-history-messages",
        "33",
    ])
    .expect("explicit agent options should parse");
    let crate::cli::Commands::Agent {
        message,
        provider,
        model,
        temperature,
        peripheral,
        max_iterations,
        max_history_messages,
        ..
    } = explicit.command
    else {
        panic!("expected agent command");
    };
    assert_eq!(message.as_deref(), Some("hello"));
    assert_eq!(provider.as_deref(), Some("openai"));
    assert_eq!(model.as_deref(), Some("gpt-test"));
    assert_eq!(temperature, 2.0);
    assert_eq!(peripheral, ["board:/dev/one", "board:/dev/two"]);
    assert_eq!(max_iterations, Some(7));
    assert_eq!(max_history_messages, Some(33));
}

#[test]
fn agent_temperature_rejects_non_finite_out_of_range_and_non_numeric_values() {
    for value in ["-0.1", "2.1", "NaN", "not-a-number"] {
        assert!(
            crate::cli::Cli::try_parse_from([
                "vibewindow",
                "agent",
                &format!("--temperature={value}"),
            ])
            .is_err(),
            "temperature {value:?} should be rejected"
        );
    }
}

#[test]
fn gateway_and_daemon_commands_parse_endpoints_and_reject_invalid_ports() {
    let gateway = crate::cli::Cli::try_parse_from([
        "vibewindow",
        "gateway",
        "--port",
        "0",
        "--host",
        "127.0.0.1",
    ])
    .expect("gateway endpoint should parse");
    assert!(matches!(
        gateway.command,
        crate::cli::Commands::Gateway {
            port: Some(0),
            host: Some(ref host),
        } if host == "127.0.0.1"
    ));

    let daemon = crate::cli::Cli::try_parse_from([
        "vibewindow",
        "daemon",
        "--port",
        "65535",
        "--host",
        "0.0.0.0",
    ])
    .expect("daemon endpoint should parse");
    assert!(matches!(
        daemon.command,
        crate::cli::Commands::Daemon {
            port: Some(65535),
            host: Some(ref host),
        } if host == "0.0.0.0"
    ));

    for command in ["gateway", "daemon"] {
        assert!(
            crate::cli::Cli::try_parse_from(["vibewindow", command, "--port", "65536"]).is_err(),
            "{command} should reject a port outside the u16 range"
        );
    }
}

#[test]
fn doctor_command_covers_optional_root_and_nested_defaults() {
    let root = crate::cli::Cli::try_parse_from(["vibewindow", "doctor"])
        .expect("doctor without a nested command should parse");
    assert!(matches!(root.command, crate::cli::Commands::Doctor { doctor_command: None }));

    let models = crate::cli::Cli::try_parse_from([
        "vibewindow",
        "doctor",
        "models",
        "--provider",
        "openai",
        "--use-cache",
    ])
    .expect("doctor models options should parse");
    assert!(matches!(
        models.command,
        crate::cli::Commands::Doctor {
            doctor_command: Some(crate::cli::DoctorCommands::Models {
                provider: Some(ref provider),
                use_cache: true,
            })
        } if provider == "openai"
    ));

    let traces = crate::cli::Cli::try_parse_from(["vibewindow", "doctor", "traces"])
        .expect("doctor traces defaults should parse");
    assert!(matches!(
        traces.command,
        crate::cli::Commands::Doctor {
            doctor_command: Some(crate::cli::DoctorCommands::Traces {
                id: None,
                event: None,
                contains: None,
                limit: 20,
            })
        }
    ));
}

#[test]
fn task_commands_parse_create_and_read_defaults_and_overrides() {
    let create = crate::cli::Cli::try_parse_from([
        "vibewindow",
        "task",
        "--project-dir",
        "/tmp/project",
        "create",
        "--prompt",
        "ship it",
        "--priority",
        "4",
    ])
    .expect("task create options should parse");
    let crate::cli::Commands::Task {
        project_dir,
        task_command:
            crate::cli::TaskCommands::Create { priority, prompt,   .. },
    } = create.command
    else {
        panic!("expected task create command");
    };
    assert_eq!(project_dir, "/tmp/project");
    assert_eq!(priority, 4);
    assert_eq!(prompt.as_deref(), Some("ship it"));

    let read = crate::cli::Cli::try_parse_from(["vibewindow", "task", "read"])
        .expect("task read defaults should parse");
    assert!(matches!(
        read.command,
        crate::cli::Commands::Task {
            ref project_dir,
            task_command: crate::cli::TaskCommands::Read {
                id: None,
                status: None,
                include_archived: false,
                include_deleted: false,
                limit: 50,
            },
        } if project_dir == "."
    ));
}

#[test]
fn shiju_cli_version_and_update_use_product_contract() {
    use clap::Parser;

    let version = crate::Cli::try_parse_from(["shiju", "--version"]).unwrap_err();
    assert_eq!(version.kind(), clap::error::ErrorKind::DisplayVersion);
    assert_eq!(version.to_string().trim(), format!("shiju {}", product_version::VERSION));

    let check = crate::Cli::try_parse_from(["shiju", "update"]).unwrap();
    assert!(matches!(check.command, crate::Commands::Update { apply: false }));
    let apply = crate::Cli::try_parse_from(["shiju", "update", "--apply"]).unwrap();
    assert!(matches!(apply.command, crate::Commands::Update { apply: true }));
}

#[test]
fn collab_31_clap_preserves_order_and_rejects_local_options() {
    use crate::cli::{Cli, Commands};
    for args in [vec!["shiju", "agent"], vec!["shiju", "agent", "-m", "hello"]] {
        assert!(matches!(
            Cli::try_parse_from(args).unwrap().command,
            Commands::Agent { collaborate: false, jsonl: false, .. }
        ));
    }
    let base = ["shiju", "agent", "--collaborate", "-m", "review"];
    assert!(Cli::try_parse_from(base).is_ok());
    let parsed = Cli::try_parse_from(base.into_iter().chain([
        "--with-agent",
        "a",
        "--with-agent",
        "b",
        "--with-agent",
        "a",
        "--jsonl",
    ]))
    .unwrap();
    assert!(
        matches!(parsed.command, Commands::Agent { collaborate:true, jsonl:true, with_agent, .. } if with_agent == ["a","b","a"])
    );
    for pair in [
        ["--temperature", "0.7"],
        ["--provider", "p"],
        ["--model", "m"],
        ["--peripheral", "port"],
        ["--autonomy-level", "full"],
        ["--max-iterations", "1"],
        ["--max-history-messages", "2"],
    ] {
        assert!(Cli::try_parse_from(base.into_iter().chain(pair)).is_err(), "{pair:?}");
    }
    for args in
        [vec!["--collaborate"], vec!["-m", "x", "--jsonl"], vec!["-m", "x", "--with-agent", "a"]]
    {
        assert!(Cli::try_parse_from(["shiju", "agent"].into_iter().chain(args)).is_err());
    }
}
