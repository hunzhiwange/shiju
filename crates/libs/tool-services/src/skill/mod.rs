//! 技能调用工具
//!
//! 加载并执行预定义的技能脚本。技能是可重用的工作流模板，
//! 用于封装常见的任务模式和最佳实践。

use tool_context::context::{ToolUseContext, current_tool_use_context};
use tool_context::host::{ContextHost, HostFuture};
use std::marker::PhantomData;
use tool_types::{Tool, ToolCallResult, ToolResult};

use agent_config::runtime as config;
use permission_runtime::next as permission_next;
use question_types as question;
use agent_security::{SecurityPolicy, policy::ToolOperation};
use agent_skills as skills;

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

pub mod invocation;
/// Raw host queries; invocation policy and result assembly remain in this crate.
pub trait SkillHost: ContextHost<InvokedSkillRecord = skills::invoked::InvokedSkillRecord> {
    fn load_session_skills(workspace: &Path, config: &config::Config, sources: &Self::SessionSkillSources, full: bool) -> anyhow::Result<Vec<skills::Skill>>;
    fn load_skills_with_config(workspace: &Path, config: &config::Config) -> Vec<skills::Skill>;
    fn default_agent() -> impl Future<Output = Result<String, String>> + HostFuture;
    fn permission_rules(name: &str) -> impl Future<Output = Option<permission_next::Ruleset>> + HostFuture;
    fn ask(input: question::AskInput) -> impl Future<Output = Result<Vec<question::Answer>, String>> + HostFuture;
    #[cfg(not(target_arch = "wasm32"))]
    fn inherit_scope<F: Future + Send>(future: F) -> impl Future<Output = F::Output> + Send
    where F::Output: Send;
}

pub mod prompt;

pub fn description_for_skills(workspace_dir: &Path, skills: Vec<skills::Skill>) -> String {
    prompt::build_description_text_for_skills(workspace_dir, skills)
}

/// skill 工具的参数结构体
///
/// 用于接收技能名称参数，通过反序列化从 JSON 值构造
#[derive(Debug, Clone, Deserialize)]
pub struct Args {
    /// 要加载的技能名称
    #[serde(alias = "name", alias = "skill_name")]
    pub skill: String,
    /// 可选的技能调用参数。
    #[serde(default)]
    pub args: Option<String>,
}

/// 技能调用工具
///
/// 提供技能加载和执行功能。技能是预定义的工作流模板，
/// 用于封装常见的任务模式和最佳实践，可以通过此工具动态加载到对话上下文中。
///
/// # 功能特性
///
/// - 加载预定义的技能脚本和工作流
/// - 权限检查和用户确认机制
/// - 技能文件列表抽样展示
/// - 支持不同运行模式（普通模式和强制提示模式）
///
/// # 示例
///
/// ```rust
/// use std::sync::Arc;
/// use tool_services::skill::SkillTool;
/// use agent_security::SecurityPolicy;
///
/// let security = Arc::new(SecurityPolicy::default());
/// let tool = SkillTool::new(security, "session-123".to_string());
/// ```
#[derive(Clone)]
pub struct SkillTool<H: SkillHost> {
    pub _host: PhantomData<H>,
    /// 安全策略，用于检查工具操作权限
    pub security: Arc<SecurityPolicy>,
    /// 会话ID，用于权限确认交互
    pub session_id: String,
    /// 是否在 Allow 模式下强制提示用户确认
    pub force_prompt_on_allow: bool,
    /// 当前工具运行的工作区目录，用于解析本地技能配置。
    pub workspace_dir: PathBuf,
    /// 当前运行时配置，用于读取技能开关、目录与提示注入模式。
    pub root_config: Arc<config::Config>,
    /// 当前实例的工具描述文本。
    pub description_text: Arc<str>,
}

impl<H: SkillHost> SkillTool<H> {
    /// 创建新的 SkillTool 实例（普通模式）
    ///
    /// # 参数
    ///
    /// - `security`: 安全策略的 Arc 引用，用于权限检查
    /// - `session_id`: 会话标识符，用于权限确认时的交互
    ///
    /// # 返回值
    ///
    /// 返回配置为普通模式的 SkillTool 实例（force_prompt_on_allow = false）
    ///
    /// # 示例
    ///
    /// ```rust
    /// let tool = SkillTool::new(security, "session-123".to_string());
    /// ```
    pub fn new(security: Arc<SecurityPolicy>, session_id: String) -> Self {
        Self::new_with_mode(security, session_id, false)
    }

    /// 创建新的 SkillTool 实例（可配置强制提示模式）
    ///
    /// # 参数
    ///
    /// - `security`: 安全策略的 Arc 引用，用于权限检查
    /// - `session_id`: 会话标识符，用于权限确认时的交互
    /// - `force_prompt_on_allow`: 是否在 Allow 模式下强制提示用户确认
    ///   - `true`: 即使权限规则允许，也会提示用户确认（用于 wildcard "*" 规则）
    ///   - `false`: 按权限规则正常处理
    ///
    /// # 返回值
    ///
    /// 返回配置好的 SkillTool 实例
    ///
    /// # 使用场景
    ///
    /// 当需要对通配符权限规则（如 "skill": "*"）进行额外的用户确认时使用
    pub fn new_with_mode(
        security: Arc<SecurityPolicy>,
        session_id: String,
        force_prompt_on_allow: bool,
    ) -> Self {
        let workspace_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        #[cfg(not(target_arch = "wasm32"))]
        let root_config = Arc::new(block_on::<H, _>(config::get()));
        #[cfg(target_arch = "wasm32")]
        let root_config = Arc::new(config::Config::default());

        Self::new_with_runtime_config(
            security,
            session_id,
            force_prompt_on_allow,
            workspace_dir,
            root_config,
        )
    }

    /// 使用指定工作区和运行时配置创建 SkillTool。
    pub fn new_with_runtime_config(
        security: Arc<SecurityPolicy>,
        session_id: String,
        force_prompt_on_allow: bool,
        workspace_dir: PathBuf,
        root_config: Arc<config::Config>,
    ) -> Self {
        let description_text =
            Arc::<str>::from(build_description_text::<H>(&workspace_dir, root_config.as_ref()));
        Self {
            _host: PhantomData,
            security,
            session_id,
            force_prompt_on_allow,
            workspace_dir,
            root_config,
            description_text,
        }
    }

    /// 用请求边界已确定的策略刷新模型可见的技能目录。
    pub fn with_skill_directory_context(mut self, context: &ToolUseContext<H>) -> Self {
        let skills = match H::load_session_skills(
            &self.workspace_dir,
            self.root_config.as_ref(),
            context.session_skills(),
            false,
        ) {
            Ok(skills) => skills,
            Err(error) => {
                self.description_text =
                    Arc::from(format!("Session skill sources unavailable: {error}"));
                return self;
            }
        };
        let skills = filter_delegate_skills_for_context(skills, context);
        #[cfg(not(target_arch = "wasm32"))]
        let skills = accessible_skills(skills, Some(context));
        self.description_text = Arc::<str>::from(prompt::build_description_text_for_skills(
            &self.workspace_dir,
            skills,
        ));
        self
    }

    /// 生成工具参数的 JSON Schema
    ///
    /// # 返回值
    ///
    /// 返回 JSON Schema 格式的参数定义，包含：
    /// - type: "object"
    /// - properties.name: 字符串类型的技能名称
    /// - required: ["name"] - name 为必填字段
    ///
    /// # 示例
    ///
    /// 返回值示例：
    /// ```json
    /// {
    ///     "type": "object",
    ///     "properties": {
    ///         "name": { "type": "string" }
    ///     },
    ///     "required": ["name"]
    /// }
    /// ```
    pub fn schema() -> serde_json::Value {
        json!({
            "type": "object",
            "properties": {
                "skill": { "type": "string" },
                "args": { "type": "string" }
            },
            "required": ["skill"]
        })
    }

    /// 请求技能使用权限
    ///
    /// 根据安全策略和权限规则，检查是否允许使用指定的技能。
    /// 如果需要用户确认，会通过问答系统提示用户进行授权决策。
    ///
    /// # 参数
    ///
    /// - `skill`: 已审计技能及其插件限定调用身份
    ///
    /// # 返回值
    ///
    /// - `Ok(())`: 权限检查通过，允许使用该技能
    /// - `Err(String)`: 权限被拒绝，返回错误信息说明原因
    ///
    /// # 权限处理流程
    ///
    /// 1. 完全访问请求直接允许；否则获取当前代理的权限规则集
    /// 2. 评估 "skill" 类型的权限规则
    /// 3. 如果启用了 force_prompt_on_allow 且规则为通配符允许，则强制转为 Ask 模式
    /// 4. 根据评估结果执行：
    ///    - Allow: 直接返回成功
    ///    - Deny: 返回权限不足错误
    ///    - Ask: 提示用户选择 once/always/reject
    ///      - once: 本次允许
    ///      - always: 将权限规则写入配置文件
    ///      - reject: 拒绝授权
    ///
    /// # 错误情况
    ///
    /// - 权限规则为 Deny
    /// - 用户选择拒绝
    /// - 配置更新失败
    async fn ask_skill_permission(&self, skill: &skills::Skill) -> Result<(), String> {
        let name = skill.invocation_name();
        // 完全访问由请求上下文授权，不能再被全局代理的交互审批规则覆盖。
        if current_tool_use_context::<H>().is_some_and(|context| context.full_access_enabled()) {
            return Ok(());
        }
        let agent_name = match current_tool_use_context::<H>()
            .and_then(|context| context.agent_name().map(ToOwned::to_owned))
        {
            Some(name) => name,
            None => H::default_agent().await.unwrap_or_else(|_| "main".to_string()),
        };
        let ruleset = match H::permission_rules(&agent_name).await {
            Some(ruleset) => ruleset,
            None if agent_name != "main" => {
                H::permission_rules("main").await.unwrap_or_default()
            }
            None => Default::default(),
        };

        // 评估权限规则
        let mut rule = skill_permission_rule(skill, &ruleset);
        if let Some(context) = current_tool_use_context::<H>() {
            for inherited in context.delegated_skill_rules() {
                let parent_rule = skill_permission_rule(skill, inherited);
                match (rule.action, parent_rule.action) {
                    (_, permission_next::Action::Deny) => rule = parent_rule,
                    (permission_next::Action::Allow, permission_next::Action::Ask) => {
                        rule = parent_rule
                    }
                    _ => {}
                }
            }
        }

        // 如果启用了强制提示模式，且规则为通配符允许，则转为 Ask 模式
        // 这确保了即使有宽松的权限规则，也会让用户明确确认
        if self.force_prompt_on_allow
            && rule.action == permission_next::Action::Allow
            && rule.pattern == "*"
        {
            rule.action = permission_next::Action::Ask;
        }

        match rule.action {
            permission_next::Action::Allow => Ok(()),
            permission_next::Action::Deny => {
                Err(format!("Denied: 权限不足：不允许使用权限：skill（目标：{}）", name))
            }
            permission_next::Action::Ask => {
                // 构造用户询问信息
                let question_text = format!("需要使用权限：skill\n\n目标:\n{}\n\n是否允许？", name);
                let questions = vec![question::Info {
                    question: question_text,
                    header: "skill".to_string(),
                    options: vec![
                        question::OptionInfo {
                            label: "once".to_string(),
                            description: "允许一次".to_string(),
                            preview: None,
                        },
                        question::OptionInfo {
                            label: "always".to_string(),
                            description: "始终允许".to_string(),
                            preview: None,
                        },
                        question::OptionInfo {
                            label: "reject".to_string(),
                            description: "拒绝".to_string(),
                            preview: None,
                        },
                    ],
                    multiple: Some(false),
                    custom: Some(false),
                }];

                // 发起权限确认询问
                let answers = H::ask(question::AskInput {
                    session_id: self.session_id.clone(),
                    questions,
                    tool: None,
                })
                .await
                .map_err(|e| format!("Denied: {e}"))?;

                // 处理用户选择
                let choice =
                    answers.first().and_then(|a| a.first()).map(|s| s.as_str()).unwrap_or("reject");
                match choice {
                    "once" => Ok(()),
                    "always" => {
                        // 将权限规则持久化到配置文件
                        let mut map = serde_json::Map::new();
                        map.insert(name.to_string(), Value::String("allow".to_string()));
                        let patch =
                            serde_json::json!({ "permission": { "skill": Value::Object(map) } });
                        config::update(patch).await.map_err(|e| e.to_string())
                    }
                    _ => Err(format!("Denied: 用户拒绝授权：skill（目标：{}）", name)),
                }
            }
        }
    }

    pub async fn invoke(&self, input: Value) -> ToolCallResult {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = input;
            return failure_result("skill 在 Web 版本不可用".to_string());
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let requested_name = input
                .get("skill")
                .or_else(|| input.get("name"))
                .or_else(|| input.get("skill_name"))
                .and_then(Value::as_str);
            let explicitly_requested = requested_name.is_some_and(skill_request_is_explicit::<H>);
            if !explicitly_requested
                && let Err(error) =
                    self.security.enforce_tool_operation(ToolOperation::Act, "skill")
            {
                return failure_result(error);
            }
            let args: Args = match serde_json::from_value(input) {
                Ok(args) => args,
                Err(error) => {
                    return failure_result(format!("Missing or invalid parameters: {error}"));
                }
            };
            let sources = current_tool_use_context::<H>()
                .map(|context| context.session_skills().clone())
                .unwrap_or_default();
            let skills = match H::load_session_skills(
                &self.workspace_dir,
                self.root_config.as_ref(),
                &sources,
                true,
            ) {
                Ok(skills) => skills,
                Err(error) => {
                    return failure_result(format!("Session skill sources unavailable: {error}"));
                }
            };
            // Resolve namespace ambiguity before delegation hides other identities.
            if skills.iter().filter(|skill| skill_matches_name(skill, &args.skill)).take(2).count()
                > 1
            {
                return failure_result(format!(
                    "技能名称有歧义，请使用完整插件身份限定调用：{}",
                    args.skill
                ));
            }
            let skills = filter_delegate_skills::<H>(skills);
            let Some(skill) =
                skills.iter().find(|skill| skill_matches_name(skill, &args.skill)).cloned()
            else {
                return failure_result(format!(
                    "未找到技能 \"{}\"。可用技能：{}",
                    args.skill,
                    available_skill_names(&skills)
                ));
            };
            let invocation_name = skill.invocation_name();
            if explicitly_requested && !skill.user_invocable {
                return failure_result(format!("技能 \"{}\" 禁止用户显式调用", skill.name));
            }
            if skill.disable_model_invocation && !explicitly_requested {
                return failure_result(format!("技能 \"{}\" 禁止模型调用", skill.name));
            }
            if !explicitly_requested && let Err(error) = self.ask_skill_permission(&skill).await {
                return failure_result(error);
            }
            match invocation::build_invocation_result(
                &skill,
                &self.workspace_dir,
                args.args.as_deref(),
                explicitly_requested,
            ) {
                Ok(result) => {
                    let source = skill_location(&skill, &self.workspace_dir);
                    let record =
                        match skills::invoked::InvokedSkillRecord::new(&invocation_name, &source, args.args)
                        {
                            Ok(record) => record.with_explicit_request(explicitly_requested),
                            Err(error) => return failure_result(error),
                        };
                    if let Some(context) = current_tool_use_context::<H>() {
                        context.record_invoked_skill(record);
                    }
                    result
                }
                Err(error) => failure_result(error),
            }
        }
    }
}

pub fn filter_delegate_skills<H: SkillHost>(skills: Vec<skills::Skill>) -> Vec<skills::Skill> {
    let Some(context) = current_tool_use_context::<H>() else {
        return skills;
    };
    filter_delegate_skills_for_context(skills, context.as_ref())
}

fn filter_delegate_skills_for_context<H: SkillHost>(
    skills: Vec<skills::Skill>,
    context: &ToolUseContext<H>,
) -> Vec<skills::Skill> {
    let Some((policy, defaults)) = context.delegate_skill_policy() else {
        return skills;
    };
    let available = skills.iter().map(|skill| skill.invocation_name().trim().to_lowercase())
        .filter(|id| !id.is_empty()).collect::<BTreeSet<_>>();
    let visible = match policy {
        config_agent::DelegateCapabilityPolicy::Strict => defaults.iter()
            .map(|id| id.trim().to_lowercase()).filter(|id| available.contains(id)).collect(),
        config_agent::DelegateCapabilityPolicy::Unrestricted => available,
    };
    skills
        .into_iter()
        .filter(|skill| visible.contains(&skill.invocation_name().trim().to_lowercase()))
        .collect()
}

/// 解析可信用户及仓库协议中的技能引用；精确插件链接只消歧被点名的技能。
pub fn explicitly_referenced_skill_names<'a>(
    skills: &[skills::Skill],
    sources: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<String> {
    let sources =
        sources.into_iter().map(plugin_install::skill_invocation::reference_text).collect::<Vec<_>>();
    let mut alias_counts = BTreeMap::<String, usize>::new();
    for name in skills.iter().flat_map(skills::Skill::invocation_aliases) {
        *alias_counts.entry(name.to_lowercase()).or_default() += 1;
    }
    let mut requested = BTreeSet::new();
    for skill in skills {
        let names = skill
            .invocation_aliases()
            .into_iter()
            .filter(|name| alias_counts.get(&name.to_lowercase()) == Some(&1))
            .collect::<Vec<_>>();
        let plugin_selected = skill
            .plugin_source
            .as_ref()
            .is_some_and(|source| sources.iter().any(|(_, ids)| ids.contains(&source.plugin_id)));
        let explicitly_named = names
            .iter()
            .any(|name| sources.iter().any(|(text, _)| text_contains_skill_reference(text, name)));
        // A plugin selection disambiguates a named skill; it does not invoke every skill.
        let selected_skill_named = plugin_selected
            && sources.iter().any(|(text, _)| {
                text_contains_skill_reference(text, &skill.name)
                    || skill
                        .invocation_aliases()
                        .iter()
                        .any(|name| text_contains_skill_reference(text, name))
            });
        if !explicitly_named && !selected_skill_named {
            continue;
        }
        requested.insert(skill.invocation_name().trim().to_lowercase());
        requested.extend(names.into_iter().map(|name| name.trim().to_lowercase()));
    }
    requested
}

/// 判断真实用户输入是否明确要求本轮使用技能，但没有指定技能名称。
pub fn user_explicitly_requests_skill_use(text: &str) -> bool {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return false;
    }
    let denied = [
        "不要使用技能",
        "不要加载技能",
        "不要调用技能",
        "别使用技能",
        "别加载技能",
        "禁止使用技能",
        "无需使用技能",
        "不必使用技能",
        "不使用技能",
        "不加载技能",
        "do not use skill",
        "do not load skill",
        "don't use skill",
        "don't load skill",
        "never use skill",
        "without using skill",
    ];
    if denied.iter().any(|phrase| text.contains(phrase)) {
        return false;
    }

    let has_skill_noun = text.contains("技能")
        || ["skill", "skills"].iter().any(|noun| text_contains_skill_reference(&text, noun));
    if !has_skill_noun {
        return false;
    }
    let has_action =
        ["使用", "加载", "调用", "启用", "运行", "执行"].iter().any(|action| text.contains(action))
            || ["use", "load", "invoke", "enable", "run", "execute"]
                .iter()
                .any(|action| text_contains_skill_reference(&text, action));
    if !has_action {
        return false;
    }

    let directive_markers =
        ["请", "先", "必须", "务必", "直接", "现在", "帮我", "please", "must", "first"];
    directive_markers.iter().any(|marker| text.contains(marker))
        || [
            "使用", "加载", "调用", "启用", "运行", "执行", "use", "load", "invoke", "enable",
            "run", "execute",
        ]
        .iter()
        .any(|action| text.starts_with(action))
}

/// 返回本轮可由用户泛化授权显式调用的技能名称及文件 ID。
pub fn user_invocable_skill_names(skills: &[skills::Skill]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for skill in skills.iter().filter(|skill| skill.user_invocable) {
        names.insert(skill.invocation_name().trim().to_lowercase());
        if let Some(file_id) = skill_file_id(skill) {
            names.insert(file_id.trim().to_lowercase());
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

pub fn skill_request_is_explicit<H: SkillHost>(name: &str) -> bool {
    let Some(context) = current_tool_use_context::<H>() else {
        return false;
    };
    if context.is_skill_explicitly_requested(name) {
        return true;
    }
    context
        .messages_view()
        .and_then(|messages| {
            messages.iter().rev().find(|message| {
                message.role == "user" && !message.content.trim().starts_with("<system-reminder>")
            })
        })
        .is_some_and(|message| {
            text_contains_skill_reference(
                &plugin_install::skill_invocation::reference_text(&message.content).0,
                name,
            )
        })
}

pub fn text_contains_skill_reference(text: &str, name: &str) -> bool {
    let text = text.to_lowercase();
    let name = name.trim().to_lowercase();
    if name.is_empty() {
        return false;
    }
    text.match_indices(&name).any(|(start, _)| {
        let end = start + name.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        before.is_none_or(|ch| !is_skill_name_char(ch))
            && after.is_none_or(|ch| !is_skill_name_char(ch))
    })
}

fn is_skill_name_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '-' | '_' | ':' | '@')
}

fn failure_result(error: String) -> ToolCallResult {
    ToolCallResult {
        data: json!({ "success": false, "error": error }),
        model_result: Value::String(error),
        telemetry: Some(tool_types::ToolCallTelemetry {
            success: false,
            ..tool_types::ToolCallTelemetry::default()
        }),
        ..ToolCallResult::default()
    }
}

/// 生成工具描述文本（非 WASM 平台）
#[cfg(not(target_arch = "wasm32"))]
fn build_description_text<H: SkillHost>(workspace_dir: &Path, root_config: &config::Config) -> String {
    prompt::build_description_text::<H>(workspace_dir, root_config)
}

/// 生成工具描述文本（WASM 平台）
///
/// 在 WebAssembly 环境下返回简化的英文描述。
/// 由于 WASM 版本不支持技能加载，仅返回基本说明。
///
/// # 返回值
///
/// 返回简化的英文工具描述
#[cfg(target_arch = "wasm32")]
fn build_description_text<H: SkillHost>(_workspace_dir: &Path, _root_config: &config::Config) -> String {
    prompt::build_description_text::<H>(_workspace_dir, _root_config)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn accessible_skills<H: SkillHost>(
    skills: Vec<skills::Skill>,
    context: Option<&ToolUseContext<H>>,
) -> Vec<skills::Skill> {
    if context.is_some_and(ToolUseContext::full_access_enabled) {
        return skills;
    }
    let agent_name = match context.and_then(ToolUseContext::agent_name) {
        Some(name) => name.to_string(),
        None => block_on::<H, _>(H::default_agent()).unwrap_or_else(|_| "main".to_string()),
    };
    let ruleset = block_on::<H, _>(H::permission_rules(&agent_name))
        .or_else(|| block_on::<H, _>(H::permission_rules("main")))
        .unwrap_or_default();

    skills
        .into_iter()
        .filter(|skill| {
            if context.is_some_and(|context| {
                context.delegated_skill_rules().iter().any(|rules| {
                    skill_permission_rule(skill, rules).action == permission_next::Action::Deny
                })
            }) {
                return false;
            }
            context.is_some_and(|context| skill_is_explicitly_requested(context, skill))
                || !matches!(
                    skill_permission_rule(skill, &ruleset).action,
                    permission_next::Action::Deny
                )
        })
        .collect()
}

// A qualified allow must not bypass a pre-existing denial on the raw skill name.
pub fn skill_permission_rule(
    skill: &skills::Skill,
    ruleset: &permission_next::Ruleset,
) -> permission_next::Rule {
    let legacy = permission_next::evaluate("skill", &skill.name, std::slice::from_ref(ruleset));
    if legacy.action == permission_next::Action::Deny {
        return legacy;
    }
    permission_next::evaluate("skill", &skill.invocation_name(), std::slice::from_ref(ruleset))
}

pub fn skill_is_explicitly_requested<H: SkillHost>(context: &ToolUseContext<H>, skill: &skills::Skill) -> bool {
    context.is_skill_explicitly_requested(&skill.invocation_name())
        || skill_file_id(skill)
            .as_deref()
            .is_some_and(|file_id| context.is_skill_explicitly_requested(file_id))
}

pub fn skill_file_id(skill: &skills::Skill) -> Option<String> {
    skill.file_id()
}

pub fn skill_matches_name(skill: &skills::Skill, requested: &str) -> bool {
    skill.invocation_aliases().iter().any(|name| name == requested)
}

pub fn skill_location(skill: &skills::Skill, workspace_dir: &Path) -> PathBuf {
    skill
        .location
        .clone()
        .unwrap_or_else(|| workspace_dir.join("skills").join(&skill.name).join("SKILL.md"))
}

pub fn available_skill_names(skills: &[skills::Skill]) -> String {
    let mut names = BTreeSet::new();
    for skill in skills {
        names.insert(skill.invocation_name());
        if let Some(id) = skill_file_id(skill) {
            names.insert(id);
        }
    }

    if names.is_empty() {
        "无".to_string()
    } else {
        names.into_iter().collect::<Vec<_>>().join(", ")
    }
}

pub fn skill_prompt_content(skill: &skills::Skill) -> String {
    prompt::skill_prompt_content(skill, None)
}

pub fn xml_escape(value: &str) -> String {
    let mut escaped = String::new();
    for ch in value.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// 在同步上下文中执行异步操作（非 WASM 平台）
///
/// 提供在同步环境中执行异步代码的能力，用于在 Lazy 初始化等场景中调用异步函数。
///
/// # 参数
///
/// - `fut`: 要执行的 Future
///
/// # 返回值
///
/// 返回 Future 的执行结果
///
/// # 实现策略
///
/// 1. 如果当前已经在 Tokio 运行时中，使用独立作用域线程承载临时运行时
/// 2. 如果不在运行时中，创建新的单线程运行时执行 Future
///
/// # Panics
///
/// 当无法创建新的 Tokio 运行时可能 panic
#[cfg(not(target_arch = "wasm32"))]
pub fn block_on<H: SkillHost, F>(fut: F) -> F::Output
where
    F: Future + Send,
    F::Output: Send,
{
    let fut = H::inherit_scope(fut);
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    tokio::runtime::Builder::new_multi_thread()
                        .worker_threads(1)
                        .enable_all()
                        .build()
                        .expect("failed to build tokio runtime")
                        .block_on(fut)
                })
                .join()
                .expect("tokio bridge thread panicked")
        })
    } else {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("failed to build tokio runtime")
            .block_on(fut)
    }
}

/// 将文件路径转换为 file:// URL 格式（非 WASM 平台）
///
/// 将相对或绝对文件路径转换为标准的 file:// URL 格式，
/// 用于在技能描述中提供可点击的文件链接。
///
/// # 参数
///
/// - `path`: 文件路径字符串
///
/// # 返回值
///
/// 返回 file:// URL 格式的字符串
///
/// # 示例
///
/// ```rust
/// let url = file_url("/path/to/file.md");
/// // 返回: "file:///path/to/file.md"
/// ```
pub fn file_url(path: &Path) -> String {
    let p = path.to_path_buf();
    // 转换为绝对路径
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
    };
    // 构造 file:// URL，统一使用正斜杠
    format!("file:///{}", abs.to_string_lossy().replace('\\', "/"))
}

/// 将目录路径转换为 file:// URL 格式（带尾部斜杠）（非 WASM 平台）
///
/// 将目录路径转换为 file:// URL，并确保以斜杠结尾，
/// 用于表示技能的基础目录 URL。
///
/// # 参数
///
/// - `dir`: 目录路径的 PathBuf 引用
///
/// # 返回值
///
/// 返回以斜杠结尾的 file:// URL 字符串
///
/// # 示例
///
/// ```rust
/// let url = base_dir_url(&PathBuf::from("/path/to/skill"));
/// // 返回: "file:///path/to/skill/"
/// ```
pub fn base_dir_url(dir: &Path) -> String {
    let mut s = format!("file:///{}", dir.to_string_lossy().replace('\\', "/"));
    // 确保以斜杠结尾
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

/// 为 SkillTool 实现 Tool trait
///
/// 提供技能工具的标准接口实现，包括工具名称、描述、参数 schema 和执行逻辑。
/// 该实现区分 WASM 和非 WASM 平台，在 WebAssembly 环境下禁用技能加载功能。
#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<H: SkillHost> Tool for SkillTool<H> {
    /// 返回工具名称
    ///
    /// # 返回值
    ///
    /// 固定返回 "skill"
    fn name(&self) -> &str {
        "skill"
    }

    /// 返回工具描述
    ///
    /// # 返回值
    ///
    /// 返回动态生成的工具描述文本，包含可用技能列表和使用指南
    fn description(&self) -> &str {
        self.description_text.as_ref()
    }

    /// 返回工具参数的 JSON Schema
    ///
    /// # 返回值
    ///
    /// 返回定义了 "name" 参数的 JSON Schema
    fn parameters_schema(&self) -> serde_json::Value {
        Self::schema()
    }

    /// 执行技能加载操作
    ///
    /// 根据提供的参数加载指定的技能，并将技能内容注入到对话上下文中。
    ///
    /// # 参数
    ///
    /// - `args`: JSON 格式的参数，必须包含 "name" 字段
    ///
    /// # 返回值
    ///
    /// 返回 ToolResult，包含：
    /// - success: true 表示成功，false 表示失败
    /// - output: 成功时返回技能内容（XML 格式）
    /// - error: 失败时返回错误信息
    ///
    /// # 执行流程（非 WASM 平台）
    ///
    /// 1. 检查安全策略，验证是否有执行权限
    /// 2. 解析参数，获取技能名称
    /// 3. 查找技能，如果不存在则返回可用技能列表
    /// 4. 请求权限确认（如需要）
    /// 5. 加载技能内容和相关文件列表
    /// 6. 返回格式化的技能内容
    ///
    /// # 错误情况
    ///
    /// - WASM 平台：返回 "skill 在 Web 版本不可用"
    /// - 安全策略拒绝：返回权限错误
    /// - 参数无效：返回参数错误信息
    /// - 技能不存在：返回可用技能列表
    /// - 权限被拒绝：返回权限拒绝信息
    async fn execute(&self, args: serde_json::Value) -> anyhow::Result<ToolResult> {
        let result = self.invoke(args).await;
        if result.is_success() {
            Ok(ToolResult { success: true, output: result.model_text(), error: None })
        } else {
            Ok(ToolResult { success: false, output: String::new(), error: result.error_text() })
        }
    }

    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        Ok(self.invoke(input).await)
    }
}

#[cfg(test)]
mod value_tests;

#[cfg(test)]
mod invocation_tests;
