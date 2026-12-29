//! Controlled ACP children use the gateway's model binding and a fresh, tool-free turn.
use crate::session::llm::NativeOptionsHost;
use llm_runtime::acp::{
    config::{lookup_acp_command, parse_acp_options},
    host::Host,
    source_selection::SelectionHost,
};
use serde_json::{Value, json};
use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::ACP_NATIVE_SELECTION};
use vw_api_session::CollaborationError as Error;

/// Catalog reads must not prepare a launch profile, start a relay or write a selection.
pub(crate) async fn preflight(
    config: &config_aggregate::Config,
    key: &str,
    directory: &str,
    backend: &str,
    requested: &str,
) -> Result<(), Error> {
    let unsupported = Error::InsufficientCapability;
    gateway_session::acp_options::controlled_backend(backend, AcpModelSource::SessionModel)?;
    let model = NativeOptionsHost::resolve_model(Some(requested.to_owned()), backend)
        .await
        .map_err(|_| Error::MissingModel)?;
    if format!("{}/{}", model.provider_id, model.id) != requested {
        return Err(Error::ModelConflict);
    }
    let provider =
        NativeOptionsHost::provider(&model).await.ok().flatten().ok_or(Error::MissingModel)?;
    let auth = model.connection().is_none().then(|| agent_auth::get(&model.provider_id)).flatten();
    llm_runtime::acp::request::validate_session_model(backend, &model, &provider, auth.as_ref())
        .map_err(|_| Error::MissingModel)?;
    llm_runtime::acp::model_source::drivers::validate_model_route(
        backend,
        &model.api,
        &model.provider_id,
        model.capabilities.toolcall,
    )
    .map_err(|_| unsupported)?;
    let (_, command) =
        lookup_acp_command(config, &model, &json!({"acp_agent":backend})).ok_or(unsupported)?;
    if !model.capabilities.toolcall
        || !command.env.is_empty()
        || command.args != ["acp"]
        || acp_agent_registry::verify_reviewed_agent_executable(backend, &command.command).is_err()
    {
        return Err(unsupported);
    }
    let mut options =
        json!({"agent":key,"acp_agent":backend,"acp_test":true,"acp_model_source":"session_model"});
    bind(&mut options)?;
    let mut parsed = parse_acp_options(&options, backend, &command).map_err(|_| unsupported)?;
    NativeOptionsHost::agent_defaults(
        config,
        &options,
        backend,
        std::path::Path::new(directory),
        &mut parsed,
        &Value::Null,
    )
    .await
    .map_err(|_| Error::Denied)?;
    if parsed.full_access
        || parsed.permission_mode != Some(acp_types::PermissionMode::DenyAll)
        || !parsed.mcp_servers.is_empty()
        || !parsed.skill_mounts.is_empty()
    {
        return Err(unsupported);
    }
    Ok(())
}

/// Called only after the ordinary gateway has resolved the child session binding.
/// No caller-supplied native patch, replay or permission override is accepted.
pub(crate) fn bind(options: &mut Value) -> Result<AcpModelSource, Error> {
    let source = serde_json::from_value(options["acp_model_source"].clone())
        .map_err(|_| Error::ModelConflict)?;
    let backend = options["acp_agent"].as_str().ok_or(Error::Denied)?;
    gateway_session::acp_options::controlled_backend(backend, source)?;
    if options["acp_test"] != true
        || [
            ACP_NATIVE_SELECTION,
            "acp_history_strategy",
            "acp_session_model",
            "acp_session_mode",
            "acp_session_config",
            "acp_permission_mode",
            "acp_non_interactive_permissions",
        ]
        .iter()
        .any(|key| options.get(*key).is_some())
    {
        return Err(Error::Denied);
    }
    options["full_access"] = json!(false);
    options["disable_tools"] = json!(true);
    options["delegate_default_allowed_skills"] = json!([]);
    options["delegate_trusted_user_selected_skills"] = json!([]);
    options["allowed_tools"] = json!([]);
    options["acp_allowed_tools"] = json!([]);
    options["acp_permission_mode"] = json!("deny-all");
    options["acp_non_interactive_permissions"] = json!("deny");
    options["acp_force_new_session"] = json!(true);
    options["acp_close_client_after_request"] = json!(true);
    options["acp_history_strategy"] = json!("discard");
    Ok(source)
}

pub(crate) fn terminal(reason: Option<&str>) -> Result<(), Error> {
    match reason {
        Some("stop") => Ok(()),
        Some("cancelled") => Err(Error::Cancelled),
        Some("refusal") => Err(Error::Denied),
        Some("session_changed") => Err(Error::OwnershipLost),
        _ => Err(Error::MissingEvidence),
    }
}

#[cfg(test)]
#[path = "collaboration_acp_tests.rs"]
mod tests;
