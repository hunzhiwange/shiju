use super::*;

fn build_system_prompt(
    workspace_dir: &std::path::Path,
    model_name: &str,
    tools: &[(&str, &str)],
    skills: &[agent_skills::Skill],
) -> String {
    super::channel_system_prompt(
        workspace_dir,
        model_name,
        tools,
        skills,
        runtime_time::zones::SHANGHAI,
    )
}

#[test]
fn prompt_contains_all_sections() {
    let ws = make_workspace();
    let tools = vec![("shell", "Run commands"), ("file_read", "Read files")];
    let prompt = build_system_prompt(ws.path(), "test-model", &tools, &[]);

    assert!(prompt.contains("## Tools"), "missing Tools section");
    assert!(prompt.contains("## Safety"), "missing Safety section");
    assert!(prompt.contains("## Workspace"), "missing Workspace section");
    assert!(prompt.contains("## Current Date & Time"), "missing Date/Time");
    assert!(prompt.contains("## Runtime"), "missing Runtime section");
}

#[test]
fn channel_prompt_uses_configured_timezone() {
    let ws = make_workspace();
    let prompt = super::channel_system_prompt(
        ws.path(),
        "test-model",
        &[],
        &[],
        runtime_time::zones::NEW_YORK,
    );

    assert!(prompt.contains("-04:00") || prompt.contains("-05:00"));
    assert!(prompt.contains("(America/New_York)"));
}

#[test]
fn prompt_injects_tools() {
    let ws = make_workspace();
    let tools = vec![("shell", "Run commands"), ("memory_recall", "Search memory")];
    let prompt = build_system_prompt(ws.path(), "gpt-4o", &tools, &[]);

    assert!(prompt.contains("**shell**"));
    assert!(prompt.contains("Run commands"));
    assert!(prompt.contains("**memory_recall**"));
}

#[test]
fn prompt_injects_safety() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    assert!(prompt.contains("Do not exfiltrate private data"));
    assert!(prompt.contains("Do not run destructive commands"));
    assert!(prompt.contains("Prefer `trash` over `rm`"));
}

#[test]
fn base_prompt_omits_legacy_identity_files_and_project_instructions() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    for file in ["AGENTS.md", "SOUL.md", "TOOLS.md", "IDENTITY.md", "USER.md", "MEMORY.md"] {
        assert!(!prompt.contains(file), "{file} should be absent from the base system prompt");
    }
    for content in ["Be helpful", "Name: VibeWindow", "Name: Test User", "Follow instructions.", "Use shell carefully", "User likes Rust"] {
        assert!(!prompt.contains(content), "file content should be absent from the base system prompt");
    }
}

#[test]
fn prompt_ignores_legacy_bootstrap_file() {
    let ws = make_workspace();
    std::fs::write(ws.path().join("BOOTSTRAP.md"), "legacy bootstrap notes").unwrap();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    assert!(!prompt.contains("### BOOTSTRAP.md"));
    assert!(!prompt.contains("legacy bootstrap notes"));
}

#[test]
fn prompt_no_daily_memory_injection() {
    let ws = make_workspace();
    let memory_dir = ws.path().join("memory");
    std::fs::create_dir_all(&memory_dir).unwrap();

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    std::fs::write(memory_dir.join(format!("{today}.md")), "# Daily\nSome note.").unwrap();

    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    assert!(!prompt.contains("Daily Notes"), "daily notes should not be auto-injected");
    assert!(!prompt.contains("Some note"), "daily content should not be in prompt");
}

#[test]
fn prompt_runtime_metadata() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "claude-sonnet-4", &[], &[]);

    assert!(prompt.contains("Model: claude-sonnet-4"));
    assert!(prompt.contains(&format!("OS: {}", std::env::consts::OS)));
    assert!(prompt.contains("Host:"));
}

#[test]
fn prompt_contains_channel_capabilities() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    assert!(prompt.contains("## Channel Capabilities"), "missing Channel Capabilities section");
    assert!(prompt.contains("running as a messaging bot"), "missing channel context");
    assert!(
        prompt.contains("NEVER repeat, describe, or echo credentials"),
        "missing security instruction"
    );
}

#[test]
fn prompt_workspace_path() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    assert!(prompt.contains(&format!("Working directory: `{}`", ws.path().display())));
}
