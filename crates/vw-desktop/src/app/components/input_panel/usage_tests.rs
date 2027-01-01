use super::{domain, input, model_info};
use crate::app::{App, message};
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use session_ui_types::ChatSessionStep;
use vw_api_chat_identity::ReasoningEffortDto;

fn catalog_model(id: &str, context_limit: u64, input_limit: u64) -> ModelSummary {
    ModelSummary {
        id: id.to_owned(),
        name: id.to_owned(),
        enabled: true,
        toolcall: true,
        attachment: true,
        context_limit,
        detail: serde_json::json!({
            "api": {"id": id, "adapter": "openai-responses"},
            "limit": {"context": context_limit, "input": input_limit, "output": 16_000},
            "capabilities": {
                "reasoning": true,
                "reasoning_options": [{"type":"effort","values":["medium","high"]}],
            },
        }),
    }
}

fn step(model: &str, input_tokens: i64) -> ChatSessionStep {
    ChatSessionStep {
        index: 1,
        turn_id: None,
        started_ms: 1,
        finished_ms: None,
        start_snapshot_path: None,
        finish_snapshot_path: None,
        usage: session_ui_types::TokenUsage { input_tokens, ..Default::default() },
        cost_usd: None,
        finish_reason: None,
        model: Some(model.to_owned()),
        tool_timings: Vec::new(),
    }
}

#[test]
fn draft_ignores_previous_usage_without_erasing_history() {
    let (mut app, _) = App::new();
    app.session_state.active_session_id = None;
    app.chat_view.active_session_view_state.steps = vec![step("openai/gpt-6.2-sol", 24_128)];
    app.chat_view.usage.input_tokens = 30_000;

    let (tokens, _, cost, total) = domain::get_usage_details(input(&app));
    assert_eq!((tokens, cost, total), (0, 0.0, 0));
    assert_eq!(domain::get_usage_rate_percent(input(&app)), 0.0);

    app.session_state.active_session_id = Some("usage-test".into());
    let (tokens, _, _, total) = domain::get_usage_details(input(&app));
    assert_eq!((tokens, total), (24_128, 30_000));
}

#[test]
fn composer_usage_tracks_the_selected_model_and_last_automatic_step() {
    let (mut app, _) = App::new();
    app.session_state.active_session_id = Some("usage-test".into());
    app.model_settings.catalog_directory = super::model_catalog_directory(&app);
    app.model_settings.providers = vec![ProviderModelsSummary {
        id: "openai".into(),
        name: "OpenAI".into(),
        models: vec![
            catalog_model("gpt-6.2-sol", 116_000, 100_000),
            catalog_model("gpt-6.2-astra", 216_000, 200_000),
        ],
    }];
    app.chat_view.active_session_view_state.steps =
        vec![step("openai/gpt-6.2-sol", 80_000), step("openai/gpt-6.2-astra", 0)];
    let runtime = app.current_session_runtime_mut();
    runtime.model = "openai/gpt-6.2-sol".into();

    assert_eq!(model_info(&app).unwrap().context_limit, 116_000);
    assert_eq!(domain::get_usage_rate_percent(input(&app)), 80.0);

    let _ = message::chat::update(
        &mut app,
        message::ChatMessage::ReasoningEffortSelected(Some(ReasoningEffortDto::High)),
    );
    assert_eq!(app.current_session_runtime().reasoning_effort, Some(ReasoningEffortDto::High));
    assert_eq!(domain::get_usage_rate_percent(input(&app)), 80.0);

    let _ = message::chat::update(
        &mut app,
        message::ChatMessage::ModelSelected("openai/gpt-6.2-astra".into()),
    );
    assert_eq!(domain::get_usage_rate_percent(input(&app)), 40.0);

    app.current_session_runtime_mut().model.clear();
    assert_eq!(domain::get_usage_rate_percent(input(&app)), 80.0);

    app.model_settings.catalog_directory = Some("other-project".into());
    assert!(model_info(&app).is_none());
}
