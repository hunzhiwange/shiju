use crate::app::App;
use desktop_chat_input::input_panel::acp_options::reasoning_effort_option;
use desktop_chat_input::input_panel::reasoning_selector as domain;
use vw_api_acp_model::acp_model_source::AcpModelSource;
use vw_api_chat_identity::ReasoningEffortDto;

pub(crate) fn model_reasoning_effort_options(
    app: &App,
    model: &str,
) -> Vec<Option<ReasoningEffortDto>> {
    domain::model_reasoning_effort_options(&app.model_settings.providers, model)
}

pub(crate) struct SessionReasoning {
    pub options: Vec<Option<ReasoningEffortDto>>,
    pub current: Option<ReasoningEffortDto>,
}

pub(crate) fn session_reasoning(app: &App, model: &str) -> Option<SessionReasoning> {
    let runtime = app.current_session_runtime_ref();
    // Codex may not know a new OpenAI model yet. Prefer an advertised ACP
    // selector, including one saved by the gateway between turns.
    if let Some(runtime) = runtime.filter(|runtime| runtime.acp_agent.is_some())
        && (runtime.acp_agent.as_deref() != Some("codex")
            || runtime.acp_model_source != AcpModelSource::SessionModel
            || !model.starts_with("openai/")
            || reasoning_effort_option(&runtime.acp_options_state.options).is_some())
    {
        return None;
    }
    let options = model_reasoning_effort_options(app, model);
    if options.len() <= 1 {
        return None;
    }
    let current = runtime.and_then(|runtime| runtime.reasoning_effort);
    let current = current.filter(|value| options.contains(&Some(*value)));
    Some(SessionReasoning { options, current })
}
