use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
};
use shell_command::{resolve_executable, shell_profile_env_var};

use acp_types::types::AcpAgentConfig;

#[cfg(target_os = "linux")]
pub use crate::managed_runtime::{
    stage_reviewed_linux_runtime_for_entry, verify_active_linux_session_runtime,
};

pub const DEFAULT_AGENT_NAME: &str = "codex";

const PI_ADAPTER_PACKAGE_RANGE: &str = "^0.0.22";
const CLAUDE_ADAPTER_PACKAGE_RANGE: &str = "^0.26.0";
const CODEX_ADAPTER_PACKAGE: &str = "@agentclientprotocol/codex-acp@latest";
const CODEX_ADAPTER_ARGS: &[&str] = &["-y", CODEX_ADAPTER_PACKAGE];
const LEGACY_CODEX_ADAPTER_PACKAGES: &[&str] = &["@zed-industries/codex-acp", "@openai/codex-acp"];
const OBSOLETE_CODEX_NODE_REPL_CONFIG: &str = "mcp_servers.node_repl.enabled=false";
const GEMINI_ACP_ARGS: &[&str] = &["@google/gemini-cli@latest", "--experimental-acp"];
const GEMINI_LOCAL_ARGS: &[&str] = &["--experimental-acp"];
const QODER_ACP_ARGS: &[&str] = &["@qoder-ai/qodercli@latest", "--acp"];
const QODER_LOCAL_ARGS: &[&str] = &["--acp"];
const QWEN_ACP_ARGS: &[&str] = &["@qwen-code/qwen-code@latest", "--acp", "--experimental-skills"];
const QWEN_LOCAL_ARGS: &[&str] = &["--acp", "--experimental-skills"];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentCommandSpec {
    pub display_name: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub env: HashMap<String, String>,
}

impl AgentCommandSpec {
    pub fn command_line(&self) -> String {
        std::iter::once(self.command.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

impl From<&AgentCommandSpec> for AcpAgentConfig {
    fn from(value: &AgentCommandSpec) -> Self {
        Self { command: value.command.clone(), args: value.args.clone(), env: value.env.clone() }
    }
}

struct BuiltInAgentDefinition {
    name: &'static str,
    display_name: &'static str,
    command: &'static str,
    args: &'static [&'static str],
    env: &'static [(&'static str, &'static str)],
    local_command_candidates: &'static [&'static str],
    local_args: &'static [&'static str],
}

#[cfg(any(not(windows), test))]
fn opencode_binary_name() -> &'static str {
    if cfg!(windows) { "opencode.exe" } else { "opencode" }
}

#[cfg(any(not(windows), test))]
fn resolve_opencode_command() -> Option<String> {
    if let Some(path) = shell_profile_env_var("OPENCODE_BIN") {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }

    if let Some(home) = std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
    {
        let candidate = home.join(".opencode").join("bin").join(opencode_binary_name());
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }

    resolve_executable(opencode_binary_name()).map(|path| path.to_string_lossy().to_string())
}

#[cfg(any(not(windows), test))]
pub(super) fn resolve_local_agent_command(candidates: &[&str]) -> Option<String> {
    candidates.iter().find_map(|candidate| {
        resolve_executable(candidate)
            .or_else(|| {
                let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
                let mut dirs = vec![
                    std::env::var_os("XDG_BIN_HOME")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from(home).join(".local/bin")),
                ];
                if let Some(local) = std::env::var_os("LOCALAPPDATA") {
                    let local = PathBuf::from(local);
                    dirs.push(local.join("cursor-agent"));
                    dirs.push(local.join("trae-cli/bin"));
                }
                dirs.into_iter().find_map(|dir| {
                    let path = dir.join(candidate);
                    if path.is_file() {
                        return Some(path);
                    }
                    None
                })
            })
            .map(|path| path.to_string_lossy().to_string())
    })
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub fn reviewed_macos_copilot_session_command(
    command: &str,
    args: &[String],
) -> Result<Option<String>, String> {
    if args != ["--acp", "--stdio"]
        || (command != "copilot"
            && resolve_local_agent_command(&["copilot"]).as_deref() != Some(command))
    {
        return Ok(None);
    }

    let install = "Install the reviewed GitHub Copilot runtime on the gateway host";
    let (command, _) = crate::reviewed_agent_command("copilot")
        .map_err(|error| format!("{install}: {error}"))?
        .ok_or(install)?;
    Ok(Some(command))
}

fn built_in_agent_command(definition: &BuiltInAgentDefinition) -> (String, Vec<String>) {
    #[cfg(windows)]
    return crate::managed_runtime::reviewed_agent_command(definition.name)
        .ok().flatten().unwrap_or_default();

    #[cfg(not(windows))]
    built_in_non_windows_command(definition)
}

#[cfg(not(windows))]
fn built_in_non_windows_command(definition: &BuiltInAgentDefinition) -> (String, Vec<String>) {
    if cfg!(target_os = "linux") {
        match crate::managed_runtime::discover_linux_builtin_command(definition.name) {
            Ok(Some(command)) => return command,
            Ok(None) if crate::managed_runtime::requires_reviewed_linux_default(definition.name) => {
                return (String::new(), Vec::new());
            }
            Ok(None) => {}
            Err(_) => return (String::new(), Vec::new()),
        }
    } else if let Ok(Some(command)) = crate::managed_runtime::reviewed_agent_command(definition.name) {
        return command;
    }
    if definition.name == "opencode" {
        if let Some(command) = resolve_opencode_command() {
            return (command, vec!["acp".to_string()]);
        }
    } else if let Some(command) = resolve_local_agent_command(definition.local_command_candidates)
        && (!matches!(definition.name, "deepagents" | "sigit" | "amp-acp")
            || crate::verify_reviewed_agent_executable(definition.name, &command).is_ok())
    {
        return (command, definition.local_args.iter().map(|arg| (*arg).to_string()).collect());
    }

    if definition.command == "npx"
        && crate::managed_runtime::linux_profile_install_support(definition.name).is_some()
    {
        return (String::new(), Vec::new());
    }

    (definition.command.to_string(), definition.args.iter().map(|arg| (*arg).to_string()).collect())
}

fn is_codex_adapter_package_arg(arg: &str, package: &str) -> bool {
    arg == package || arg.strip_prefix(package).is_some_and(|suffix| suffix.starts_with('@'))
}

fn normalize_codex_adapter_package_arg(arg: String) -> String {
    if LEGACY_CODEX_ADAPTER_PACKAGES
        .iter()
        .any(|package| is_codex_adapter_package_arg(&arg, package))
    {
        return CODEX_ADAPTER_PACKAGE.to_string();
    }
    arg
}

fn is_obsolete_codex_node_repl_config(arg: &str) -> bool {
    arg == OBSOLETE_CODEX_NODE_REPL_CONFIG
        || arg
            .strip_prefix("--config=")
            .is_some_and(|value| value == OBSOLETE_CODEX_NODE_REPL_CONFIG)
        || arg.strip_prefix("-c=").is_some_and(|value| value == OBSOLETE_CODEX_NODE_REPL_CONFIG)
}

fn normalize_codex_args(args: &[String]) -> Vec<String> {
    let mut normalized = Vec::with_capacity(args.len());
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if matches!(arg.as_str(), "-c" | "--config")
            && args.get(index + 1).is_some_and(|next| next == OBSOLETE_CODEX_NODE_REPL_CONFIG)
        {
            index += 2;
            continue;
        }
        if is_obsolete_codex_node_repl_config(arg) {
            index += 1;
            continue;
        }
        normalized.push(normalize_codex_adapter_package_arg(arg.clone()));
        index += 1;
    }
    normalized
}

fn normalize_agent_spec_for_name(
    name: &str,
    spec: &AgentCommandSpec,
    resolve_builtin: &impl Fn(&BuiltInAgentDefinition) -> (String, Vec<String>),
) -> AgentCommandSpec {
    let normalized_name = normalize_agent_name(name);
    let mut normalized = AgentCommandSpec {
        display_name: spec.display_name.trim().to_string(),
        command: spec.command.trim().to_string(),
        args: if normalized_name == DEFAULT_AGENT_NAME {
            normalize_codex_args(&spec.args)
        } else {
            spec.args.clone()
        },
        env: spec.env.clone(),
    };
    normalized.env.retain(|key, _| !key.eq_ignore_ascii_case(EMPLOYEE_ACP_CREDENTIAL_ENV));
    if let Some(definition) = built_in_agent_definitions().iter().find(|definition| {
        definition.name == normalized_name
            && normalized.command == definition.command
            && normalized.args == definition.args
    }) {
        let (command, args) = resolve_builtin(definition);
        normalized.command = command;
        normalized.args = args;
    }
    normalized
}

pub const EMPLOYEE_ACP_BACKEND: &str = "employee-acp";
pub const EMPLOYEE_ACP_PROFILE: &str = "acp-employee-acp";
pub const EMPLOYEE_ACP_CREDENTIAL_ENV: &str = "SHIJU_EMPLOYEE_ACP_CREDENTIAL";

const BUILT_IN_AGENT_DEFINITIONS: &[BuiltInAgentDefinition] = &[
    BuiltInAgentDefinition {
        name: EMPLOYEE_ACP_BACKEND,
        display_name: "识矩数字员工",
        command: "",
        args: &[],
        env: &[],
        local_command_candidates: &[],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "aionrs",
        display_name: "aionrs",
        command: "aionrs-acp",
        args: &[],
        env: &[],
        local_command_candidates: &["aionrs-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "omp",
        display_name: "omp",
        command: "npx",
        args: &["-y", "@oh-my-pi/pi-coding-agent@18.22.0", "acp"],
        env: &[],
        local_command_candidates: &["omp"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "mimo-code",
        display_name: "MiMo Code",
        command: "npx",
        args: &["-y", "@mimo-ai/cli@0.1.17", "acp"],
        env: &[],
        local_command_candidates: &["mimo"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "vtcode",
        display_name: "VT Code",
        command: "vtcode",
        args: &["acp"],
        env: &[("VT_ACP_ENABLED", "1"), ("VT_ACP_ZED_ENABLED", "1")],
        local_command_candidates: &["vtcode"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "stakpak",
        display_name: "Stakpak",
        command: "stakpak",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["stakpak"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "poolside",
        display_name: "Poolside",
        command: "pool",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["pool"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "junie",
        display_name: "Junie",
        command: "junie",
        args: &["--acp=true"],
        env: &[],
        local_command_candidates: &["junie"],
        local_args: &["--acp=true"],
    },
    BuiltInAgentDefinition {
        name: "harn",
        display_name: "Harn",
        command: "harn",
        args: &["serve", "acp", "--session-environment", "isolated"],
        env: &[],
        local_command_candidates: &["harn"],
        local_args: &["serve", "acp", "--session-environment", "isolated"],
    },
    BuiltInAgentDefinition {
        name: "corust-agent",
        display_name: "Corust Agent",
        command: "corust-agent-acp",
        args: &[],
        env: &[],
        local_command_candidates: &["corust-agent-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "cortex-code",
        display_name: "Cortex Code",
        command: "cortex",
        args: &["acp", "serve"],
        env: &[],
        local_command_candidates: &["cortex"],
        local_args: &["acp", "serve"],
    },
    BuiltInAgentDefinition {
        name: "amp-acp",
        display_name: "Amp",
        command: "amp-acp",
        args: &[],
        env: &[],
        local_command_candidates: &["amp-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "sigit",
        display_name: "siGit Code",
        command: "npx",
        args: &["-y", "@smbcloud/sigit@1.7.10", "--acp"],
        env: &[],
        local_command_candidates: &["sigit"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "nova",
        display_name: "Nova",
        command: "npx",
        args: &["-y", "@compass-ai/nova@1.1.65", "acp"],
        env: &[],
        local_command_candidates: &["nova"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "grok",
        display_name: "Grok Build",
        command: "npx",
        args: &["-y", "@xai-official/grok@1.0.77", "agent", "stdio"],
        env: &[],
        local_command_candidates: &["grok"],
        local_args: &["agent", "stdio"],
    },
    BuiltInAgentDefinition {
        name: "glm-acp-agent",
        display_name: "GLM Agent",
        command: "npx",
        args: &["-y", "glm-acp-agent@1.17.1"],
        env: &[],
        local_command_candidates: &["glm-acp-agent"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "dirac",
        display_name: "Dirac",
        command: "npx",
        args: &["-y", "dirac-cli@0.5.24", "--acp"],
        env: &[],
        local_command_candidates: &["dirac"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "dimcode",
        display_name: "DimCode",
        command: "npx",
        args: &["-y", "dimcode@0.5.28", "acp"],
        env: &[],
        local_command_candidates: &["dim"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "autohand",
        display_name: "Autohand Code",
        command: "npx",
        args: &["-y", "autohand-cli@0.9.11", "--acp"],
        env: &[
            ("AUTOHAND_SKIP_AHTRACES_INSTALL", "1"),
            ("AUTOHAND_SKIP_COMPUTER_CONTROL_INSTALL", "1"),
        ],
        local_command_candidates: &["autohand"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "auggie",
        display_name: "Auggie CLI",
        command: "npx",
        args: &["@augmentcode/auggie@latest", "--acp"],
        env: &[("AUGMENT_DISABLE_AUTO_UPDATE", "1")],
        local_command_candidates: &["auggie"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "claude",
        display_name: "Claude Code",
        command: "npx",
        args: &["-y", "@agentclientprotocol/claude-agent-acp@^0.26.0"],
        env: &[],
        local_command_candidates: &["claude-agent-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "codex",
        display_name: "Codex CLI",
        command: "npx",
        args: CODEX_ADAPTER_ARGS,
        env: &[],
        local_command_candidates: &["codex-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "antigravity",
        display_name: "Antigravity",
        command: "agy",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["agy", "antigravity"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "codebuddy",
        display_name: "CodeBuddy",
        command: "codebuddy",
        args: &["--acp"],
        env: &[],
        local_command_candidates: &["codebuddy"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "goose",
        display_name: "Goose",
        command: "goose",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["goose"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "vibe",
        display_name: "Mistral Vibe",
        command: "vibe-acp",
        args: &[],
        env: &[],
        local_command_candidates: &["vibe-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "hermes",
        display_name: "Hermes Agent",
        command: "hermes",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["hermes"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "snow",
        display_name: "Snow CLI",
        command: "snow",
        args: &["--acp"],
        env: &[],
        local_command_candidates: &["snow"],
        local_args: &["--acp"],
    },
    BuiltInAgentDefinition {
        name: "copilot",
        display_name: "GitHub Copilot",
        command: "copilot",
        args: &["--acp", "--stdio"],
        env: &[],
        local_command_candidates: &["copilot"],
        local_args: &["--acp", "--stdio"],
    },
    BuiltInAgentDefinition {
        name: "cursor",
        display_name: "Cursor",
        command: "cursor-agent",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["cursor-agent"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "deepagents",
        display_name: "DeepAgents",
        command: "npx",
        args: &["-y", "deepagents-acp@0.1.42"],
        env: &[],
        local_command_candidates: &["deepagents-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "droid",
        display_name: "Factory droid",
        command: "droid",
        args: &["exec", "--output-format", "acp"],
        env: &[],
        local_command_candidates: &["droid"],
        local_args: &["exec", "--output-format", "acp"],
    },
    BuiltInAgentDefinition {
        name: "gemini",
        display_name: "Gemini CLI",
        command: "npx",
        args: GEMINI_ACP_ARGS,
        env: &[],
        local_command_candidates: &["gemini", "gemini-cli"],
        local_args: GEMINI_LOCAL_ARGS,
    },
    BuiltInAgentDefinition {
        name: "iflow",
        display_name: "iFlow",
        command: "iflow",
        args: &["--experimental-acp"],
        env: &[],
        local_command_candidates: &[],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "kilocode",
        display_name: "Kilocode",
        command: "npx",
        args: &["-y", "@kilocode/cli", "acp"],
        env: &[],
        local_command_candidates: &["kilocode"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "kimi",
        display_name: "Kimi Code CLI",
        command: "kimi",
        args: &["acp"],
        env: &[],
        local_command_candidates: if cfg!(target_os = "macos") { &["kimi"] } else { &[] },
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "kiro",
        display_name: "Kiro",
        command: "kiro-cli",
        args: &["acp"],
        env: &[],
        local_command_candidates: &["kiro-cli"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "opencode",
        display_name: "OpenCode",
        command: "npx",
        args: &["opencode-ai@latest", "acp"],
        env: &[],
        local_command_candidates: &["opencode"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "openclaw",
        display_name: "OpenClaw",
        command: "npx",
        args: &["openclaw", "acp"],
        env: &[],
        local_command_candidates: &["openclaw"],
        local_args: &["acp"],
    },
    BuiltInAgentDefinition {
        name: "pi",
        display_name: "PI",
        command: "npx",
        args: &["-y", "pi-acp@^0.0.22"],
        env: &[],
        local_command_candidates: &["pi-acp"],
        local_args: &[],
    },
    BuiltInAgentDefinition {
        name: "qoder",
        display_name: "Qoder CLI",
        command: "npx",
        args: QODER_ACP_ARGS,
        env: &[],
        local_command_candidates: &["qodercli"],
        local_args: QODER_LOCAL_ARGS,
    },
    BuiltInAgentDefinition {
        name: "qwen",
        display_name: "Qwen Code",
        command: "npx",
        args: QWEN_ACP_ARGS,
        env: &[],
        local_command_candidates: &["qwen", "qwen-code"],
        local_args: QWEN_LOCAL_ARGS,
    },
    BuiltInAgentDefinition {
        name: "trae",
        display_name: "TRAE CLI",
        command: "traecli",
        args: &["acp", "serve"],
        env: &[],
        local_command_candidates: &["traecli"],
        local_args: &["acp", "serve"],
    },
];

const AGENT_ALIASES: &[(&str, &str)] = &[
    ("agentclientprotocol-claude", "claude"),
    ("auggie-cli", "auggie"),
    ("auggie cli", "auggie"),
    ("claude code", "claude"),
    ("claudecode", "claude"),
    ("codex-cli", "codex"),
    ("codex cli", "codex"),
    ("copilot-cli", "copilot"),
    ("factory-droid", "droid"),
    ("factory droid", "droid"),
    ("factorydroid", "droid"),
    ("gemini-cli", "gemini"),
    ("gemini cli", "gemini"),
    ("github-copilot", "copilot"),
    ("github copilot", "copilot"),
    ("githubcopilot", "copilot"),
    ("kiro agent", "kiro"),
    ("kiro-agent", "kiro"),
    ("kiro-cli-chat", "kiro"),
    ("kimi-code", "kimi"),
    ("kimi code", "kimi"),
    ("kimi code cli", "kimi"),
    ("kimi-code-cli", "kimi"),
    ("open-code", "opencode"),
    ("qoder cli", "qoder"),
    ("pi-acp", "pi"),
    ("qoder-cli", "qoder"),
    ("qwen code", "qwen"),
    ("qwen-code", "qwen"),
    ("trae cli", "trae"),
    ("trae-cli", "trae"),
];

pub fn normalize_agent_name(value: &str) -> String {
    value.trim().to_lowercase()
}

fn built_in_agent_definitions() -> &'static [BuiltInAgentDefinition] {
    BUILT_IN_AGENT_DEFINITIONS
}

fn alias_target(name: &str) -> Option<&'static str> {
    AGENT_ALIASES.iter().find_map(|(alias, target)| (*alias == name).then_some(*target))
}

pub fn desktop_permission_agent(name: &str) -> Option<&'static str> {
    if name.trim().eq_ignore_ascii_case("claude-legacy") {
        return Some("claude");
    }
    built_in_agent_key(name)
}

pub fn built_in_agent_key(name: &str) -> Option<&'static str> {
    let name = normalize_agent_name(name);
    alias_target(&name).or_else(|| {
        built_in_agent_definitions()
            .iter()
            .find_map(|definition| (definition.name == name).then_some(definition.name))
    })
}

pub fn built_in_agent_display_name(name: &str) -> Option<&'static str> {
    built_in_agent_definitions()
        .iter()
        .find(|definition| definition.name == name)
        .map(|definition| definition.display_name)
}

pub fn built_in_agent_labels() -> impl Iterator<Item = (&'static str, &'static str)> {
    built_in_agent_definitions()
        .iter()
        .map(|definition| (definition.name, definition.display_name))
}

pub fn built_in_backend_for_profile(key: &str) -> Option<&str> {
    key.strip_prefix("acp-").filter(|backend| built_in_agent_display_name(backend).is_some())
}

pub fn agent_profile_sort_key(key: &str) -> (&str, bool) {
    match key {
        "acp-antigravity" => ("acp-codex", true),
        key => (key, false),
    }
}

pub fn built_in_agent_specs() -> BTreeMap<String, AgentCommandSpec> {
    built_in_agent_definitions()
        .iter()
        .map(|definition| (definition.name.to_string(), built_in_agent_spec(definition)))
        .collect()
}

fn built_in_agent_spec(definition: &BuiltInAgentDefinition) -> AgentCommandSpec {
    built_in_agent_spec_with_command(definition, built_in_agent_command(definition))
}

fn built_in_agent_spec_with_command(
    definition: &BuiltInAgentDefinition,
    (command, args): (String, Vec<String>),
) -> AgentCommandSpec {
    let env = if cfg!(target_os = "macos") && definition.name == "autohand" && command != "npx" {
        Default::default()
    } else {
        definition.env.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
    };
    AgentCommandSpec {
        display_name: definition.display_name.to_string(),
        command,
        args,
        env,
    }
}

fn legacy_agent_registry() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("pi".to_string(), format!("npx pi-acp@{PI_ADAPTER_PACKAGE_RANGE}")),
        ("openclaw".to_string(), "openclaw acp".to_string()),
        ("codex".to_string(), format!("npx {CODEX_ADAPTER_PACKAGE}")),
        (
            "claude-legacy".to_string(),
            format!("npx -y @agentclientprotocol/claude-agent-acp@{CLAUDE_ADAPTER_PACKAGE_RANGE}"),
        ),
    ])
}

pub fn built_in_agent_registry() -> BTreeMap<String, String> {
    let mut registry = if cfg!(windows) { BTreeMap::new() } else { legacy_agent_registry() };
    for (name, spec) in built_in_agent_specs() {
        registry.insert(name, spec.command_line());
    }
    if cfg!(windows) {
        registry.insert("claude-legacy".into(), registry["claude"].clone());
    }
    registry
}

pub fn merge_agent_specs(
    overrides: Option<&HashMap<String, AgentCommandSpec>>,
) -> BTreeMap<String, AgentCommandSpec> {
    merge_agent_specs_with(overrides, &built_in_agent_command)
}

fn merge_agent_specs_with(
    overrides: Option<&HashMap<String, AgentCommandSpec>>,
    resolve_builtin: &impl Fn(&BuiltInAgentDefinition) -> (String, Vec<String>),
) -> BTreeMap<String, AgentCommandSpec> {
    let mut merged: BTreeMap<_, _> = built_in_agent_definitions()
        .iter()
        .map(|definition| {
            (
                definition.name.to_owned(),
                built_in_agent_spec_with_command(definition, resolve_builtin(definition)),
            )
        })
        .collect();
    if let Some(overrides) = overrides {
        for (name, spec) in overrides {
            let normalized = normalize_agent_name(name);
            if normalized.is_empty() || normalized == EMPLOYEE_ACP_BACKEND || spec.command.trim().is_empty() {
                continue;
            }
            merged.insert(
                normalized.clone(),
                normalize_agent_spec_for_name(&normalized, spec, resolve_builtin),
            );
        }
    }
    merged
}

#[cfg(target_os = "linux")]
pub fn merge_linux_installation_status_specs(
    overrides: &HashMap<String, AgentCommandSpec>,
) -> BTreeMap<String, (AgentCommandSpec, bool)> {
    use crate::managed_runtime::requires_reviewed_linux_default;

    merge_agent_specs_with(Some(overrides), &|definition| {
        if requires_reviewed_linux_default(definition.name) {
            return (String::new(), Vec::new());
        }
        built_in_agent_command(definition)
    })
    .into_iter()
    .map(|(name, spec)| {
        let discover_source_default = requires_reviewed_linux_default(&name) && spec.command.is_empty();
        (name, (spec, discover_source_default))
    })
    .collect()
}

#[cfg(target_os = "linux")]
pub fn discover_linux_source_default_for_status(agent: &str) -> Result<Option<String>, String> {
    if !crate::managed_runtime::requires_reviewed_linux_default(agent) {
        return Ok(None);
    }
    crate::managed_runtime::discover_linux_builtin_command(agent)
        .map(|entry| entry.map(|(command, _)| command))
}

pub fn merge_agent_registry(
    overrides: Option<&HashMap<String, AgentCommandSpec>>,
) -> BTreeMap<String, String> {
    let mut merged = built_in_agent_registry();
    if let Some(overrides) = overrides {
        for (name, spec) in overrides {
            let normalized = normalize_agent_name(name);
            if normalized.is_empty() || normalized == EMPLOYEE_ACP_BACKEND || spec.command.trim().is_empty() {
                continue;
            }
            let spec = normalize_agent_spec_for_name(&normalized, spec, &built_in_agent_command);
            merged.insert(normalized, spec.command_line());
        }
    }
    merged
}

pub fn resolve_agent_command(
    agent_name: &str,
    overrides: Option<&HashMap<String, AgentCommandSpec>>,
) -> String {
    let normalized = normalize_agent_name(agent_name);
    let registry = merge_agent_registry(overrides);
    registry
        .get(&normalized)
        .cloned()
        .or_else(|| alias_target(&normalized).and_then(|target| registry.get(target).cloned()))
        .unwrap_or_else(|| agent_name.to_string())
}

pub fn resolve_agent_spec(agent_name: &str) -> Option<AgentCommandSpec> {
    resolve_agent_spec_with_overrides(agent_name, None)
}

pub fn resolve_agent_spec_with_overrides(
    agent_name: &str,
    overrides: Option<&HashMap<String, AgentCommandSpec>>,
) -> Option<AgentCommandSpec> {
    let normalized = normalize_agent_name(agent_name);
    let resolve = |key: &str| {
        let override_spec = overrides.filter(|_| !key.is_empty() && key != EMPLOYEE_ACP_BACKEND)
            .and_then(|overrides| overrides.iter().filter_map(|(name, spec)| {
                (normalize_agent_name(name) == key && !spec.command.trim().is_empty()).then_some(spec)
            }).last());
        override_spec.map(|spec| normalize_agent_spec_for_name(key, spec, &built_in_agent_command)).or_else(|| {
            built_in_agent_definitions().iter()
                .find(|definition| definition.name == key)
                .map(built_in_agent_spec)
        })
    };
    resolve(&normalized).or_else(|| alias_target(&normalized).and_then(resolve))
}

pub fn list_built_in_agents(overrides: Option<&HashMap<String, AgentCommandSpec>>) -> Vec<String> {
    merge_agent_registry(overrides).into_keys().collect()
}

#[cfg(test)]
#[path = "agent_registry_tests.rs"]
mod agent_registry_tests;
