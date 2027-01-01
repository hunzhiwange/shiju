//! Apply only live, host-authorized controls under the session and prompt locks.
use super::native_modes::launch_entry;
use super::native_options::{NativeAccess, project_native_catalog};
use acp_access_policy::session_mode_preference as preference;
use acp_client::AcpClient;
use acp_types::{NativeControls, SessionRecord};
use agent_client_protocol::SessionConfigOptionValue as Wire;
use vw_api_acp_model::{acp_model_source::AcpModelSource, native_options::*};

pub(super) fn access(backend: &str, record: &SessionRecord) -> NativeAccess {
    if record.agent_command.starts_with("vw-session-model:")
        || backend == acp_agent_registry::EMPLOYEE_ACP_BACKEND
    {
        NativeAccess::Restricted
    } else if record.agent_config.as_ref().is_some_and(|cfg| {
        cfg.env.is_empty()
            && acp_agent_registry::agent_registry::built_in_agent_key(backend) == Some(backend)
            && acp_agent_registry::reviewed_agent_command(backend)
                .ok()
                .flatten()
                .is_some_and(|(command, args)| command == cfg.command && args == cfg.args)
    }) {
        NativeAccess::VerifiedBuiltin
    } else {
        NativeAccess::Custom
    }
}

pub(super) fn catalog(
    client: &AcpClient,
    record: &SessionRecord,
    backend: &str,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let info = client
        .session_capabilities(&record.acp_session_id)
        .ok_or(AcpNativeError::ConnectionRequired)?;
    let mut cat =
        project_native_catalog(backend, access(backend, record), AcpModelSource::CliLocal, &info)?;
    if let Some(models) = super::native_models::direct(backend, record) {
        super::native_models::accept_direct(&mut cat, models);
        cat.validate()?;
    }
    Ok(cat)
}

/// session/set_model acknowledges before its config update is applied locally.
async fn await_readback(
    client: &AcpClient,
    record: &SessionRecord,
    backend: &str,
    entry: &AcpNativeEntry,
) -> Result<(), AcpNativeError> {
    for _ in 0..20 {
        let cat = catalog(client, record, backend)?;
        if option(&cat, entry).and_then(|o| o.current.as_ref()) == Some(&entry.value) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    Ok(())
}

fn option<'a>(
    catalog: &'a AcpNativeCatalog,
    entry: &AcpNativeEntry,
) -> Option<&'a AcpNativeOption> {
    catalog.options.iter().find(|o| o.address == entry.address)
}

fn is_model(catalog: &AcpNativeCatalog, entry: &AcpNativeEntry) -> bool {
    entry.address == AcpNativeAddress::Model
        || option(catalog, entry).and_then(|o| o.category.as_deref()) == Some("model")
}

fn default_effort(cat: &AcpNativeCatalog, selected: &[AcpNativeEntry]) -> Option<AcpNativeEntry> {
    let mut options = cat.options.iter().filter(|o| {
        o.category.as_deref() == Some("thought_level") && o.read_only.is_none()
    });
    let option = options.next()?;
    if options.next().is_some() || selected.iter().any(|e| e.address == option.address) {
        return None;
    }
    let AcpNativeKind::Select(choices) = &option.kind else { return None };
    let level = super::controls::EFFORT_LEVELS.into_iter()
        .find(|level| choices.iter().any(|c| c.id == *level))?;
    let value = AcpNativeValue::Select(level.into());
    (option.current.as_ref() != Some(&value))
        .then(|| AcpNativeEntry { address: option.address.clone(), value })
}

pub(super) async fn apply_default_effort(
    client: &AcpClient,
    record: &SessionRecord,
    backend: &str,
    cat: AcpNativeCatalog,
    selected: &[AcpNativeEntry],
    touched: &mut bool,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let Some(entry) = default_effort(&cat, selected) else { return Ok(cat) };
    let cat = apply_selection(client, record, backend, &mut [entry], touched, None).await?;
    confirm(&cat, selected)?;
    Ok(cat)
}

fn snapshot(catalog: &AcpNativeCatalog) -> Vec<AcpNativeEntry> {
    catalog
        .options
        .iter()
        .filter(|o| o.read_only.is_none())
        .filter_map(|o| {
            Some(AcpNativeEntry { address: o.address.clone(), value: o.current.clone()? })
        })
        .collect()
}

pub(super) fn saved(record: &SessionRecord) -> Option<&NativeControls> {
    record.vwacp.as_ref()?.native_controls.as_ref()
}

pub(super) fn display(mut cat: AcpNativeCatalog, record: &SessionRecord) -> AcpNativeCatalog {
    // A current value alone is not an explicit selection. Session editors must
    // be able to round-trip the saved intent without pinning agent defaults.
    let state = saved(record);
    for o in &mut cat.options {
        let selected = state
            .and_then(|s| s.acp_native_selection.as_ref())
            .and_then(|s| s.values.iter().find(|entry| entry.address == o.address));
        if state.is_some_and(|s| s.needs_resync) {
            o.state = AcpNativeState::Invalidated;
        } else if let Some(entry) = selected {
            if o.address == AcpNativeAddress::Model {
                o.current = Some(entry.value.clone());
                o.state = AcpNativeState::Acknowledged;
            } else {
                let value = legacy_speed(&cat.backend, o, entry);
                if o.current.as_ref() != Some(value.as_ref().unwrap_or(&entry.value)) {
                    o.state = AcpNativeState::Invalidated;
                }
            }
        } else {
            o.state = AcpNativeState::Default;
        }
    }
    cat
}

// v2 saved fast-mode as a boolean. Match it only to the reviewed tier IDs,
// then validate the converted value against the current model as usual.
fn legacy_speed(
    backend: &str,
    option: &AcpNativeOption,
    entry: &AcpNativeEntry,
) -> Option<AcpNativeValue> {
    let AcpNativeValue::Boolean(fast) = &entry.value else { return None };
    if backend == "codex"
        && matches!(&option.address, AcpNativeAddress::Config(id) if id == "fast-mode")
        && option.category.as_deref() == Some("speed")
        && matches!(option.kind, AcpNativeKind::Select(_))
    {
        Some(AcpNativeValue::Select(if *fast { "fast" } else { "standard" }.into()))
    } else {
        None
    }
}

pub(super) fn normalize_speed(cat: &AcpNativeCatalog, entry: &mut AcpNativeEntry) {
    if let Some(value) = option(cat, entry).and_then(|o| legacy_speed(&cat.backend, o, entry)) {
        entry.value = value;
    }
}

fn validate(cat: &AcpNativeCatalog, entry: &AcpNativeEntry) -> Result<(), AcpNativeError> {
    cat.validate_selection(&AcpNativeSelection {
        backend: cat.backend.clone(),
        values: vec![entry.clone()],
    })
}

pub(super) fn confirm(
    cat: &AcpNativeCatalog,
    entries: &[AcpNativeEntry],
) -> Result<(), AcpNativeError> {
    for entry in entries {
        let mut entry = entry.clone();
        normalize_speed(cat, &mut entry);
        validate(cat, &entry)?;
        if entry.address != AcpNativeAddress::Model
            && option(cat, &entry).and_then(|o| o.current.as_ref()) != Some(&entry.value)
        {
            return Err(AcpNativeError::Stale);
        }
    }
    Ok(())
}

async fn apply_selection(
    client: &AcpClient,
    record: &SessionRecord,
    backend: &str,
    entries: &mut [AcpNativeEntry],
    touched: &mut bool,
    mut model_defaults: Option<&mut Vec<AcpNativeEntry>>,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let mut cat = catalog(client, record, backend)?;
    // The legacy mode setter redirects to config mode when both exist. Never
    // let a public reasoning choice address an unrelated permission control.
    if entries.iter().any(|e| e.address == AcpNativeAddress::Mode)
        && client.session_capabilities(&record.acp_session_id).is_some_and(|info| {
            info.config_options.iter().flatten().any(|o| {
                o.category == Some(agent_client_protocol::SessionConfigOptionCategory::Mode)
            })
        })
    {
        return Err(AcpNativeError::ReadOnly);
    }
    entries.sort_by_key(|e| !is_model(&cat, e));
    if entries.iter().filter(|e| is_model(&cat, e)).count() > 1 {
        return Err(AcpNativeError::Duplicate);
    }
    let id = &record.acp_session_id;
    let cwd = &record.cwd;
    let direct = super::native_models::direct(backend, record);
    for entry in entries.iter_mut() {
        normalize_speed(&cat, entry);
        validate(&cat, entry)?;
        // A legacy set_model acknowledgement never updates the remote readback.
        if entry.address != AcpNativeAddress::Model
            && option(&cat, entry).and_then(|o| o.current.as_ref()) == Some(&entry.value)
        {
            continue;
        }
        *touched = true;
        let model = is_model(&cat, entry);
        match (&entry.address, &entry.value) {
            // The Claude adapter maps unknown config values to the nearest alias.
            (AcpNativeAddress::Config(_), AcpNativeValue::Select(value))
                if model
                    && direct.is_some_and(|m| super::native_models::is_direct(m, value)) =>
            {
                client
                    .set_session_model_with_evidence(id, cwd, value)
                    .await
                    .map_err(|_| AcpNativeError::Rejected)?;
                await_readback(client, record, backend, entry).await?;
            }
            (AcpNativeAddress::Model, AcpNativeValue::Select(value)) => {
                client
                    .set_session_model_with_evidence(id, cwd, value)
                    .await
                    .map_err(|_| AcpNativeError::Rejected)?;
            }
            (AcpNativeAddress::Mode, AcpNativeValue::Select(value)) => {
                client
                    .set_session_mode(id, cwd, value)
                    .await
                    .map_err(|_| AcpNativeError::Rejected)?;
            }
            (AcpNativeAddress::Config(key), value) => {
                let wire = match value {
                    AcpNativeValue::Boolean(v) => Wire::boolean(*v),
                    AcpNativeValue::Select(v) => Wire::value_id(v.clone()),
                };
                client
                    .set_session_config_value(id, cwd, key, wire)
                    .await
                    .map_err(|_| AcpNativeError::Rejected)?;
            }
            _ => return Err(AcpNativeError::InvalidType),
        }
        cat = catalog(client, record, backend)?;
        if model && let Some(defaults) = model_defaults.take() {
            *defaults = snapshot(&cat);
        }
    }
    confirm(&cat, entries)?;
    client.session_access_policy(id).map_err(|_| AcpNativeError::Stale)?;
    Ok(cat)
}

pub(super) fn sync(client: &AcpClient, record: &mut SessionRecord) {
    let Some(info) = client.session_capabilities(&record.acp_session_id) else { return };
    preference::sync_advertised_model_state(record, info.models.as_ref());
    if let Some(state) = record.vwacp.as_mut() {
        state.config_options = info.config_options;
        state.current_mode_id = info.modes.map(|m| m.current_mode_id.to_string());
    }
}

// Upgrade old records once. Never route a newly private option through the legacy string setter.
pub(super) fn migrate(record: &mut SessionRecord, backend: &str) {
    let Some(state) = record.vwacp.as_mut() else { return };
    let mut desired = state.desired_config_options.take().unwrap_or_default();
    let legacy = preference::take_saved_model(Some(state), &mut desired, &[]);
    if let Some(options) = &mut state.session_options {
        options.model = None;
    }
    let mut values = Vec::new();
    let options = state.config_options.as_deref().unwrap_or_default();
    if !desired.is_empty() {
        preference::dedup_reasoning_aliases(&mut desired, options);
        desired.retain(|id, value| {
            if preference::is_private_config_key(id) {
                return true;
            }
            let old = options.iter().find(|o| o.id.0.as_ref() == id);
            if old.is_some_and(preference::is_private_config) {
                return true;
            }
            values.push(AcpNativeEntry {
                address: AcpNativeAddress::Config(id.clone()),
                value: AcpNativeValue::Select(value.clone()),
            });
            false
        });
        state.desired_config_options = (!desired.is_empty()).then_some(desired);
    }
    if let Some(value) = legacy {
        let address = options
            .iter()
            .find(|o| super::controls::is_model_config(o))
            .map_or(AcpNativeAddress::Model, |o| AcpNativeAddress::Config(o.id.to_string()));
        if !values.iter().any(|e| e.address == address) {
            values.push(AcpNativeEntry { address, value: AcpNativeValue::Select(value) });
        }
    }
    if !values.is_empty() && state.native_controls.is_none() {
        state.native_controls = Some(NativeControls {
            acp_native_selection: Some(AcpNativeSelection { backend: backend.into(), values }),
            ..Default::default()
        });
    }
}

fn mark_pending(record: &mut SessionRecord) {
    if record.vwacp.is_none() {
        preference::set_desired_mode_id(record, None);
    }
    record
        .vwacp
        .as_mut()
        .unwrap()
        .native_controls
        .get_or_insert_with(Default::default)
        .needs_resync = true;
}

pub(super) async fn save(
    client: &AcpClient,
    record: &mut SessionRecord,
    backend: &str,
    patch: Option<Option<AcpNativeSelection>>,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    transact(client, record, backend, patch, |r, _| async move {
        acp_storage::write_session_record(&r).await.is_ok()
    })
    .await
}

pub(super) async fn transact<F: Future<Output = bool>>(
    client: &AcpClient,
    record: &mut SessionRecord,
    backend: &str,
    patch: Option<Option<AcpNativeSelection>>,
    persist: impl Fn(SessionRecord, bool) -> F,
) -> Result<AcpNativeCatalog, AcpNativeError> {
    let original = record.clone();
    let mut state = saved(record).cloned().unwrap_or_default();
    if state.needs_resync && patch.is_none() {
        return Err(AcpNativeError::Stale);
    }
    let before = display(catalog(client, record, backend)?, record);
    let mut undo = snapshot(&before);
    if state.acp_native_selection.is_none() {
        state.defaults = undo.clone();
        state.model_defaults = undo.clone();
    }
    let previous = state.acp_native_selection.take();
    if previous.as_ref().is_some_and(|s| s.backend != backend) {
        return Err(AcpNativeError::BackendMismatch);
    }
    let next = patch.unwrap_or_else(|| previous.clone());
    if let Some(selection) = &next {
        selection.validate()?;
        if selection.backend != backend {
            return Err(AcpNativeError::BackendMismatch);
        }
    }
    // Keep launch preferences in the same atomic intent, but never send them
    // through the peer's config setter, including during reset and rollback.
    let launch = super::native_modes::settings(backend, record.agent_config.as_ref(), next.as_ref())?;
    if before.options.iter().any(|o| match o.category.as_deref() {
        Some("speed") => launch.fast_mode.is_some(),
        Some("ultracode") => launch.ultracode.is_some(),
        _ => false,
    }) {
        return Err(AcpNativeError::Stale);
    }
    let live = next.as_ref().map(super::native_modes::live_entries);
    let selected = live.as_deref().unwrap_or_default();
    let mut entries = selected.to_vec();
    if entries
        .iter()
        .filter(|e| {
            matches!(&e.address, AcpNativeAddress::Config(id)
        if preference::is_reasoning_config_id(id))
        })
        .count()
        > 1
    {
        return Err(AcpNativeError::Duplicate);
    }
    let restoring_model = previous.iter().flat_map(|s| &s.values).any(|e| is_model(&before, e))
        && !entries.iter().any(|e| is_model(&before, e));
    if restoring_model {
        // The first live catalog is the only evidence of the session default.
        if !state.defaults.iter().any(|e| is_model(&before, e)) {
            return Err(AcpNativeError::Stale);
        }
        for default in &state.defaults {
            if !entries.iter().any(|e| e.address == default.address) {
                entries.push(default.clone());
            }
        }
    }
    let changing_model = restoring_model
        || entries
            .iter()
            .find(|e| is_model(&before, e))
            .is_some_and(|e| option(&before, e).and_then(|o| o.current.as_ref()) != Some(&e.value));
    for old in previous.iter().flat_map(|s| &s.values).filter(|e| !launch_entry(e)) {
        if entries.iter().any(|e| e.address == old.address)
            || (changing_model && !is_model(&before, old))
        {
            continue;
        }
        let default = state
            .model_defaults
            .iter()
            .find(|d| d.address == old.address)
            .ok_or(AcpNativeError::Stale)?;
        entries.push(default.clone());
    }
    if state.needs_resync && entries.is_empty() {
        return Err(AcpNativeError::Stale);
    }
    // Persist a barrier before a multi-step edit. Even a cancelled future or a
    // second disk failure cannot turn a partial change into a confirmed turn.
    let editing = next != previous
        || default_effort(&before, selected).is_some()
        || entries.iter().any(|e| e.address == AcpNativeAddress::Model)
        || (next.is_some() && confirm(&before, &entries).is_err());
    if editing {
        let mut pending = original.clone();
        mark_pending(&mut pending);
        if !persist(pending, false).await {
            return Err(AcpNativeError::Rejected);
        }
    }
    let mut touched = false;
    let result = apply_selection(
        client,
        record,
        backend,
        &mut entries,
        &mut touched,
        changing_model.then_some(&mut state.model_defaults),
    )
    .await;
    // Model edits can replace the effort choices. Never persist the computed level as intent.
    let result = match result {
        Ok(cat) => apply_default_effort(client, record, backend, cat, selected, &mut touched).await,
        Err(error) => Err(error),
    };
    let mut attempted_save = false;
    let failure = match result {
        Ok(cat) => {
            state.acp_native_selection = next;
            state.needs_resync = false;
            if state.acp_native_selection.is_none() {
                state.defaults.clear();
                state.model_defaults.clear();
            }
            if record.vwacp.is_none() {
                preference::set_desired_mode_id(record, None);
            }
            record.vwacp.as_mut().unwrap().native_controls = Some(state);
            sync(client, record);
            attempted_save = true;
            if persist(record.clone(), true).await {
                return Ok(display(cat, record));
            }
            AcpNativeError::Rejected
        }
        Err(error) => error,
    };
    *record = original;
    let can_restore = entries.iter().all(|e| {
        undo.iter().any(|u| u.address == e.address) || (changing_model && !is_model(&before, e))
    });
    let restored = !touched
        || (can_restore
            && apply_selection(client, record, backend, &mut undo, &mut touched, None)
                .await
                .is_ok()
            && client.session_access_policy(&record.acp_session_id).is_ok());
    if !restored || ((attempted_save || editing) && !persist(record.clone(), false).await) {
        mark_pending(record);
        let _ = persist(record.clone(), false).await;
        let _ = client.close().await;
        return Err(AcpNativeError::Stale);
    }
    Err(failure)
}

#[cfg(test)]
#[path = "native_apply_tests.rs"]
mod tests;
