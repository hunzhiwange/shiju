use super::*;

pub fn request_full_access_enabled(options: &Value) -> bool {
    options.get("full_access").and_then(Value::as_bool).unwrap_or(false)
}

pub fn with_request_model_context<H: RunnerHost>(
    mut context: ToolUseContext<H::CtxHost>,
    request_model: Option<&str>,
) -> ToolUseContext<H::CtxHost> {
    let Some(request_model) = request_model.map(str::trim).filter(|value| !value.is_empty()) else {
        return context;
    };
    if let Some((provider, model)) = request_model.split_once('/')
        && !provider.trim().is_empty()
        && !model.trim().is_empty()
    {
        context =
            context.with_provider(provider.trim().to_string()).with_model(model.trim().to_string());
    } else {
        context = context.with_model(request_model.to_string());
    }
    context
}

pub(super) fn validate_native_request<H: RunnerHost>(req: &Request<H>) -> Result<(), String> {
    let Some(selection) = vw_api_chat::chat::read_acp_native_selection(&req.options)? else {
        return Ok(());
    };
    let backend = req.options["acp_agent"].as_str().filter(|name| !name.trim().is_empty());
    if backend.is_none()
        || req.model.is_some()
        || req.options["acp_model_source"] != "cli_local"
        || selection.is_some_and(|value| Some(value.backend.as_str()) != backend)
        || ["acp_session_config", "acp_session_mode", "acp_session_model", "reasoning_effort",
            "thought_level"].iter().any(|key| req.options.get(*key).is_some())
    {
        return Err("native selection conflicts with the ACP request".into());
    }
    Ok(())
}

pub fn resolve_request_model<H: RunnerHost>(
    req: &Request<H>,
) -> Result<ResolvedRequestModel, String> {
    let acp_requested = is_acp_request(&req.options);
    let cli_local = acp_requested
        && H::acp_model_source(&req.options)?
            == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal;
    if cli_local {
        let model = req
            .options
            .get("acp_agent")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|model| !model.is_empty())
            .unwrap_or("acp");
        return Ok(ResolvedRequestModel::new(
            format!("acp/{model}"),
            model_types::ModelLimit { context: 8192, input: None, output: 4096 },
        ));
    }

    let requested_provider = req
        .model
        .as_deref()
        .and_then(|model| model.trim().split_once('/').map(|(provider, _)| provider));
    let providers = H::providers(requested_provider)?;
    let candidates = providers
        .values()
        .flat_map(|info| info.models.values())
        .filter(|model| !H::is_acp_model(model))
        .cloned()
        .collect::<Vec<_>>();
    let default;
    let requested = if model_types::uses_default_model(req.model.as_deref()) {
        default = H::default_model()?;
        default.as_str()
    } else {
        req.model.as_deref().expect("explicit model request").trim()
    };
    let selected = {
        let matches = candidates
            .into_iter()
            .filter(|candidate| {
                if let Some((provider, model)) = requested.split_once('/') {
                    candidate.provider_id == provider && candidate.id == model
                } else {
                    candidate.id == requested
                }
            })
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [model] => model.clone(),
            [] => return Err(format!("未找到模型：{requested}")),
            _ => return Err(format!("模型ID存在歧义：{requested}，请使用 provider/model")),
        }
    };

    let model_ref = format!("{}/{}", selected.provider_id, selected.id);
    if !acp_requested && !(selected.capabilities.input.text && selected.capabilities.output.text) {
        return Err(format!(
            "请为当前会话选择支持文本输入和输出的模型。当前模型为 {model_ref}。"
        ));
    }
    let limit = selected.limit.clone();
    let uses_relay = !acp_requested && selected.connection().is_some();
    if acp_requested
        && llm_runtime::prompt::validate_acp_model_connection(
            &selected,
            req.options["acp_agent"].as_str(),
        )?
        .is_some()
    {
        let _ = llm_runtime::prompt::TURN_CONNECTION_MODELS.try_with(|models| {
            models
                .lock()
                .expect("turn model lock")
                .entry(Some(model_ref.clone()))
                .or_insert(selected);
        });
    }
    Ok(ResolvedRequestModel { model: model_ref, limit, uses_relay })
}

pub fn ensure_persistent_request_message_id<H: RunnerHost>(
    req: &mut Request<H>,
) -> Result<(), String> {
    if req.persist_app_session_artifacts && req.assistant_message_id.is_none() {
        req.assistant_message_id = Some(H::message_id().map_err(|error| error.to_string())?);
    }
    Ok(())
}

#[cfg(test)]
#[path = "runner_model_tests.rs"]
mod tests;
