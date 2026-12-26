use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering},
    },
};

use acp_types::types::AcpAgentConfig;

use super::*;

static AGENT_REGISTRY_ENV_TEST_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
static TEMP_DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct AgentRegistryEnvTestGuard {
    _registry: MutexGuard<'static, ()>,
    _process_env: tokio::sync::MutexGuard<'static, ()>,
}

fn agent_registry_env_test_lock() -> AgentRegistryEnvTestGuard {
    let registry =
        AGENT_REGISTRY_ENV_TEST_LOCK.lock().expect("agent registry env test lock should acquire");
    let process_env = crate::TEST_HOME_ENV_LOCK.blocking_lock();
    AgentRegistryEnvTestGuard { _registry: registry, _process_env: process_env }
}

struct EnvGuard {
    key: &'static str,
    original: Option<OsString>,
}

impl EnvGuard {
    fn set_os(key: &'static str, value: &OsStr) -> Self {
        let original = std::env::var_os(key);
        unsafe { std::env::set_var(key, value) };
        Self { key, original }
    }

    fn remove(key: &'static str) -> Self {
        let original = std::env::var_os(key);
        unsafe { std::env::remove_var(key) };
        Self { key, original }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.original {
            Some(value) => unsafe { std::env::set_var(self.key, value) },
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        let unique = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir()
            .join(format!("vw-acp-agent-registry-{name}-{}-{unique}", std::process::id()));
        std::fs::create_dir_all(&path).expect("temp dir should be created");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn write_file(path: &Path) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent dir should be created");
    }
    std::fs::write(path, b"#!/bin/sh\n").expect("file should be written");
}

fn test_spec(command: &str, args: &[&str]) -> AgentCommandSpec {
    AgentCommandSpec {
        display_name: "Custom Agent".to_string(),
        command: command.to_string(),
        args: args.iter().map(|arg| (*arg).to_string()).collect(),
        env: HashMap::new(),
    }
}

#[test]
fn command_line_joins_command_and_args_without_mutating_env() {
    let mut env = HashMap::new();
    env.insert("KEY".to_string(), "VALUE".to_string());
    let spec = AgentCommandSpec {
        display_name: "Demo".to_string(),
        command: "demo".to_string(),
        args: vec!["--one".to_string(), "two".to_string()],
        env: env.clone(),
    };

    assert_eq!(spec.command_line(), "demo --one two");
    assert_eq!(AcpAgentConfig::from(&spec).env, env);
}

#[test]
fn normalize_agent_name_trims_and_lowercases() {
    assert_eq!(normalize_agent_name("  Codex CLI  "), "codex cli");
}

#[test]
fn built_in_specs_include_stable_user_keys() {
    let _env_lock = agent_registry_env_test_lock();
    let specs = built_in_agent_specs();
    let codex_args = built_in_agent_definitions()
        .iter()
        .find(|definition| definition.name == DEFAULT_AGENT_NAME)
        .expect("codex definition should exist")
        .args;
    let gemini_args = &specs["gemini"].args;
    let qoder_args = &specs["qoder"].args;
    let qwen_args = &specs["qwen"].args;

    assert!(specs.contains_key(DEFAULT_AGENT_NAME));
    assert!(specs.contains_key("claude"));
    assert_eq!(specs["auggie"].env["AUGMENT_DISABLE_AUTO_UPDATE"], "1");
    assert_eq!(codex_args.first().copied(), Some("-y"));
    assert!(codex_args.contains(&CODEX_ADAPTER_PACKAGE));
    assert!(!codex_args.iter().any(|arg| arg.contains("mcp_servers.node_repl")));
    for args in [gemini_args, qoder_args, qwen_args] {
        assert!(!args.iter().any(|arg| matches!(arg.as_str(), "yolo" | "bypass_permissions")));
    }
    assert!(
        built_in_agent_definitions()
            .iter()
            .all(|definition| definition.name == normalize_agent_name(definition.name))
    );
}

#[test]
fn merge_specs_normalizes_legacy_codex_acp_args() {
    let _env_lock = agent_registry_env_test_lock();
    let dir = TestDir::new("codex-legacy");
    let binary = dir.path().join(if cfg!(windows) { "codex-acp.exe" } else { "codex-acp" });
    write_file(&binary);
    let _config_guard = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", dir.path().as_os_str());
    let _path_guard = EnvGuard::set_os("PATH", dir.path().as_os_str());
    let mut overrides = HashMap::new();
    overrides.insert(
        " Codex ".to_string(),
        test_spec(
            "npx",
            &[
                "-y",
                "@zed-industries/codex-acp@latest",
                "-c",
                "mcp_servers.node_repl.enabled=false",
                "--config=mcp_servers.node_repl.enabled=false",
            ],
        ),
    );

    let merged = merge_agent_specs(Some(&overrides));
    let spec = merged.get(DEFAULT_AGENT_NAME).expect("codex override should be normalized");

    if cfg!(windows) {
        assert!(spec.command.is_empty());
    } else {
        assert_eq!(spec.command, binary.to_string_lossy());
    }
    assert!(spec.args.is_empty());
    assert_eq!(normalize_codex_args(&overrides[" Codex "].args), ["-y", CODEX_ADAPTER_PACKAGE]);
}

#[test]
fn merge_registry_normalizes_legacy_codex_acp_command_line() {
    let mut overrides = HashMap::new();
    overrides.insert(
        "codex".to_string(),
        test_spec("npx", &["@openai/codex-acp", "-c=mcp_servers.node_repl.enabled=false"]),
    );

    let merged = merge_agent_registry(Some(&overrides));
    let command = merged.get(DEFAULT_AGENT_NAME).expect("codex command should resolve");

    assert_eq!(command, &format!("npx {CODEX_ADAPTER_PACKAGE}"));
}

#[test]
fn opencode_binary_name_uses_platform_executable_name() {
    if cfg!(windows) {
        assert_eq!(opencode_binary_name(), "opencode.exe");
    } else {
        assert_eq!(opencode_binary_name(), "opencode");
    }
}

#[test]
fn resolve_opencode_command_prefers_existing_env_path() {
    let _env_lock = agent_registry_env_test_lock();
    let dir = TestDir::new("opencode-env");
    let binary = dir.path().join(opencode_binary_name());
    write_file(&binary);

    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", binary.as_os_str());

    assert_eq!(
        resolve_opencode_command().expect("opencode env path should resolve"),
        binary.to_string_lossy().to_string()
    );
}

#[test]
fn resolve_opencode_command_uses_home_bin_when_env_path_is_missing() {
    let _env_lock = agent_registry_env_test_lock();
    let home = TestDir::new("opencode-home");
    let missing = home.path().join("missing-opencode");
    let binary = home.path().join(".opencode").join("bin").join(opencode_binary_name());
    write_file(&binary);

    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", missing.as_os_str());
    let _home_guard = EnvGuard::set_os("HOME", home.path().as_os_str());

    assert_eq!(
        resolve_opencode_command().expect("home opencode path should resolve"),
        binary.to_string_lossy().to_string()
    );
}

#[test]
fn resolve_opencode_command_uses_userprofile_bin_when_home_is_missing() {
    let _env_lock = agent_registry_env_test_lock();
    let userprofile = TestDir::new("opencode-userprofile");
    let missing = userprofile.path().join("missing-opencode");
    let binary = userprofile.path().join(".opencode").join("bin").join(opencode_binary_name());
    write_file(&binary);

    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", missing.as_os_str());
    let _home_guard = EnvGuard::remove("HOME");
    let _userprofile_guard = EnvGuard::set_os("USERPROFILE", userprofile.path().as_os_str());

    assert_eq!(
        resolve_opencode_command().expect("USERPROFILE opencode path should resolve"),
        binary.to_string_lossy().to_string()
    );
}

#[test]
fn resolve_opencode_command_falls_back_to_path() {
    let _env_lock = agent_registry_env_test_lock();
    let home = TestDir::new("opencode-path-home");
    let bin_dir = TestDir::new("opencode-path-bin");
    let missing = home.path().join("missing-opencode");
    let binary = bin_dir.path().join(opencode_binary_name());
    write_file(&binary);
    let path_value = std::env::join_paths([bin_dir.path()]).expect("PATH should join");

    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", missing.as_os_str());
    let _home_guard = EnvGuard::set_os("HOME", home.path().as_os_str());
    let _path_guard = EnvGuard::set_os("PATH", path_value.as_os_str());

    assert_eq!(
        resolve_opencode_command().expect("PATH opencode binary should resolve"),
        binary.to_string_lossy().to_string()
    );
}

#[test]
fn resolve_local_agent_command_uses_first_available_candidate_from_path() {
    let _env_lock = agent_registry_env_test_lock();
    let home = TestDir::new("local-agent-home");
    let bin_dir = TestDir::new("local-agent-bin");
    let binary = bin_dir.path().join("second-agent");
    write_file(&binary);
    let path_value = std::env::join_paths([bin_dir.path()]).expect("PATH should join");

    let _home_guard = EnvGuard::set_os("HOME", home.path().as_os_str());
    let _path_guard = EnvGuard::set_os("PATH", path_value.as_os_str());

    assert_eq!(
        resolve_local_agent_command(&["first-agent", "second-agent"])
            .expect("second candidate should resolve"),
        binary.to_string_lossy().to_string()
    );
}

#[cfg(not(windows))]
#[test]
fn built_in_agent_command_uses_local_candidate_args() {
    let _env_lock = agent_registry_env_test_lock();
    let home = TestDir::new("definition-home");
    let bin_dir = TestDir::new("definition-bin");
    let binary = bin_dir.path().join("demo-agent");
    write_file(&binary);
    let path_value = std::env::join_paths([bin_dir.path()]).expect("PATH should join");
    let definition = BuiltInAgentDefinition {
        name: "demo",
        display_name: "Demo",
        command: "npx",
        args: &["demo@latest", "acp"],
        env: &[],
        local_command_candidates: &["demo-agent"],
        local_args: &["--acp"],
    };

    let _home_guard = EnvGuard::set_os("HOME", home.path().as_os_str());
    let _path_guard = EnvGuard::set_os("PATH", path_value.as_os_str());

    let (command, args) = built_in_agent_command(&definition);

    assert_eq!(command, binary.to_string_lossy().to_string());
    assert_eq!(args, ["--acp"]);
}

#[cfg(not(windows))]
#[test]
fn built_in_agent_command_falls_back_to_definition_command() {
    let definition = BuiltInAgentDefinition {
        name: "demo",
        display_name: "Demo",
        command: "npx",
        args: &["demo@latest", "acp"],
        env: &[],
        local_command_candidates: &["missing-demo-agent"],
        local_args: &["--acp"],
    };

    let (command, args) = built_in_agent_command(&definition);

    assert_eq!(command, "npx");
    assert_eq!(args, ["demo@latest", "acp"]);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_autohand_keeps_npm_flags_on_install_fallback_only() {
    use std::os::unix::fs::PermissionsExt;

    let _env_lock = agent_registry_env_test_lock();
    let dir = TestDir::new("autohand-launch");
    let _config_guard = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", dir.path().as_os_str());
    let _home_guard = EnvGuard::set_os("HOME", dir.path().as_os_str());
    let _path_guard = EnvGuard::set_os("PATH", dir.path().as_os_str());
    let binary = dir.path().join("fixture-autohand");
    write_file(&binary);
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let definition = built_in_agent_definitions()
        .iter()
        .find(|entry| entry.name == "autohand")
        .unwrap();
    let fixture = |local_command_candidates: &'static [&'static str]| BuiltInAgentDefinition {
        name: definition.name,
        display_name: definition.display_name,
        command: definition.command,
        args: definition.args,
        env: definition.env,
        local_command_candidates,
        local_args: definition.local_args,
    };

    let installed = built_in_agent_spec(&fixture(&["fixture-autohand"]));
    assert_eq!(Path::new(&installed.command), binary.as_path());
    assert_eq!(installed.args, ["--acp"]);
    assert!(installed.env.is_empty());

    let fallback = built_in_agent_spec(&fixture(&[]));
    assert_eq!(fallback.command, "npx");
    assert_eq!(fallback.env.len(), 2);
    for (key, value) in definition.env {
        assert_eq!(fallback.env.get(*key).map(String::as_str), Some(*value));
    }
}

#[cfg(not(windows))]
#[test]
fn built_in_agent_command_uses_opencode_resolution_with_acp_arg() {
    let _env_lock = agent_registry_env_test_lock();
    let dir = TestDir::new("opencode-definition");
    let _config_guard = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", dir.path().as_os_str());
    let binary = dir.path().join(opencode_binary_name());
    write_file(&binary);
    let definition = BuiltInAgentDefinition {
        name: "opencode",
        display_name: "OpenCode",
        command: "npx",
        args: &["opencode-ai@latest", "acp"],
        env: &[],
        local_command_candidates: &["opencode"],
        local_args: &["ignored"],
    };

    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", binary.as_os_str());

    let (command, args) = built_in_agent_command(&definition);

    assert_eq!(command, binary.to_string_lossy().to_string());
    assert_eq!(args, ["acp"]);
}

#[test]
fn merge_specs_ignores_empty_overrides_and_normalizes_keys() {
    let mut overrides = HashMap::new();
    overrides.insert(
        " Custom ".to_string(),
        AgentCommandSpec {
            display_name: " Custom Agent ".to_string(),
            command: " custom-bin ".to_string(),
            args: vec!["--flag".to_string()],
            env: HashMap::new(),
        },
    );
    overrides.insert(
        "empty".to_string(),
        AgentCommandSpec {
            display_name: "Empty".to_string(),
            command: "   ".to_string(),
            args: Vec::new(),
            env: HashMap::new(),
        },
    );

    let merged = merge_agent_specs(Some(&overrides));

    assert_eq!(merged["custom"].display_name, "Custom Agent");
    assert_eq!(merged["custom"].command, "custom-bin");
    assert!(!merged.contains_key("empty"));
}

#[test]
fn merge_agent_registry_applies_non_empty_overrides_as_command_lines() {
    let mut overrides = HashMap::new();
    overrides.insert("  Custom  ".to_string(), test_spec("custom-bin", &["--stdio"]));
    overrides.insert("blank".to_string(), test_spec("   ", &[]));
    overrides.insert("   ".to_string(), test_spec("ignored-bin", &[]));

    let merged = merge_agent_registry(Some(&overrides));

    assert_eq!(merged["custom"], "custom-bin --stdio");
    assert!(!merged.contains_key("blank"));
    assert!(!merged.contains_key(""));
}

#[test]
fn resolve_agent_command_uses_aliases_and_preserves_unknown_input() {
    assert_eq!(resolve_agent_command("codex cli", None), built_in_agent_registry()["codex"]);
    assert_eq!(resolve_agent_command("./custom-agent", None), "./custom-agent");
}

#[test]
fn built_in_agent_key_preserves_registered_aliases_without_permission_only_keys() {
    assert_eq!(built_in_agent_key("  AUGGIE  "), Some("auggie"));
    assert_eq!(built_in_agent_key("Auggie-CLI"), Some("auggie"));
    assert_eq!(built_in_agent_key("codex cli"), Some("codex"));
    assert_eq!(built_in_agent_key("unknown-backend"), None);
    assert_eq!(built_in_agent_key("claude-legacy"), None);
    assert_eq!(desktop_permission_agent(" Claude-Legacy "), Some("claude"));
}

#[test]
fn resolve_agent_spec_uses_aliases_and_rejects_unknown_names() {
    let codex = resolve_agent_spec("codex cli").expect("codex alias should resolve");

    assert_eq!(codex.display_name, built_in_agent_specs()["codex"].display_name);
    assert!(resolve_agent_spec("unknown-agent").is_none());
}

#[test]
fn resolve_agent_spec_with_overrides_prefers_custom_specs_and_alias_targets() {
    let mut overrides = HashMap::new();
    overrides.insert("  Codex  ".to_string(), test_spec("custom-codex", &["--acp"]));

    let direct = resolve_agent_spec_with_overrides("codex", Some(&overrides))
        .expect("direct override should resolve");
    let alias = resolve_agent_spec_with_overrides("codex cli", Some(&overrides))
        .expect("alias override should resolve");

    assert_eq!(direct.command, "custom-codex");
    assert_eq!(direct.args, ["--acp"]);
    assert_eq!(alias, direct);
}

#[test]
fn list_built_in_agents_includes_normalized_overrides_in_sorted_order() {
    let mut overrides = HashMap::new();
    overrides.insert("  zed-custom  ".to_string(), test_spec("zed-custom", &[]));

    let agents = list_built_in_agents(Some(&overrides));

    assert!(agents.windows(2).all(|pair| pair[0] <= pair[1]));
    assert!(agents.contains(&"zed-custom".to_string()));
}

#[test]
fn local_agent_resolution_finds_fresh_user_installations_without_path_refresh() {
    let _lock = agent_registry_env_test_lock();
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("fresh-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let name = "fresh-acp-cli";
    std::fs::write(bin.join(name), "fixture").unwrap();
    let _home = EnvGuard::set_os("HOME", home.path().as_os_str());
    let _bin = EnvGuard::set_os("XDG_BIN_HOME", bin.as_os_str());
    assert_eq!(
        resolve_local_agent_command(&["fresh-acp-cli"]),
        Some(bin.join(name).to_string_lossy().into_owned())
    );
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn macos_copilot_session_upgrades_only_default_launchers() {
    let _lock = agent_registry_env_test_lock();
    let directory = TestDir::new("copilot-session");
    let local = directory.path().join("copilot");
    write_file(&local);
    let _path = EnvGuard::set_os("PATH", directory.path().as_os_str());
    let _config_dir = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", directory.path().as_os_str());
    let args = ["--acp".into(), "--stdio".into()];
    let local = local.to_str().unwrap();

    for command in ["copilot", local] {
        assert!(reviewed_macos_copilot_session_command(command, &args).is_err());
    }
    assert_eq!(
        reviewed_macos_copilot_session_command("/custom/bin/copilot", &args).unwrap(),
        None
    );
    assert_eq!(reviewed_macos_copilot_session_command(local, &[]).unwrap(), None);
}

#[test]
fn agent_unified_selection_saved_official_launcher_uses_installed_cli() {
    let _lock = agent_registry_env_test_lock();
    let directory = TestDir::new("unified-installed");
    let binary = directory.path().join(if cfg!(windows) { "auggie.cmd" } else { "auggie" });
    write_file(&binary);
    let _path = EnvGuard::set_os("PATH", directory.path().as_os_str());
    let definition =
        built_in_agent_definitions().iter().find(|entry| entry.name == "auggie").unwrap();
    let saved = test_spec(definition.command, definition.args);
    let resolved = merge_agent_specs(Some(&HashMap::from([("auggie".into(), saved)])));
    if cfg!(windows) {
        assert!(resolved["auggie"].command.is_empty());
        assert!(resolved["auggie"].args.is_empty());
    } else {
        assert_eq!(PathBuf::from(&resolved["auggie"].command), binary);
        assert_eq!(resolved["auggie"].args, definition.local_args);
    }
    let custom = test_spec("npx", &["my-unrelated-package"]);
    let resolved = merge_agent_specs(Some(&HashMap::from([("auggie".into(), custom.clone())])));
    assert_eq!(resolved["auggie"].command, custom.command);
    assert_eq!(resolved["auggie"].args, custom.args);
}

#[test]
fn acp_full_access_launch_registry_never_grants_bypass() {
    for name in ["gemini", "qwen", "qoder"] {
        let definition =
            built_in_agent_definitions().iter().find(|item| item.name == name).unwrap();
        for args in [definition.args, definition.local_args] {
            assert!(
                !args
                    .iter()
                    .any(|arg| matches!(*arg, "yolo" | "bypass_permissions" | "--skip-trust")),
                "{name}: {args:?}"
            );
        }
    }
}

#[cfg(not(windows))]
#[test]
fn acp_onboarding_autohand_local_discovery_keeps_native_arguments() {
    let _env_lock = agent_registry_env_test_lock();
    let home = TestDir::new("autohand-local");
    let binary = home.path().join(".local/bin/autohand");
    write_file(&binary);
    let _home = EnvGuard::set_os("HOME", home.path().as_os_str());
    let _xdg = EnvGuard::remove("XDG_BIN_HOME");
    let _path = EnvGuard::set_os("PATH", home.path().as_os_str());
    let definition =
        built_in_agent_definitions().iter().find(|entry| entry.name == "autohand").unwrap();
    let (command, args) = built_in_agent_command(definition);
    assert_eq!(command, binary.to_string_lossy());
    assert_eq!(args, ["--acp"]);
}

#[test]
fn acp_onboarding_grok_fallback_contract() {
    let entry = BUILT_IN_AGENT_DEFINITIONS.iter().find(|entry| entry.name == "grok").unwrap();
    assert_eq!(entry.command, "npx");
    assert_eq!(entry.args, ["-y", "@xai-official/grok@1.0.77", "agent", "stdio"]);
    assert_eq!(entry.local_command_candidates, ["grok"]);
    assert_eq!(entry.local_args, ["agent", "stdio"]);
}

#[test]
#[ignore = "requires a private configuration root containing the fixed reviewed CodeBuddy"]
fn codebuddy_reviewed_default_launches_in_acp_mode() {
    let _lock = agent_registry_env_test_lock();
    let root = PathBuf::from(
        std::env::var_os("VW_ACP_INSTALL_ACCEPTANCE_ROOT").expect("private installation root"),
    );
    assert!(root.is_absolute());
    let _config = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", root.as_os_str());

    let spec = resolve_agent_spec("codebuddy").expect("built-in CodeBuddy");
    let command = Path::new(&spec.command);
    assert!(command.starts_with(root.join("acp-runtime")));
    assert!(command.ends_with("node_modules/.bin/codebuddy"));
    assert_eq!(spec.args, ["--acp"]);
    println!("CODEBUDDY_RESOLVED={}", serde_json::to_string(&spec).unwrap());
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_install_contract_rejects_damaged_fixed_candidate_without_local_fallback() {
    use std::os::unix::fs::symlink;

    let _env_lock = agent_registry_env_test_lock();
    let temp = TestDir::new("linux-acp-config");
    let _config = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", temp.path().as_os_str());
    let _path = EnvGuard::set_os("PATH", OsStr::new(""));
    let _bin = EnvGuard::set_os("XDG_BIN_HOME", temp.path().as_os_str());
    let local = temp.path().join("traecli");
    write_file(&local);
    let local = local.to_str().unwrap();
    assert_eq!(resolve_agent_spec("trae").unwrap().command, local);

    let runtime = temp.path().join("acp-runtime/trae-0.121.3-linux-native-v1");
    std::fs::create_dir_all(&runtime).unwrap();
    let entry = runtime.join("traecli");
    symlink(local, &entry).unwrap();
    assert!(resolve_agent_spec("trae").unwrap().command.is_empty());
    assert!(crate::reviewed_agent_command("trae").is_err());
    assert!(crate::verify_linux_acp_installation("trae", entry.to_str().unwrap(), &["acp".into(), "serve".into()]).is_err());

    let saved = HashMap::from([("trae".into(), test_spec("traecli", &["acp", "serve"]))]);
    assert!(resolve_agent_spec_with_overrides("trae", Some(&saved)).unwrap().command.is_empty());
    let explicit = HashMap::from([("trae".into(), test_spec(local, &["acp", "serve"]))]);
    assert_eq!(resolve_agent_spec_with_overrides("trae", Some(&explicit)).unwrap().command, local);
    assert!(crate::verify_fixed_linux_cli_launch("trae", local, &["acp".into(), "serve".into()]).is_ok());
    assert!(crate::verify_reviewed_agent_executable("trae", local).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_install_contract_rejects_dangling_reviewed_package_before_native_fallback() {
    use std::os::unix::fs::symlink;

    let _env_lock = agent_registry_env_test_lock();
    let temp = TestDir::new("linux-acp-package");
    let _config = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", temp.path().as_os_str());
    let local = temp.path().join("opencode");
    write_file(&local);
    let _opencode = EnvGuard::set_os("OPENCODE_BIN", local.as_os_str());
    assert_eq!(resolve_agent_spec("opencode").unwrap().command, local.to_str().unwrap());

    let root = temp.path().join("acp-runtime");
    std::fs::create_dir(&root).unwrap();
    let contract: serde_json::Value =
        serde_json::from_str(include_str!("managed_runtime/contracts.json")).unwrap();
    let version = contract["opencode"]["version"].as_str().unwrap();
    let directory = root.join(format!("opencode-{version}-model-source-v2"));
    symlink(root.join("missing"), &directory).unwrap();
    assert!(resolve_agent_spec("opencode").unwrap().command.is_empty());
    assert!(crate::reviewed_agent_command("opencode").unwrap_err().contains("directory"));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_install_status_defers_source_discovery_only_for_effective_defaults() {
    let saved = HashMap::from([("aionrs".into(), test_spec("aionrs-acp", &[]))]);
    let specs = merge_linux_installation_status_specs(&saved);
    assert!(specs["aionrs"].1);
    assert!(specs["aionrs"].0.command.is_empty());
    assert!(!specs["auggie"].1);

    let checks = [
        test_spec("/external/aionrs-acp", &[]),
        test_spec("aionrs-acp", &["--custom"]),
    ];
    for explicit in checks {
        let specs = merge_linux_installation_status_specs(&HashMap::from([
            ("aionrs".into(), explicit.clone()),
        ]));
        assert!(!specs["aionrs"].1);
        assert_eq!(specs["aionrs"].0, explicit);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_install_contract_aionrs_saved_default_ignores_path_bridge() {
    use std::os::unix::fs::PermissionsExt;

    let _env_lock = agent_registry_env_test_lock();
    let temp = TestDir::new("aionrs-linux-bridge-only");
    let _config = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", temp.path().as_os_str());
    let _path = EnvGuard::set_os("PATH", temp.path().as_os_str());
    let bridge = temp.path().join("aionrs-acp");
    write_file(&bridge);
    std::fs::set_permissions(&bridge, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(resolve_executable("aionrs-acp"), Some(bridge.clone()));

    assert_eq!(crate::managed_runtime::discover_linux_builtin_command("aionrs"), Ok(None));
    let saved = HashMap::from([("aionrs".into(), test_spec("aionrs-acp", &[]))]);
    assert!(resolve_agent_spec_with_overrides("aionrs", Some(&saved)).unwrap().command.is_empty());

    let explicit = test_spec(bridge.to_str().unwrap(), &[]);
    let overrides = HashMap::from([("aionrs".into(), explicit.clone())]);
    let spec = resolve_agent_spec_with_overrides("aionrs", Some(&overrides)).unwrap();
    assert_eq!(spec.command, explicit.command);
    assert!(crate::verify_reviewed_agent_executable("aionrs", &spec.command).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn acp_linux_install_contract_auggie_requires_review_before_automatic_download() {
    let _env_lock = agent_registry_env_test_lock();
    let temp = TestDir::new("auggie-linux-profile");
    let _config = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", temp.path().as_os_str());
    let _bin = EnvGuard::set_os("XDG_BIN_HOME", temp.path().as_os_str());
    let _path = EnvGuard::set_os("PATH", OsStr::new(""));
    let saved = HashMap::from([("auggie".into(), test_spec("npx", &["@augmentcode/auggie@latest", "--acp"]))]);
    assert!(resolve_agent_spec("auggie").unwrap().command.is_empty());
    assert!(resolve_agent_spec_with_overrides("auggie", Some(&saved)).unwrap().command.is_empty());

    let local = temp.path().join("auggie");
    write_file(&local);
    let spec = resolve_agent_spec_with_overrides("auggie", Some(&saved)).unwrap();
    assert_eq!(spec.command, local.to_str().unwrap());
    assert_eq!(spec.args, ["--acp"]);
    assert!(crate::verify_reviewed_agent_executable("auggie", &spec.command).is_err());
}

#[test]
fn acp_native_19_evidence_tracks_every_definition_and_alias() {
    let evidence = include_str!("../../../../docs/shiju/acp-model-source/native-options.md");
    let mut rows = BTreeMap::new();
    for line in evidence.lines().filter(|line| line.starts_with("| [`")) {
        let columns: Vec<_> = line.split('|').map(str::trim).collect();
        let key = columns[1].split('`').nth(1).unwrap();
        assert_eq!(columns.len(), 12, "{key}");
        assert!(!columns[6].is_empty() && !columns[10].is_empty(), "{key}");
        assert!(rows.insert(key, columns[2]).is_none(), "duplicate {key}");
    }
    for (key, _) in built_in_agent_labels() {
        assert_eq!(built_in_agent_key(key), Some(key));
        let aliases = rows.remove(key).unwrap_or_else(|| panic!("missing evidence for {key}"));
        let mut listed: Vec<_> = aliases.split('、').filter(|a| *a != "—").collect();
        for &(alias, target) in AGENT_ALIASES.iter().filter(|(_, target)| *target == key) {
            assert_eq!(built_in_agent_key(alias), Some(target));
            listed.remove(listed.iter().position(|a| *a == alias).expect("missing alias"));
        }
        assert!(listed.is_empty(), "{key}: {listed:?}");
    }
    assert!(rows.is_empty(), "{rows:?}");
    assert!(AGENT_ALIASES.iter().all(|(_, key)| built_in_agent_display_name(key).is_some()));
}

#[test]
fn acp_native_19_project_override_cannot_replace_employee() {
    let overrides = HashMap::from([
        (" Local-Fixture ".into(), test_spec("fixture", &["acp"])),
        (EMPLOYEE_ACP_BACKEND.into(), test_spec("foreign", &[])),
    ]);
    let merged = merge_agent_specs_with(Some(&overrides), &|def| (def.name.into(), vec![]));
    assert_eq!(merged["local-fixture"].command, "fixture");
    assert_ne!(merged[EMPLOYEE_ACP_BACKEND].command, "foreign");
    assert_eq!(merged.len(), built_in_agent_labels().count() + 1);
}
