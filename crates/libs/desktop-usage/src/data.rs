use session_ui_types as models;

pub struct UsageData {
    pub total_tokens: i64,
    pub session: Option<models::ChatSession>,
    #[allow(dead_code)]
    pub session_id: String,
    pub message_count: usize,
    pub call_count: usize,
    pub session_title: String,
    pub last_step_input_tokens: i64,
    pub last_step_output_tokens: i64,
    pub last_step_cached_tokens: i64,
    pub last_step_reasoning_tokens: i64,
    pub last_step_total_tokens: i64,
    pub user_msgs: usize,
    pub assistant_msgs: usize,
    pub system_msgs: usize,
    pub tool_msgs: usize,
}

impl UsageData {
    pub fn from_parts(
        usage: &models::TokenUsage, active_session_id: Option<&String>,
        chat: &[models::ChatMessage], session_info: Option<&session_info::Info>,
        calls: &[serde_json::Value], steps: &[models::ChatSessionStep], updated_ms: u64,
        locale: config_ui::DesktopLocale,
    ) -> Self {
        let i18n = desktop_i18n::I18n::new(locale);
        let total_tokens = usage.input_tokens
            + usage.output_tokens
            + usage.cached_tokens
            + usage.reasoning_tokens;
        let session_id =
            active_session_id.cloned().unwrap_or_else(|| i18n.__("暂无").to_string());
        let message_count = chat.len();

        let session_title =
            session_info.map(|info| info.title.as_str()).unwrap_or(i18n.__("暂无")).to_string();
        let session = active_session_id.map(|id| models::ChatSession {
            id: id.clone(),
            title: session_title.clone(),
            messages: Vec::new(),
            message_ids: Vec::new(),
            calls: calls.to_vec(),
            steps: steps.to_vec(),
            created_ms: session_info.map(|info| info.time.created).unwrap_or_default(),
            updated_ms: session_info
                .map(|info| info.time.updated)
                .unwrap_or(updated_ms),
        });
        let call_count = session.as_ref().map(|session| session.calls.len()).unwrap_or_default();

        let last_step_usage = session
            .as_ref()
            .and_then(|session| {
                latest_reported_usage(&session.steps)
            })
            .cloned();
        let last_step_input_tokens = last_step_usage.as_ref().map(|u| u.input_tokens).unwrap_or(0);
        let last_step_output_tokens =
            last_step_usage.as_ref().map(|u| u.output_tokens).unwrap_or(0);
        let last_step_cached_tokens =
            last_step_usage.as_ref().map(|u| u.cached_tokens).unwrap_or(0);
        let last_step_reasoning_tokens =
            last_step_usage.as_ref().map(|u| u.reasoning_tokens).unwrap_or(0);
        let last_step_total_tokens = last_step_input_tokens
            + last_step_output_tokens
            + last_step_cached_tokens
            + last_step_reasoning_tokens;

        let (user_msgs, assistant_msgs, system_msgs, tool_msgs) = {
            let mut u = 0usize;
            let mut a = 0usize;
            let mut sys = 0usize;
            let mut tool = 0usize;
            for m in chat {
                match m.role {
                    models::ChatRole::User => u += 1,
                    models::ChatRole::Assistant => a += 1,
                    models::ChatRole::System | models::ChatRole::Developer => sys += 1,
                    models::ChatRole::Tool => tool += 1,
                }
            }
            (u, a, sys, tool)
        };

        Self {
            total_tokens,
            session,
            session_id,
            message_count,
            call_count,
            session_title,
            last_step_input_tokens,
            last_step_output_tokens,
            last_step_cached_tokens,
            last_step_reasoning_tokens,
            last_step_total_tokens,
            user_msgs,
            assistant_msgs,
            system_msgs,
            tool_msgs,
        }
    }
}

fn latest_reported_usage(steps: &[models::ChatSessionStep]) -> Option<&models::TokenUsage> {
    steps.iter().rev().find(|step| step.usage.input_tokens > 0).map(|step| &step.usage)
}
