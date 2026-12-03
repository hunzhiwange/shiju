//! Validate and persist a source choice before the desktop displays it as selected.
use vw_api_acp_model::{
    acp_model_source::{
        AcpModelSource, AcpModelSourceCapability, AcpModelSourceRejectionReason as Reason,
        AcpModelSourceUpdate,
    },
    acp_session::AcpSessionOptions,
};

pub async fn select<H: SelectionHost>(
    session: &str,
    directory: &str,
    update: AcpModelSourceUpdate,
) -> Result<AcpSessionOptions, String> {
    let _guard = super::lifecycle::try_lock(&H::tenant(), session, directory)?;
    let store = H::open_selection(session, directory).map_err(|e| e.to_string())?;
    let previous = store.read().map_err(|e| e.to_string())?;
    if previous.as_ref().is_some_and(super::lifecycle::Selection::has_started) {
        return Err("changing a session model requires a new session".into());
    }
    let options = validate::<H>(session, &update).await?;
    let model = options.selected_model.clone().expect("validation returns the selection");
    let changed =
        previous.as_ref().is_none_or(|old| old.agent != update.agent || old.model != model);
    let generation = previous
        .as_ref()
        .map_or(0, |old| old.generation)
        .checked_add(u64::from(changed))
        .ok_or("ACP source generation exhausted")?;
    let record_id = if changed {
        String::new()
    } else {
        previous.as_ref().map(|old| old.record_id.clone()).unwrap_or_default()
    };
    store
        .commit(&super::lifecycle::Selection {
            agent: update.agent,
            model,
            generation,
            record_id,
        })
        .map_err(|e| e.to_string())?;
    Ok(options)
}

/// Check a draft or session selection without opening or writing its selection store.
pub async fn validate<H: SelectionHost>(
    session: &str,
    update: &AcpModelSourceUpdate,
) -> Result<AcpSessionOptions, String> {
    let config = H::config().await.map_err(|e| e.to_string())?;
    if acp_agent_registry::agent_registry::built_in_agent_key(&update.agent).is_none()
        && !config.acp.contains_key(&update.agent)
    {
        return Err("Unknown ACP agent".into());
    }
    let mut options = AcpSessionOptions::default();
    H::annotate_model_source(&mut options, &update.agent);
    validate_source_capability(&options.model_source_capabilities, update.selection.source)
        .map_err(Reason::message)?;
    let mut model = update.selection.clone();
    match model.source {
        AcpModelSource::CliLocal => {
            model.provider_id = None;
            model.model = None;
        }
        AcpModelSource::SessionModel => {
            let resolved = H::resolve_model(model.model.clone(), &update.agent)
                .await
                .map_err(|_| Reason::ModelUnavailable.message())?;
            if model.provider_id.as_ref().is_some_and(|id| *id != resolved.provider_id) {
                return Err(Reason::ModelUnavailable.message().into());
            }
            let provider = H::provider(&resolved)
                .await
                .map_err(|error| {
                    if matches!(
                        error.downcast_ref::<agent_provider::provider::CatalogError>(),
                        Some(agent_provider::provider::CatalogError::ConnectionRequired(_))
                    ) {
                        Reason::MissingCredentials.message()
                    } else {
                        Reason::ModelUnavailable.message()
                    }
                })?
                .ok_or(Reason::ModelUnavailable.message())?;
            let auth = if resolved.connection().is_none() {
                agent_auth::get(&resolved.provider_id)
            } else {
                None
            };
            super::request::validate_session_model(
                &update.agent,
                &resolved,
                &provider,
                auth.as_ref(),
            )
            .map_err(|error| match error {
                crate::Error::Api(error) => crate::prompt::assistant_error_to_string(&error),
                error => error.to_string(),
            })?;
            let (_, command) = super::config::lookup_acp_command(
                &config,
                &resolved,
                &serde_json::json!({"acp_agent": &update.agent}),
            )
            .ok_or(Reason::UnsupportedCli.message())?;
            let command = super::config::normalize_acp_agent_config(&update.agent, &command);
            // Exercise the same protocol/configuration boundary as a real launch, then
            // revoke its short-lived relay. No prompt or CLI process is started here.
            drop(
                H::prepare_launch(&update.agent, &command, &resolved, session)
                    .await
                    .map_err(|e| e.to_string())?,
            );
            // Auto is resolved again at each user turn; preserve the user's auto choice.
            if model.model.as_deref() != Some("auto") {
                model.model = Some(format!("{}/{}", resolved.provider_id, resolved.id));
                model.provider_id = Some(resolved.provider_id);
            }
        }
    }
    options.acp_model_source = model.source;
    options.selected_model = Some(model);
    Ok(options)
}

pub(super) fn validate_source_capability(
    capabilities: &[AcpModelSourceCapability],
    source: AcpModelSource,
) -> Result<(), Reason> {
    capabilities.iter().find_map(|capability| match capability {
        AcpModelSourceCapability::Supported { source: supported } if *supported == source => {
            Some(Ok(()))
        }
        AcpModelSourceCapability::Unsupported { source: rejected, reason } if *rejected == source => {
            Some(Err(*reason))
        }
        _ => None,
    }).unwrap_or(Err(Reason::UnsupportedCli))
}

/// Trusted catalog resolution for the existing source-selection call path.
pub trait SelectionHost: super::host::Host {
    fn annotate_model_source(options: &mut AcpSessionOptions, agent: &str);
    fn resolve_model(
        model: Option<String>,
        agent: &str,
    ) -> super::host::HostFuture<'_, Result<model_types::Model, String>>;
    fn provider(
        model: &model_types::Model,
    ) -> super::host::HostFuture<'_, anyhow::Result<Option<model_types::Info>>>;
}
