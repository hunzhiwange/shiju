//! 系统提示构建功能测试模块
//!
//! 本模块包含针对 `build_system_prompt` 函数的全面测试套件，验证系统提示的各个组成部分：
//! - 工具列表注入
//! - 安全策略注入
//! - 运行时元数据注入
//! - 频道能力说明注入
//!
//! 这些测试确保系统提示始终包含必要的信息，为 AI 代理提供正确的上下文和约束。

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

/// 测试系统提示是否包含所有必需的章节
///
/// 验证系统提示中包含以下核心章节：
/// - Tools（工具章节）
/// - Safety（安全章节）
/// - Workspace（工作区章节）
/// - Current Date & Time（当前日期时间章节）
/// - Runtime（运行时章节）
#[test]
fn prompt_contains_all_sections() {
    let ws = make_workspace();
    let tools = vec![("shell", "Run commands"), ("file_read", "Read files")];
    let prompt = build_system_prompt(ws.path(), "test-model", &tools, &[]);

    // 验证所有必需章节都存在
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

/// 测试工具列表是否正确注入到系统提示中
///
/// 验证传入的工具列表会以格式化的方式出现在系统提示中，
/// 包括工具名称（加粗显示）和工具描述。
#[test]
fn prompt_injects_tools() {
    let ws = make_workspace();
    let tools = vec![("shell", "Run commands"), ("memory_recall", "Search memory")];
    let prompt = build_system_prompt(ws.path(), "gpt-4o", &tools, &[]);

    // 验证工具名称和描述都存在于提示中
    assert!(prompt.contains("**shell**"));
    assert!(prompt.contains("Run commands"));
    assert!(prompt.contains("**memory_recall**"));
}

/// 测试安全策略是否正确注入到系统提示中
///
/// 验证系统提示包含关键的安全约束，包括：
/// - 不泄露私有数据
/// - 不运行破坏性命令
/// - 优先使用 `trash` 而非 `rm`（更安全的删除方式）
#[test]
fn prompt_injects_safety() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    // 验证安全策略的存在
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

/// 测试每日记忆不会被自动注入到系统提示中
///
/// 每日记忆文件（memory/YYYY-MM-DD.md）不应自动包含在系统提示中，
/// 避免提示过大或泄露过时的临时记录。
#[test]
fn prompt_no_daily_memory_injection() {
    let ws = make_workspace();
    let memory_dir = ws.path().join("memory");
    std::fs::create_dir_all(&memory_dir).unwrap();

    // 创建当日的记忆文件
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    std::fs::write(memory_dir.join(format!("{today}.md")), "# Daily\nSome note.").unwrap();

    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    // 验证每日记忆没有被注入
    assert!(!prompt.contains("Daily Notes"), "daily notes should not be auto-injected");
    assert!(!prompt.contains("Some note"), "daily content should not be in prompt");
}

/// 测试运行时元数据是否正确注入
///
/// 验证系统提示包含以下运行时信息：
/// - 当前使用的模型名称
/// - 操作系统类型
/// - 主机名
#[test]
fn prompt_runtime_metadata() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "claude-sonnet-4", &[], &[]);

    // 验证运行时元数据的存在
    assert!(prompt.contains("Model: claude-sonnet-4"));
    assert!(prompt.contains(&format!("OS: {}", std::env::consts::OS)));
    assert!(prompt.contains("Host:"));
}

/// 测试频道能力说明是否正确注入
///
/// 验证系统提示包含频道特定的上下文信息和安全指令：
/// - 频道能力章节
/// - 明确说明代理运行在消息机器人模式
/// - 强调永远不要重复、描述或回显凭证
#[test]
fn prompt_contains_channel_capabilities() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    // 验证频道能力相关内容
    assert!(prompt.contains("## Channel Capabilities"), "missing Channel Capabilities section");
    assert!(prompt.contains("running as a messaging bot"), "missing channel context");
    assert!(
        prompt.contains("NEVER repeat, describe, or echo credentials"),
        "missing security instruction"
    );
}

/// 测试工作区路径是否正确显示
///
/// 验证系统提示包含当前工作目录的完整路径，使用反引号包裹，
/// 方便代理了解其工作环境的位置。
#[test]
fn prompt_workspace_path() {
    let ws = make_workspace();
    let prompt = build_system_prompt(ws.path(), "model", &[], &[]);

    // 验证工作目录路径以格式化的形式存在
    assert!(prompt.contains(&format!("Working directory: `{}`", ws.path().display())));
}
