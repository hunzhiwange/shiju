use crate::app::{App, message::settings::model_catalog_directory};
use desktop_chat_input::input_panel::usage as domain;
use desktop_usage::view_types::UsageModelInfo;
use session_ui_types::{ChatSessionStep, TokenUsage};
use std::sync::LazyLock;
use vw_api_acp_model::acp_model_source::AcpModelSource;

static EMPTY: LazyLock<TokenUsage> = LazyLock::new(TokenUsage::default);

fn session_usage(app: &App) -> (&[ChatSessionStep], &TokenUsage) {
    if app.session_state.active_session_id.is_none() {
        return (&[], &EMPTY);
    }
    (&app.chat_view.active_session_view_state.steps, &app.chat_view.usage)
}

pub(crate) fn model_info(app: &App) -> Option<UsageModelInfo> {
    if app.model_settings.catalog_directory != model_catalog_directory(app) {
        return None;
    }
    let runtime = app.current_session_runtime_ref();
    if runtime.is_some_and(|runtime| {
        runtime.is_employee_chat()
            || (runtime.acp_agent.is_some() && runtime.acp_model_source == AcpModelSource::CliLocal)
    }) {
        return None;
    }

    let runtime = app.current_session_runtime();
    let model = if runtime.model.trim().is_empty() {
        domain::latest_reported_step(session_usage(app).0)
            .and_then(|step| step.model.clone())
            .or_else(|| app.chat_model_for_send(&runtime))
    } else {
        app.chat_model_for_send(&runtime)
    }?;

    catalog_info(app, &model)
}

fn catalog_info(app: &App, model: &str) -> Option<UsageModelInfo> {
    let providers = &app.model_settings.providers;
    let (provider, model) = model
        .split_once('/')
        .and_then(|(provider_id, model_id)| {
            let provider = providers.iter().find(|provider| provider.id == provider_id)?;
            let model =
                provider.models.iter().find(|model| model.enabled && model.id == model_id)?;
            Some((provider, model))
        })
        .or_else(|| {
            let mut matches = providers.iter().filter_map(|provider| {
                let entry =
                    provider.models.iter().find(|entry| entry.enabled && entry.id == model)?;
                Some((provider, entry))
            });
            let first = matches.next()?;
            matches.next().is_none().then_some(first)
        })?;

    desktop_usage::model_info::from_catalog(
        &provider.id,
        &provider.name,
        &model.id,
        &model.name,
        &model.detail,
    )
}

pub(crate) fn input(app: &App) -> domain::Input<'_> {
    let (steps, usage) = session_usage(app);
    usage_input(steps, usage, model_info(app))
}

pub(super) fn parked_input<'a>(
    app: &'a App,
    pane: super::ComposerPane<'a>,
    model: &str,
) -> domain::Input<'a> {
    let (steps, usage) = pane
        .session
        .and_then(|id| app.session_state.session_view_cache.peek(id))
        .map(|snapshot| snapshot.usage())
        .unwrap_or((&[], &EMPTY));
    let info = if pane.project == app.navigation_tabs.project_path.as_deref()
        && app.model_settings.catalog_directory == model_catalog_directory(app)
    {
        catalog_info(app, model)
    } else {
        None
    };
    usage_input(steps, usage, info)
}

fn usage_input<'a>(
    steps: &'a [ChatSessionStep],
    usage: &'a TokenUsage,
    info: Option<UsageModelInfo>,
) -> domain::Input<'a> {
    domain::Input {
        steps,
        usage,
        model: info.map(|info| domain::Model {
            input_limit: info.input_limit,
            context_limit: info.context_limit,
            cost_input_per_million: info.cost_input_per_million,
            cost_output_per_million: info.cost_output_per_million,
            limit_is_default: info.limit_is_default,
        }),
    }
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
