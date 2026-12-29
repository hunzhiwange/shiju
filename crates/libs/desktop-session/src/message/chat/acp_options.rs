pub fn next_source_request_id() -> u64 {
    static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT_REQUEST.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

use gateway_session::GatewaySessionClient;
use vw_api_acp_model::acp_model_source::{AcpModelSourceCapability, AcpModelSourceUpdate};
use vw_api_acp_model::acp_session::AcpSessionOptions;

pub async fn load_source_options(
    client: &GatewaySessionClient,
    session_id: &str,
    directory: Option<&str>,
    agent: &str,
    draft_options: Option<AcpSessionOptions>,
) -> Result<AcpSessionOptions, String> {
    let draft = draft_options.is_some();
    let mut options = match draft_options {
        Some(options) => options,
        None => client.acp_session_options(session_id, directory).await?,
    };
    if draft || options.model_source_capabilities.is_empty() {
        let capabilities = client.acp_model_source_capabilities(agent).await?;
        if options.selected_model.is_none() && !options.connected {
            options.acp_model_source = capabilities.acp_model_source;
        }
        options.model_source_capabilities = capabilities.model_source_capabilities;
        options.verified_cli_release = capabilities.verified_cli_release;
        options.verified_platform = capabilities.verified_platform;
    }
    Ok(options)
}

pub async fn save_source_options(
    client: &GatewaySessionClient,
    session_id: &str,
    directory: Option<&str>,
    update: &AcpModelSourceUpdate,
    draft: bool,
) -> Result<AcpSessionOptions, String> {
    let directory = directory.ok_or("请先选择项目目录")?;
    if draft {
        return client.validate_acp_model_source(directory, update).await;
    }
    client.acp_session_model_source(session_id, Some(directory), update).await
}

#[derive(Debug, Clone, Default)]
pub struct AcpOptionsState {
    pub native: super::native::Native,
    pub native_scope: Option<super::native::NativeScope>,
    pub native_query: String,
    pub options: AcpSessionOptions,
    pub model_input_draft: Option<String>,
    pub source_request_id: Option<u64>,
    pub source_project: Option<String>,
    pub option_request_id: Option<u64>,
    pub open: bool,
    pub pending: bool,
    pub source_pending: Option<AcpModelSourceUpdate>,
}

impl AcpOptionsState {
    pub fn invalidate_native_session(&mut self) {
        if self.native_scope.as_ref().is_some_and(|scope| scope.session.is_none())
            && self.native.acp_native_selection().is_some()
        {
            self.native.invalidate_native();
        } else {
            self.clear_native();
        }
    }

    pub fn clear_native(&mut self) {
        self.native.clear();
        self.native_scope = None;
        self.native_query.clear();
    }

    pub fn set_model_input_draft(&mut self, value: String, is_requesting: bool) -> bool {
        if is_requesting || self.source_pending.is_some() {
            return false;
        }
        self.model_input_draft = Some(value);
        true
    }

    pub fn apply_loaded_options(
        &mut self,
        result: Result<AcpSessionOptions, String>,
    ) -> Result<(), String> {
        self.option_request_id = None;
        self.pending = false;
        match result {
            Ok(options) => {
                self.options = options;
                Ok(())
            }
            Err(error) => {
                if let Some(status) = self.options.access_status.as_mut() {
                    status.support = vw_api_acp_model::acp_session::AcpAccessSupport::Failed;
                    status.explanation =
                        "会话选项切换或读取失败，请刷新或重试；当前能力尚未确认".into();
                }
                Err(error)
            }
        }
    }
}

pub struct ConfirmedSource {
    pub source: vw_api_acp_model::acp_model_source::AcpModelSource,
    pub model: Option<String>,
}

fn confirmed_source(options: &AcpSessionOptions) -> ConfirmedSource {
    let mut source = options.acp_model_source;
    let model = options.selected_model.as_ref().and_then(|selection| {
        source = selection.source;
        selection.model.as_ref().map(|model| {
            match &selection.provider_id {
                Some(provider) if !model.starts_with(&format!("{provider}/")) => {
                    format!("{provider}/{model}")
                }
                _ => model.clone(),
            }
        })
    });
    ConfirmedSource { source, model }
}

impl AcpOptionsState {
    pub fn apply_source_loaded(
        &mut self,
        request_id: u64,
        agent_matches: bool,
        is_requesting: bool,
        result: Result<AcpSessionOptions, String>,
    ) -> Result<Option<ConfirmedSource>, String> {
        if !agent_matches
            || self.source_request_id != Some(request_id)
            || self.source_pending.is_some()
        {
            return Ok(None);
        }
        self.pending = false;
        self.source_request_id = None;
        let options = result?;
        if is_requesting {
            return Ok(None);
        }
        let confirmed = confirmed_source(&options);
        self.options = options;
        Ok(Some(confirmed))
    }

    pub fn source_save_matches(
        &self,
        request_id: u64,
        update: &AcpModelSourceUpdate,
        agent: Option<&str>,
    ) -> bool {
        self.source_request_id == Some(request_id)
            && self.source_pending.as_ref() == Some(update)
            && agent == Some(update.agent.as_str())
    }

    pub fn apply_source_saved(
        &mut self,
        update: &AcpModelSourceUpdate,
        result: Result<AcpSessionOptions, String>,
    ) -> Result<ConfirmedSource, String> {
        self.source_pending = None;
        self.source_request_id = None;
        let options = result?;
        if options.acp_model_source != update.selection.source {
            return Err("后端未确认所选模型来源".into());
        }
        let confirmed = confirmed_source(&options);
        self.options = options;
        self.model_input_draft = None;
        Ok(confirmed)
    }
}

impl AcpOptionsState {
    pub fn begin_option(
        &mut self,
        selection: Option<&vw_api_acp_model::acp_session::AcpSessionSelection>,
    ) -> Result<bool, &'static str> {
        use vw_api_acp_model::acp_session::AcpOptionKind;
        if let Some(selection) = selection {
            if matches!(&selection.kind, AcpOptionKind::Mode)
                || !self.options.options.iter().any(|option| {
                    option.kind == selection.kind
                        && option.choices.iter().any(|choice| choice.id == selection.value)
                })
            {
                return Ok(false);
            }
        } else {
            self.open = true;
        }
        self.pending = true;
        Ok(true)
    }

    pub fn begin_source(
        &mut self,
        request_id: u64,
        agent: String,
        source: vw_api_acp_model::acp_model_source::AcpModelSource,
        model: String,
        is_requesting: bool,
    ) -> Result<AcpModelSourceUpdate, &'static str> {
        use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpSessionModelSelection};
        if is_requesting || self.pending || self.native.native_pending() || self.source_pending.is_some() {
            return Err("请等待当前请求结束后切换模型来源");
        }
        if let Some(reason) = self.options.model_source_capabilities.iter().find_map(|capability| match capability {
            AcpModelSourceCapability::Unsupported { source: rejected, reason } if *rejected == source => Some(*reason),
            _ => None,
        }) {
            return Err(reason.message());
        }
        let update = AcpModelSourceUpdate {
            agent,
            selection: AcpSessionModelSelection {
                source,
                provider_id: None,
                model: (source == AcpModelSource::SessionModel).then_some(model),
            },
        };
        self.source_pending = Some(update.clone());
        self.source_request_id = Some(request_id);
        Ok(update)
    }
}

pub async fn load_or_select_options(
    client: &GatewaySessionClient,
    session_id: &str,
    directory: Option<&str>,
    selection: Option<&vw_api_acp_model::acp_session::AcpSessionSelection>,
) -> Result<AcpSessionOptions, String> {
    match selection {
        Some(selection) => client.acp_session_select(session_id, directory, selection).await,
        None => client.acp_session_options(session_id, directory).await,
    }
}

impl<R> crate::session::agent::SessionRuntimeState<R> {
    pub fn apply_acp_options_loaded(
        &mut self,
        result: Result<AcpSessionOptions, String>,
    ) -> Result<(), String> {
        self.acp_options_state.apply_loaded_options(result)?;
        let options = &self.acp_options_state.options;
        if options.selected_model.is_some() {
            self.apply_confirmed_source(confirmed_source(options));
        }
        Ok(())
    }

    pub fn acp_draft(&self, session_id: &str) -> bool {
        session_id == "__empty__"
            || (self.draft.is_some() && !self.draft_publication_pending)
            || (!self.fork_request_submitted && self.fork_execution_started == Some(false))
    }

    pub fn native_blocked(&self) -> bool {
        !self.task_mode_enabled && !self.is_employee_chat()
            && self.acp_model_source == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal
            && self.acp_agent.as_deref().is_some_and(|backend| !self.acp_options_state.native.ready(backend))
    }

    pub fn begin_acp_source_refresh(
        &mut self,
        session_id: &str,
    ) -> Option<(String, u64, Option<AcpSessionOptions>)> {
        let agent = self.acp_agent.clone()?;
        if self.acp_options_state.native.native_pending() || self.acp_options_state.pending
            || self.acp_options_state.source_pending.is_some()
            || self.request_lifecycle.is_requesting
        {
            return None;
        }
        let request_id = next_source_request_id();
        self.acp_options_state.source_request_id = Some(request_id);
        self.acp_options_state.pending = true;
        let draft_options = self.acp_draft(session_id)
            .then(|| self.acp_options_state.options.clone());
        Some((agent, request_id, draft_options))
    }

    pub fn apply_acp_source_loaded(
        &mut self,
        request_id: u64,
        agent: &str,
        result: Result<AcpSessionOptions, String>,
    ) -> Result<(), String> {
        if let Some(confirmed) = self.acp_options_state.apply_source_loaded(
            request_id,
            self.acp_agent.as_deref() == Some(agent),
            self.request_lifecycle.is_requesting,
            result,
        )? {
            self.apply_confirmed_source(confirmed);
        }
        Ok(())
    }

    fn apply_confirmed_source(&mut self, confirmed: ConfirmedSource) {
        if self.acp_model_source != confirmed.source {
            self.acp_options_state.clear_native();
        }
        self.acp_model_source = confirmed.source;
        if let Some(model) = confirmed.model {
            self.model = model;
        }
    }
}

impl<R> crate::session::agent::SessionRuntimeState<R> {
    pub fn confirm_acp_source_saved(&mut self, confirmed: ConfirmedSource) -> (bool, bool) {
        let boundary = self.acp_model_source != confirmed.source;
        if self.acp_agent.as_deref() == Some("codex")
            && (boundary || confirmed.model.as_ref().is_some_and(|model| model != &self.model))
        {
            self.reasoning_effort = None;
        }
        if boundary {
            self.acp_options_state.clear_native();
        }
        self.acp_model_source = confirmed.source;
        if let Some(model) = confirmed.model {
            self.model = model.clone();
            if !self.task_picker.edited && self.task_mode_executor.is_none() && !self.task_mode_enabled {
                self.task_mode_model = model;
            }
        }
        self.acp_rebuild_required = true;
        self.restore_model_from_history = false;
        (boundary, self.fork_execution_started == Some(false))
    }
}
