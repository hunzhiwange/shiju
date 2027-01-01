use vw_api_acp_model::native_options::*;
pub use vw_gateway_client::GatewayClient;
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeAction {
    Load,
    Retry,
    Select(AcpNativeEntry),
    Reset,
}

/// The host binds this request to its window, draft or session before dispatch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeRequest {
    pub generation: u64,
    pub backend: String,
    pub action: NativeAction,
    pub acp_native_selection: Option<AcpNativeSelection>,
}

#[derive(Clone, Debug, Default)]
pub struct Native {
    backend: Option<String>,
    catalog: Option<AcpNativeCatalog>,
    selection: Option<AcpNativeSelection>,
    generation: u64,
    pending: Option<NativeAction>,
    request: Option<NativeRequest>,
    error: Option<AcpNativeError>,
    retry_reset: bool,
    handle: Option<iced::task::Handle>,
}

impl Native {
    pub fn clear(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
        *self =
            Self { generation: super::acp_options::next_source_request_id(), ..Self::default() };
    }

    pub fn bind(&mut self, backend: &str) {
        if self.backend.as_deref().is_some_and(|old| old != backend) {
            self.clear();
        }
        self.backend = Some(backend.into());
    }

    pub fn ready(&self, backend: &str) -> bool {
        if self.pending.is_some() {
            return false;
        }
        let Some(selection) = &self.selection else {
            return self.error != Some(AcpNativeError::Stale);
        };
        self.error.is_none()
            && selection.backend == backend
            && self.catalog.as_ref().is_some_and(|catalog| {
                selection.values.iter().all(|entry| {
                    catalog.options.iter().any(|option| {
                        option.address == entry.address
                            && matches!(
                                option.state,
                                AcpNativeState::Confirmed | AcpNativeState::Preset | AcpNativeState::Scheduled
                            )
                            && option.current.as_ref() == Some(&entry.value)
                    })
                })
            })
    }

    pub fn waiting_for_session(&self) -> bool {
        self.error == Some(AcpNativeError::ConnectionRequired) && self.selection.is_none()
    }

    pub fn can_confirm_draft(&self, backend: &str) -> bool {
        self.ready(backend) && (self.error.is_none() || self.waiting_for_session())
    }

    /// An automatic live refresh is read-only, even if a previous reset failed.
    pub fn refresh_live(&mut self) {
        if self.pending.is_none() {
            self.retry_reset = false;
            self.start(NativeAction::Retry);
        }
    }

    pub fn start(&mut self, action: NativeAction) {
        let Some(backend) = self.backend.clone() else { return };
        if self.pending.is_some() {
            return;
        }
        let action = if action == NativeAction::Retry && self.retry_reset {
            NativeAction::Reset
        } else {
            action
        };
        match &action {
            NativeAction::Load if self.catalog.is_some() || self.error.is_some() => return,
            NativeAction::Select(entry) => {
                let Some(catalog) = &self.catalog else { return };
                if self.error.is_some() {
                    return;
                }
                let mut values =
                    self.selection.as_ref().map(|s| s.values.clone()).unwrap_or_default();
                if let Some(current) = values.iter_mut().find(|v| v.address == entry.address) {
                    *current = entry.clone();
                } else {
                    values.push(entry.clone());
                }
                let selection = AcpNativeSelection { backend: backend.clone(), values };
                if catalog.validate_picker_selection(&selection).is_err() {
                    return;
                }
                self.selection = Some(selection);
            }
            NativeAction::Reset if self.selection.is_none() => return,
            _ => {}
        }
        self.generation = super::acp_options::next_source_request_id();
        self.pending = Some(action.clone());
        self.request = Some(NativeRequest {
            backend,
            generation: self.generation,
            acp_native_selection: if action == NativeAction::Reset {
                None
            } else {
                self.selection.clone()
            },
            action,
        });
    }

    pub fn acp_native_selection(&self) -> Option<&AcpNativeSelection> {
        self.selection.as_ref()
    }

    pub fn native_catalog(&self) -> Option<&AcpNativeCatalog> {
        self.catalog.as_ref()
    }

    pub fn restore_native(&mut self, selection: Option<AcpNativeSelection>) {
        self.clear();
        self.backend = selection.as_ref().map(|s| s.backend.clone());
        self.selection = selection;
    }

    /// Drain after update. A non-empty selection requires preview or live confirmation.
    pub fn take_native_request(&mut self) -> Option<NativeRequest> {
        self.request.take()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn task(
        &mut self,
        scope: NativeScope,
        client: Result<GatewayClient, String>,
    ) -> iced::Task<NativeReply> {
        let Some(request) = self.take_native_request() else { return iced::Task::none() };
        let (task, handle) = scope.task(client, request).abortable();
        self.handle = Some(handle.abort_on_drop());
        task
    }

    pub fn native_error(&self) -> Option<AcpNativeError> {
        self.error
    }

    pub fn native_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Cancel passive reads on dismissal. A submitted write still needs its confirmation.
    pub fn cancel_load(&mut self) {
        if self.pending == Some(NativeAction::Load) {
            if let Some(handle) = self.handle.take() {
                handle.abort();
            }
            self.pending = None;
            self.request = None;
            self.generation = super::acp_options::next_source_request_id();
        }
    }

    pub fn invalidate_native(&mut self) {
        self.restore_native(self.selection.clone());
        self.error = Some(AcpNativeError::Stale);
    }

    pub fn apply_reply(&mut self, current: &NativeScope, reply: NativeReply) -> bool {
        if current != &reply.scope || self.generation != reply.generation || self.pending.is_none()
        {
            return false;
        }
        // A draft preset can be submitted for validation, but is never a live readback.
        if current.session.is_some()
            && let AcpNativeResponse::Catalog(catalog) = &reply.response
            && catalog.options.iter().any(|option| option.state == AcpNativeState::Preset)
        {
            return self.apply_native_response(
                reply.generation,
                AcpNativeResponse::Failed(AcpNativeError::Stale),
            );
        }
        // Draft reset only discards local intent. A live reset must still be
        // acknowledged by the gateway before we forget the saved selection.
        if current.session.is_none()
            && self.pending == Some(NativeAction::Reset)
            && reply.response == AcpNativeResponse::Failed(AcpNativeError::ConnectionRequired)
        {
            self.selection = None;
            self.catalog = None;
        }
        // Only a live read may restore intent. A preview's current values can
        // include defaults and must never be turned into user selections.
        if current.session.is_some()
            && matches!(self.pending, Some(NativeAction::Load | NativeAction::Retry))
        {
            match &reply.response {
                AcpNativeResponse::Catalog(catalog)
                    if catalog.backend == current.backend && catalog.validate().is_ok() =>
                {
                    let values: Vec<_> = catalog
                        .options
                        .iter()
                        .filter_map(|option| {
                            if option.state == AcpNativeState::Default || option.read_only.is_some()
                            {
                                return None;
                            }
                            Some(AcpNativeEntry {
                                address: option.address.clone(),
                                value: option.current.clone()?,
                            })
                        })
                        .collect();
                    self.selection = (!values.is_empty())
                        .then(|| AcpNativeSelection { backend: current.backend.clone(), values });
                }
                AcpNativeResponse::NoCapability => self.selection = None,
                AcpNativeResponse::Failed(AcpNativeError::ConnectionRequired) => {
                    // The next prompt reconnects with the gateway's persisted
                    // binding. Never replay a disconnected client's snapshot.
                    self.catalog = None;
                    self.selection = None;
                }
                _ => {}
            }
        }
        self.apply_native_response(reply.generation, reply.response)
    }

    pub fn apply_native_response(&mut self, generation: u64, response: AcpNativeResponse) -> bool {
        let state = self;
        if generation != state.generation {
            return false;
        }
        let Some(action) = state.pending.take() else { return false };
        state.request = None;
        state.handle = None;
        let backend = state.backend.clone().unwrap_or_default();
        state.retry_reset = action == NativeAction::Reset && state.selection.is_some();
        let catalog = match response {
            AcpNativeResponse::Failed(error) => {
                state.error = Some(error);
                return true;
            }
            AcpNativeResponse::NoCapability => {
                AcpNativeCatalog { backend: backend.clone(), options: vec![] }
            }
            AcpNativeResponse::Catalog(catalog) => catalog,
        };
        if catalog.backend != backend || catalog.validate().is_err() {
            state.error = Some(AcpNativeError::Stale);
            return true;
        }
        if action == NativeAction::Reset {
            state.retry_reset = false;
            state.selection = None;
        }
        // A model preview may replace the dependent choices. Never silently drop
        // the requested value itself, or a restored value on refresh.
        if let NativeAction::Select(changed) = action
            && catalog.options.iter().any(|o| {
                is_model(o)
                    && o.address == changed.address
                    && o.state == AcpNativeState::Confirmed
                    && o.current.as_ref() == Some(&changed.value)
            })
            && let Some(selection) = &mut state.selection
        {
            selection.values.retain(|value| {
                value.address == changed.address
                    || catalog
                        .validate_selection(&AcpNativeSelection {
                            backend: backend.clone(),
                            values: vec![value.clone()],
                        })
                        .is_ok()
            });
        }
        state.error = if catalog.options.iter().any(|o| o.state == AcpNativeState::Invalidated) {
            Some(AcpNativeError::Stale)
        } else {
            state.selection.as_ref().and_then(|s| catalog.validate_picker_selection(s).err())
        };
        state.catalog = Some(catalog);
        if !state.ready(&backend) && state.error.is_none() {
            state.error = Some(AcpNativeError::Stale);
        }
        true
    }
}

pub fn is_model(option: &AcpNativeOption) -> bool {
    option.address == AcpNativeAddress::Model || option.category.as_deref() == Some("model")
}

/// A host recomputes this value from its current editor before accepting a reply.
/// The profile key (agent) and the ACP backend may be different.
/// Each form keeps its own Picker. No current selection is stored globally.
///
/// ```ignore
/// let mut scope = NativeScope::draft(&endpoint, window, form_id, project_id,
///     directory, assigned_profile_key, backend);
/// scope.step = step_id;
/// // In the form's action branch, after resolving its effective assignee:
/// let ui = picker.update(context, &scope.form, action);
/// let load = picker.native_task(scope, gateway_client()).map(FormMessage::NativeLoaded);
/// Task::batch([ui, load])
/// // In NativeLoaded, recompute scope from the current editor, then call
/// // picker.finish_native(&scope, reply). Keep all other draft fields intact.
/// // On disposal call picker.cancel_native(). On submit require can_submit(context)
/// // and copy picker.acp_native_selection().cloned() only for CliLocal.
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeScope {
    pub window: Option<iced::window::Id>,
    pub account_generation: u64,
    pub form: String,
    pub step: Option<String>,
    pub project: Option<String>,
    pub directory: Option<String>,
    pub agent: String,
    pub backend: String,
    pub session: Option<String>,
    pub gateway: String,
    pub tenant: vw_api_transport::id::TenantScope,
    pub user: vw_api_transport::id::UserId,
}

#[derive(Clone, Debug)]
pub struct NativeReply {
    pub scope: NativeScope,
    pub generation: u64,
    pub response: AcpNativeResponse,
}

impl NativeScope {
    pub fn draft(
        endpoint: &gateway_endpoint::GatewayEndpoint,
        window: Option<iced::window::Id>,
        form: String,
        project: Option<String>,
        directory: Option<String>,
        agent: String,
        backend: String,
    ) -> Self {
        Self {
            window,
            form,
            project,
            directory,
            agent,
            backend,
            session: None,
            step: None,
            account_generation: 0,
            gateway: endpoint.base_url(),
            tenant: endpoint.tenant_scope().clone(),
            user: endpoint.user_id().clone(),
        }
    }

    async fn execute(
        &self,
        client: vw_gateway_client::GatewayClient,
        request: NativeRequest,
    ) -> Result<AcpNativeResponse, String> {
        let endpoint = client.endpoint();
        if self.gateway != endpoint.base_url()
            || &self.tenant != endpoint.tenant_scope()
            || &self.user != endpoint.user_id()
            || request.backend != self.backend
        {
            return Ok(AcpNativeResponse::Failed(AcpNativeError::Stale));
        }
        let api = gateway_session::GatewaySessionClient::new(client.transport().clone());
        let directory = self.directory.as_deref();
        if let Some(id) = &self.session {
            let update = match request.action {
                NativeAction::Reset => AcpNativeSessionUpdate::Clear,
                NativeAction::Select(_) => {
                    let Some(acp_native_selection) = request.acp_native_selection else {
                        return Ok(AcpNativeResponse::Failed(AcpNativeError::EmptySelection));
                    };
                    AcpNativeSessionUpdate::Set { acp_native_selection }
                }
                NativeAction::Load | NativeAction::Retry => {
                    return api.acp_native_options(id, directory).await;
                }
            };
            return api.acp_native_update(id, directory, &update).await;
        }
        let project_id = match (&self.project, directory) {
            (Some(id), _) => id.clone(),
            (None, Some(path)) => {
                let checkout = gateway_project::GatewayProjectClient::new(client.transport().clone())
                    .git_resolve_existing(&self.tenant, path, None)
                    .await?;
                checkout.project_id.0
            }
            _ => return Ok(AcpNativeResponse::Failed(AcpNativeError::MissingDirectory)),
        };
        let draft = AcpNativeDraft { project_id, agent: self.agent.clone() };
        let body = match request.acp_native_selection {
            Some(acp_native_selection) => {
                AcpNativeDraftRequest::Preview { draft, acp_native_selection }
            }
            None => AcpNativeDraftRequest::Query(draft),
        };
        // An opaque unique key avoids exposing form contents or path names.
        api.acp_native_draft(&format!("desktop-{}", request.generation), &body).await
    }

    fn task(
        self,
        client: Result<vw_gateway_client::GatewayClient, String>,
        request: NativeRequest,
    ) -> iced::Task<NativeReply> {
        iced::Task::perform(
            async move {
                let generation = request.generation;
                let response = match client {
                    Ok(client) => self.execute(client, request).await,
                    Err(error) => Err(error),
                }
                .unwrap_or(AcpNativeResponse::Failed(AcpNativeError::Rejected));
                NativeReply { scope: self, generation, response }
            },
            std::convert::identity,
        )
    }
}
