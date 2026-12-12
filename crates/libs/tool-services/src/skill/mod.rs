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

#[derive(Debug, Clone, Deserialize)]
pub struct Args {
    #[serde(alias = "name", alias = "skill_name")]
    pub skill: String,
    #[serde(default)]
    pub args: Option<String>,
}

#[derive(Clone)]
pub struct SkillTool<H: SkillHost> {
    pub _host: PhantomData<H>,
    pub security: Arc<SecurityPolicy>,
    pub session_id: String,
    pub force_prompt_on_allow: bool,
    pub workspace_dir: PathBuf,
    pub root_config: Arc<config::Config>,
    pub description_text: Arc<str>,
}

impl<H: SkillHost> SkillTool<H> {
    pub fn new(security: Arc<SecurityPolicy>, session_id: String) -> Self {
        Self::new_with_mode(security, session_id, false)
    }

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

    #[cfg(not(target_arch = "wasm32"))]
    async fn ask_skill_permission(
        &self,
        skill: &skills::Skill,
        explicitly_requested: bool,
    ) -> Result<(), String> {
        let name = skill.invocation_name();
        let context = current_tool_use_context::<H>();
        if context.as_deref().is_some_and(|context| skill_is_denied_by_context(context, skill)) {
            return Err(format!("Denied: 权限不足：不允许使用权限：skill（目标：{name}）"));
        }
        if context.as_deref().is_some_and(ToolUseContext::full_access_enabled) {
            return Ok(());
        }
        let agent_name = match context.as_deref()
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

        let mut rule = skill_permission_rule(skill, &ruleset);
        if let Some(context) = context.as_deref() {
            for inherited in context.delegated_skill_rules() {
                let parent_rule = skill_permission_rule(skill, inherited);
                if rule.action == permission_next::Action::Allow
                    && parent_rule.action == permission_next::Action::Ask
                {
                    rule = parent_rule;
                }
            }
        }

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
            permission_next::Action::Ask if explicitly_requested => Ok(()),
            permission_next::Action::Ask => {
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

                let answers = H::ask(question::AskInput {
                    session_id: self.session_id.clone(),
                    questions,
                    tool: None,
                })
                .await
                .map_err(|e| format!("Denied: {e}"))?;

                let choice =
                    answers.first().and_then(|a| a.first()).map(|s| s.as_str()).unwrap_or("reject");
                match choice {
                    "once" => Ok(()),
                    "always" => {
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
            if let Err(error) = self.ask_skill_permission(&skill, explicitly_requested).await {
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

pub fn explicitly_referenced_skill_names<'a>(
    skills: &[skills::Skill],
    sources: impl IntoIterator<Item = &'a str>,
) -> BTreeSet<String> {
    use plugin_install::skill_invocation::{reference_text, skill_mentions};

    let mut alias_counts = BTreeMap::<String, usize>::new();
    for name in skills.iter().flat_map(skills::Skill::invocation_aliases) {
        *alias_counts.entry(name.to_lowercase()).or_default() += 1;
    }

    let mut requested = BTreeSet::new();
    for source in sources {
        let (text, plugin_ids) = reference_text(source);
        let (mut names, paths) = skill_mentions(&text);
        if let Some((_, selection)) = text.rsplit_once("<session_control_selection>\n")
            && let Some((selection, _)) = selection.split_once("\n</session_control_selection>")
        {
            names.extend(selection.lines()
                .filter_map(|line| line.strip_prefix("技能："))
                .flat_map(|ids| ids.split(','))
                .map(|id| id.trim().to_lowercase()));
        }
        for skill in skills {
            let aliases = skill.invocation_aliases();
            let unique_aliases = aliases.iter().map(|name| name.to_lowercase()).filter(|name| {
                alias_counts.get(name) == Some(&1)
            });
            let selected_by_name = unique_aliases.clone().any(|name| names.contains(&name));
            let selected_by_path = !paths.is_empty() && skill.location.as_ref().is_some_and(|location| {
                let canonical = location.canonicalize().ok();
                paths.iter().map(Path::new).any(|path| {
                    path == location.as_path() || canonical.as_deref() == Some(path)
                })
            });
            let selected_by_plugin = skill.plugin_source.as_ref().is_some_and(|source| {
                plugin_ids.contains(&source.plugin_id) && names.contains(&skill.name.to_lowercase())
            });
            if selected_by_name || selected_by_path || selected_by_plugin {
                requested.insert(skill.invocation_name().to_lowercase());
                requested.extend(unique_aliases);
            }
        }
    }
    requested
}

pub fn skill_request_is_explicit<H: SkillHost>(name: &str) -> bool {
    current_tool_use_context::<H>()
        .is_some_and(|context| context.is_skill_explicitly_requested(name))
}

pub fn explicit_preload_names<H: tool_context::host::ContextHost>(
    skills: &[skills::Skill],
    context: &ToolUseContext<H>,
) -> BTreeSet<String> {
    skills.iter().filter_map(|skill| {
        let name = skill.invocation_name();
        (context.is_skill_explicitly_requested(&name)
            && context.delegated_tool_is_allowed("skill")
            && context.native_permission_action("skill", &[], &name)
                == permission_next::Action::Allow
            && context.native_permission_action("skill", &[], &skill.name)
                == permission_next::Action::Allow)
            .then(|| name.to_lowercase())
    }).collect()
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

#[cfg(not(target_arch = "wasm32"))]
fn build_description_text<H: SkillHost>(workspace_dir: &Path, root_config: &config::Config) -> String {
    prompt::build_description_text::<H>(workspace_dir, root_config)
}

#[cfg(target_arch = "wasm32")]
fn build_description_text<H: SkillHost>(_workspace_dir: &Path, _root_config: &config::Config) -> String {
    prompt::build_description_text::<H>(_workspace_dir, _root_config)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn accessible_skills<H: SkillHost>(
    skills: Vec<skills::Skill>,
    context: Option<&ToolUseContext<H>>,
) -> Vec<skills::Skill> {
    let full_access = context.is_some_and(ToolUseContext::full_access_enabled);
    let ruleset = (!full_access).then(|| {
        let agent_name = match context.and_then(ToolUseContext::agent_name) {
            Some(name) => name.to_string(),
            None => block_on::<H, _>(H::default_agent()).unwrap_or_else(|_| "main".to_string()),
        };
        block_on::<H, _>(H::permission_rules(&agent_name))
            .or_else(|| block_on::<H, _>(H::permission_rules("main")))
            .unwrap_or_default()
    });

    skills
        .into_iter()
        .filter(|skill| {
            !context.is_some_and(|context| skill_is_denied_by_context(context, skill))
                && ruleset.as_ref().is_none_or(|rules| {
                    skill_permission_rule(skill, rules).action != permission_next::Action::Deny
                })
        })
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn skill_is_denied_by_context<H: SkillHost>(context: &ToolUseContext<H>, skill: &skills::Skill) -> bool {
    context.native_permission_action("skill", &[], &skill.invocation_name())
        == permission_next::Action::Deny
        || context.native_permission_action("skill", &[], &skill.name)
            == permission_next::Action::Deny
        || context.delegated_skill_rules().iter().any(|rules| {
            skill_permission_rule(skill, rules).action == permission_next::Action::Deny
        })
}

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
    skill.invocation_aliases().iter().any(|name| name.eq_ignore_ascii_case(requested.trim()))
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

pub fn file_url(path: &Path) -> String {
    let p = path.to_path_buf();
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")).join(p)
    };
    format!("file:///{}", abs.to_string_lossy().replace('\\', "/"))
}

pub fn base_dir_url(dir: &Path) -> String {
    let mut s = format!("file:///{}", dir.to_string_lossy().replace('\\', "/"));
    if !s.ends_with('/') {
        s.push('/');
    }
    s
}

#[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
#[cfg_attr(not(target_arch = "wasm32"), async_trait)]
impl<H: SkillHost> Tool for SkillTool<H> {
    fn name(&self) -> &str {
        "skill"
    }

    fn description(&self) -> &str {
        self.description_text.as_ref()
    }

    fn parameters_schema(&self) -> serde_json::Value {
        Self::schema()
    }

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
