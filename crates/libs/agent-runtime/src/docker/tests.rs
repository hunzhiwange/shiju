use super::*;

#[allow(dead_code)]
mod cases {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn managed_shell_creates_a_named_container_with_runtime_isolation() {
        let runtime = DockerRuntime::new(DockerSandboxConfig::default());
        let workspace = std::env::temp_dir();
        let script = "printf hello";
        let create = runtime.create_shell_container("owned-shell", script, &workspace).unwrap();
        let args: Vec<_> = create.as_std().get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(create.as_std().get_program(), "docker");
        assert_eq!(&args[..3], &["create", "--name", "owned-shell"]);
        assert!(args.windows(2).any(|pair| pair == ["--network", "none"]));
        assert!(args.windows(2).any(|pair| pair == ["--workdir", "/workspace"]));
        assert_eq!(&args[args.len() - 3..], &["sh", "-c", script]);
    }

    #[test]
    fn docker_runtime_name() {
        let runtime = DockerRuntime::new(DockerSandboxConfig::default());
        assert_eq!(runtime.name(), "docker");
    }

    #[test]
    fn docker_runtime_memory_budget() {
        let cfg = DockerSandboxConfig {
            memory_limit_mb: Some(256),
            ..DockerSandboxConfig::default()
        };
        let runtime = DockerRuntime::new(cfg);
        assert_eq!(runtime.memory_budget(), 256 * 1024 * 1024);
    }

    #[test]
    fn docker_runtime_capabilities_follow_mount_workspace() {
        let runtime = DockerRuntime::new(DockerSandboxConfig {
            mount_workspace: true,
            ..DockerSandboxConfig::default()
        });
        assert!(runtime.has_shell_access());
        assert!(runtime.has_filesystem_access());
        assert!(!runtime.supports_long_running());
        assert_eq!(
            runtime.storage_path(),
            PathBuf::from("/workspace").join(config_runtime_paths::HOME_CONFIG_DIR_NAME)
        );

        let runtime = DockerRuntime::new(DockerSandboxConfig {
            mount_workspace: false,
            ..DockerSandboxConfig::default()
        });
        assert!(!runtime.has_filesystem_access());
        assert_eq!(
            runtime.storage_path(),
            PathBuf::from("/tmp").join(config_runtime_paths::HOME_CONFIG_DIR_NAME)
        );
    }

    #[test]
    fn docker_runtime_memory_budget_saturates() {
        let runtime = DockerRuntime::new(DockerSandboxConfig {
            memory_limit_mb: Some(u64::MAX),
            ..DockerSandboxConfig::default()
        });
        assert_eq!(runtime.memory_budget(), u64::MAX);
    }

    #[test]
    fn docker_build_shell_command_includes_runtime_flags() {
        let cfg = DockerSandboxConfig {
            image: "alpine:3.20".into(),
            memory_limit_mb: Some(128),
            cpu_limit: Some(1.5),
            read_only_rootfs: true,
            mount_workspace: true,
            allowed_workspace_roots: Vec::new(),
        };
        let runtime = DockerRuntime::new(cfg);

        let workspace = std::env::temp_dir();
        let command = runtime.build_shell_command("echo hello", &workspace).unwrap();
        let debug = format!("{command:?}");

        assert!(debug.contains("docker"));
        assert!(debug.contains("--memory"));
        assert!(debug.contains("128m"));
        assert!(debug.contains("--cpus"));
        assert!(debug.contains("1.5"));
        assert!(debug.contains("--workdir"));
        assert!(debug.contains("echo hello"));
    }

    #[test]
    fn docker_workspace_allowlist_blocks_outside_paths() {
        let cfg = DockerSandboxConfig {
            allowed_workspace_roots: vec!["/tmp/allowed".into()],
            ..DockerSandboxConfig::default()
        };
        let runtime = DockerRuntime::new(cfg);

        let outside = PathBuf::from("/tmp/blocked_workspace");
        let result = runtime.build_shell_command("echo test", &outside);

        assert!(result.is_err());
    }

    #[test]
    fn docker_workspace_mount_rejects_relative_path() {
        let runtime = DockerRuntime::new(DockerSandboxConfig {
            mount_workspace: true,
            ..DockerSandboxConfig::default()
        });

        let error = runtime
            .build_shell_command("echo test", Path::new("relative/workspace"))
            .expect_err("relative workspace path must be rejected")
            .to_string();

        assert!(error.contains("Failed to validate workspace mount path"));
    }

    #[test]
    fn docker_workspace_allowlist_allows_child_paths() {
        let workspace =
            std::env::temp_dir().join(format!("vw-agent-docker-runtime-{}", std::process::id()));
        std::fs::create_dir_all(workspace.join("child")).unwrap();

        let cfg = DockerSandboxConfig {
            mount_workspace: true,
            allowed_workspace_roots: vec![workspace.display().to_string()],
            ..DockerSandboxConfig::default()
        };
        let runtime = DockerRuntime::new(cfg);
        let command = runtime.build_shell_command("pwd", &workspace.join("child")).unwrap();
        let debug = format!("{command:?}");

        assert!(debug.contains("--volume"));
        assert!(debug.contains("/workspace:rw"));

        let _ = std::fs::remove_dir_all(workspace);
    }

    #[test]
    fn docker_build_shell_command_includes_network_flag() {
        let cfg = DockerSandboxConfig::default();
        let runtime = DockerRuntime::new(cfg);
        let workspace = std::env::temp_dir();
        let cmd = runtime.build_shell_command("echo hello", &workspace).unwrap();
        let debug = format!("{cmd:?}");
        assert!(
            debug.contains("--network") && debug.contains("none"),
            "must include --network none for isolation"
        );
    }

    #[test]
    fn docker_build_shell_command_includes_read_only_flag() {
        let cfg = DockerSandboxConfig { read_only_rootfs: true, ..DockerSandboxConfig::default() };
        let runtime = DockerRuntime::new(cfg);
        let workspace = std::env::temp_dir();
        let cmd = runtime.build_shell_command("echo hello", &workspace).unwrap();
        let debug = format!("{cmd:?}");
        assert!(
            debug.contains("--read-only"),
            "must include --read-only flag when read_only_rootfs is set"
        );
    }

    #[cfg(unix)]
    #[test]
    fn docker_refuses_root_mount() {
        let cfg = DockerSandboxConfig { mount_workspace: true, ..DockerSandboxConfig::default() };
        let runtime = DockerRuntime::new(cfg);
        let result = runtime.build_shell_command("echo test", Path::new("/"));
        assert!(result.is_err(), "mounting filesystem root (/) must be refused");
        let error_chain = format!("{:#}", result.unwrap_err());
        assert!(
            error_chain.contains("root"),
            "expected root-mount error chain, got: {error_chain}"
        );
    }

    #[test]
    fn docker_no_memory_flag_when_not_configured() {
        let cfg = DockerSandboxConfig { memory_limit_mb: None, ..DockerSandboxConfig::default() };
        let runtime = DockerRuntime::new(cfg);
        let workspace = std::env::temp_dir();
        let cmd = runtime.build_shell_command("echo hello", &workspace).unwrap();
        let debug = format!("{cmd:?}");
        assert!(!debug.contains("--memory"), "should not include --memory when not configured");
    }

    #[test]
    fn docker_omits_blank_or_zero_valued_optional_flags() {
        let cfg = DockerSandboxConfig {
            memory_limit_mb: Some(0),
            cpu_limit: Some(0.0),
            mount_workspace: false,
            ..DockerSandboxConfig::default()
        };
        let runtime = DockerRuntime::new(cfg);
        let cmd = runtime.build_shell_command("true", Path::new("/tmp")).unwrap();
        let debug = format!("{cmd:?}");

        assert!(debug.contains("--network") && debug.contains("none"));
        assert!(!debug.contains("--memory"));
        assert!(!debug.contains("--cpus"));
        assert!(!debug.contains("--workdir"));
        assert!(debug.contains("sh"));
        assert!(debug.contains("-c"));
        assert!(debug.contains("true"));
    }
}
