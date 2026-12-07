use crate::app::{App, message::settings::model_catalog_directory};
use desktop_chat_input::input_panel::usage as domain;
use desktop_usage::view_types::UsageModelInfo;
use vw_api_acp_model::acp_model_source::AcpModelSource;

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

    let forced = app.forced_draft_model();
    let (auto_model, model) = runtime
        .map_or((app.session_state.auto_model, app.session_state.model.as_str()), |runtime| {
            (runtime.auto_model, runtime.model.as_str())
        });
    let model = if let Some(forced) = forced.as_deref() {
        forced
    } else if auto_model {
        domain::latest_reported_step(&app.chat_view.active_session_view_state.steps)?
            .model
            .as_deref()?
    } else {
        model
    };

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
            // Older sessions may store a bare model ID. Only use an unambiguous match.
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
    domain::Input {
        steps: &app.chat_view.active_session_view_state.steps,
        usage: &app.chat_view.usage,
        model: model_info(app).map(|info| domain::Model {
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
