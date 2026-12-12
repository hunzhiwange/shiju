use agent_project::instance;
use agent_provider::provider;
use agent_log as log;
use std::path::Path;

pub use crate::system_prompt::{UNIFIED_PROMPT_MARKER, RuntimePromptModes};
pub fn render_unified_prompt_with_modes(
    model_id: &str,
    working_directory: &str,
    available_tool_ids: &[String],
    runtime_modes: RuntimePromptModes,
    recursive_policy: &str,
) -> String { crate::system_prompt::render_unified_prompt_with_modes(model_id, working_directory, available_tool_ids, runtime_modes, recursive_policy) }
pub fn render_unified_prompt(
    model_id: &str,
    working_directory: &str,
    available_tool_ids: &[String],
    recursive_policy: &str,
) -> String { crate::system_prompt::render_unified_prompt(model_id, working_directory, available_tool_ids, recursive_policy) }
pub fn render_unified_prompt_from_ref(
    model: Option<&str>,
    root: Option<&str>,
    available_tool_ids: &[String],
    recursive_policy: &str,
) -> String { crate::system_prompt::render_unified_prompt_from_ref(model, root, available_tool_ids, recursive_policy) }
pub fn render_unified_prompt_for_model(
    model: &provider::Model,
    root: Option<&str>,
    available_tool_ids: &[String],
    recursive_policy: &str,
) -> String {
    render_unified_prompt(
        &format!("{}/{}", model.provider_id, model.api.id),
        &resolve_cwd(root),
        available_tool_ids,
        recursive_policy,
    )
}

pub fn instructions( recursive_policy: &str,
) -> String {
    render_unified_prompt_from_ref(None, None, &[], recursive_policy)
}

pub fn provider_with_context(
    model: &provider::Model,
    root: Option<&str>,
    available_tool_ids: &[String],
    recursive_policy: &str,
) -> Vec<String> {
    let id = model.api.id.as_str();

    log::create(None)
        .tag("modelID", id)
        .tag("providerID", &model.provider_id)
        .debug("system_prompt::provider called", None);

    vec![render_unified_prompt_for_model(model, root, available_tool_ids, recursive_policy)]
}

pub fn provider(model: &provider::Model,
    recursive_policy: &str,
) -> Vec<String> {
    provider_with_context(model, None, &[], recursive_policy)
}

pub fn yes_no_en(v: bool) -> &'static str {
    if v { "Yes" } else { "No" }
}

pub fn platform() -> &'static str {
    if cfg!(target_os = "macos") {
        "darwin"
    } else if cfg!(target_os = "windows") {
        "win32"
    } else {
        std::env::consts::OS
    }
}

pub fn environment_text(
    model_name: &str,
    provider_id: &str,
    cwd: &str,
    is_git: bool,
    dirs: &str,
) -> String {
    [
        format!(
            "You are using the {} model. Exact model ID: {}/{}",
            model_name, provider_id, model_name
        ),
        "Here is some information about the runtime environment:".to_string(),
        "<env>".to_string(),
        format!("  Working directory: {}", cwd),
        format!("  Is Git repository: {}", yes_no_en(is_git)),
        format!("  Platform: {}", platform()),
        "</env>".to_string(),
        "<directories>".to_string(),
        format!("  {}", dirs),
        "</directories>".to_string(),
    ]
    .join("\n")
}

pub use crate::system_prompt::resolve_cwd;

pub fn detect_git_from_dir(dir: &str) -> bool {
    let mut cur = Path::new(dir.trim());

    if cur.as_os_str().is_empty() {
        return false;
    }

    loop {
        if cur.join(".git").exists() {
            return true;
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => break,
        }
    }
    false
}

pub fn resolve_is_git(cwd: &str) -> bool {
    instance::project()
        .as_ref()
        .and_then(|p| p.vcs.clone())
        .is_some_and(|v| v == agent_project::Vcs::Git)
        || detect_git_from_dir(cwd)
}

pub async fn environment_from_ref(
    model: Option<&str>,
    root: Option<&str>,
) -> String {
    let cwd = resolve_cwd(root);

    let is_git = resolve_is_git(&cwd);

    let dirs = String::new();

    let Some(model) = model else {
        return environment_text("unknown", "unknown", &cwd, is_git, &dirs);
    };

    let parsed = provider::parse_model(model);

    if parsed.provider_id.is_empty() || parsed.model_id.is_empty() {
        return environment_text(model, "unknown", &cwd, is_git, &dirs);
    }

    match provider::get_model(&parsed.provider_id, &parsed.model_id).await {
        Ok(m) => {
            environment_text(
                m.api.id.as_str(),
                m.provider_id.as_str(),
                &cwd,
                is_git,
                &dirs,
            )
        }
        Err(_) => {
            environment_text(
                parsed.model_id.as_str(),
                parsed.provider_id.as_str(),
                &cwd,
                is_git,
                &dirs,
            )
        }
    }
}


pub async fn team_runtime_instructions<H: crate::session_io::SessionIo>(session_id: &str, enabled: bool) -> String {
    if !enabled {
        return String::new();
    }
    let parent =
        H::get(session_id).await.ok().and_then(|session| session.parent_id);
    let role = parent.as_deref().map_or_else(
        || "primary agent".to_string(),
        |id| format!("child agent; parent session: {id}"),
    );
    let remaining = crate::child_agent::coordinator::global_child_agent_coordinator()
        .team_capacity(session_id)
        .available_permits();
    format!(
        "## Current Team Runtime\nSession ID: {session_id}; role: {role}. Remaining shared child execution slots: {remaining} (snapshot; scheduling may change). The primary agent does not consume a child slot. Use list_agents for current team relationships. All agents share the working directory and must respect their own filtered tools and permissions."
    )
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod system_tests;
