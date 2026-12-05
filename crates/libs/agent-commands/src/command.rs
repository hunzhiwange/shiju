//! 代理命令的定义、加载、查询和执行事件发布。
//!
//! 宿主通过 `load_state` 构建并缓存命令表，执行后发布 `ExecutedEvent`。
//! 内置 `init` 用于创建或更新 AGENTS.md，`review` 支持 commit/branch/pr 审查。
//!

use agent_bus as bus;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// 命令相关事件定义
pub mod event {
    use agent_bus as bus;

    /// 命令已执行事件定义
    ///
    /// 事件类型标识符为 `"command.executed"`。
    pub const EXECUTED: bus::Definition = bus::Definition { r#type: "command.executed" };
}

/// 命令执行事件数据结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutedEvent {
    /// 命令名称
    pub name: String,

    /// 会话标识符（JSON 序列化为 sessionID）
    #[serde(rename = "sessionID")]
    pub session_id: String,

    /// 命令参数
    pub arguments: String,

    /// 消息标识符（JSON 序列化为 messageID）
    #[serde(rename = "messageID")]
    pub message_id: String,
}

/// 命令来源类型枚举
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// 内置命令
    Command,
    /// MCP 协议命令
    Mcp,
    /// 技能命令
    Skill,
}

/// 命令信息结构
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Info {
    /// 命令的唯一名称标识符
    pub name: String,

    /// 命令的简短描述（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,

    /// 指定执行此命令的代理（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,

    /// 指定执行此命令的 AI 模型（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,

    /// 命令来源类型（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,

    /// 命令模板内容，包含提示词和占位符
    pub template: String,

    /// 是否作为子任务执行（可选）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtask: Option<bool>,

    /// 占位符提示列表，用于参数提示
    pub hints: Vec<String>,
}

/// 命令系统状态
#[derive(Debug, Clone, Default)]
pub struct State {
    /// 命令名称到命令信息的映射表
    pub commands: HashMap<String, Info>,
}

/// 默认命令名称常量
pub mod r#default {
    /// 初始化命令名称常量
    ///
    /// 用于创建或更新项目根目录下的 AGENTS.md 文件，
    /// 该文件定义了代理的工作协议和行为规范。
    pub const INIT: &str = "init";

    /// 审查命令名称常量
    ///
    /// 用于审查代码变更，支持三种模式：
    /// - commit：审查指定的提交
    /// - branch：审查分支变更
    /// - pr：审查 PR 变更
    ///
    /// 默认审查未提交的变更。
    pub const REVIEW: &str = "review";
}

/// 初始化命令模板内容
///
/// `load_state` 将 `${path}` 替换为项目工作树路径。
static PROMPT_INITIALIZE: &str = include_str!("template/initialize.txt");

/// 审查命令模板内容
///
/// `load_state` 将 `${path}` 替换为项目工作树路径。
static PROMPT_REVIEW: &str = include_str!("template/review.txt");

/// 从命令模板中提取占位符提示
///
/// 解析模板字符串，提取所有 `$N` 格式的占位符（如 `$1`、`$2`），
/// 并检查是否包含特殊占位符 `$ARGUMENTS`。
///
/// 返回去重并按字母顺序排序的 `$N` 占位符；模板包含 `$ARGUMENTS` 时追加到末尾。
///
/// ## 示例
///
/// ```rust,ignore
/// let hints = hints("Review $1 with $2 and $1");
/// // 返回: ["$1", "$2"]
///
/// let hints = hints("Process $ARGUMENTS");
/// // 返回: ["$ARGUMENTS"]
///
/// let hints = hints("Hello $1, use $ARGUMENTS");
/// // 返回: ["$1", "$ARGUMENTS"]
/// ```
pub fn hints(template: &str) -> Vec<String> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\d+").unwrap());

    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for m in RE.find_iter(template) {
        let s = m.as_str().to_string();
        if seen.insert(s.clone()) {
            out.push(s);
        }
    }

    out.sort();

    if template.contains("$ARGUMENTS") {
        out.push("$ARGUMENTS".to_string());
    }

    out
}

/// 技能发现结果中命令注册实际使用的字段。
pub struct SkillCommand {
    pub name: String,
    pub description: String,
    pub content: String,
}

/// 使用宿主当前项目路径和已发现技能构建命令表。
pub fn load_state(worktree: &str, skills: impl IntoIterator<Item = SkillCommand>) -> State {
    let mut commands: HashMap<String, Info> = HashMap::new();

    commands.insert(
        r#default::INIT.to_string(),
        Info {
            name: r#default::INIT.to_string(),
            description: Some("Create/update AGENTS.md".to_string()),
            agent: None,
            model: None,
            source: Some(Source::Command),
            template: PROMPT_INITIALIZE.replace("${path}", worktree),
            subtask: None,
            hints: hints(PROMPT_INITIALIZE),
        },
    );

    commands.insert(
        r#default::REVIEW.to_string(),
        Info {
            name: r#default::REVIEW.to_string(),
            description: Some(
                "Review changes [commit|branch|pr], defaults to uncommitted".to_string(),
            ),
            agent: None,
            model: None,
            source: Some(Source::Command),
            template: PROMPT_REVIEW.replace("${path}", worktree),
            // review 命令作为子任务执行，以支持更复杂的审查流程
            subtask: Some(true),
            hints: hints(PROMPT_REVIEW),
        },
    );

    for s in skills {
        // 如果命令名称已存在，跳过该技能（保留现有命令）
        // 这确保了内置命令不会被技能意外覆盖
        if commands.contains_key(&s.name) {
            continue;
        }

        commands.insert(
            s.name.clone(),
            Info {
                name: s.name,
                description: Some(s.description),
                agent: None,
                model: None,
                source: Some(Source::Skill),
                template: s.content,
                subtask: None,
                // 技能命令目前不提供占位符提示
                hints: Vec::new(),
            },
        );
    }

    State { commands }
}

/// 向宿主提供的项目目录发布命令执行事件。
pub fn publish_executed(evt: ExecutedEvent, directory: String) -> Result<(), serde_json::Error> {
    bus::publish(event::EXECUTED, evt, Some(directory))
}
