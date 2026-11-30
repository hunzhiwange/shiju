#![cfg(unix)]
//! Native model tools share the gateway's authoritative host. Tool arguments never
//! carry host credentials, permission versions or control-session identities.
mod service_backend;

use tool_types::{Tool, ToolCallResult, ToolResult};
use tool_context::{context::{ToolUseContext, current_tool_use_context}, host::ContextHost};
use computer_control::{
    host::{ControlHost, HostMessage, HostReply, read_frame, write_frame},
    native::{NativeObservationError, NativeObserver},
    policy::ComputerControlPolicy,
};
use anyhow::{Context, bail};
use parking_lot::RwLock;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Weak, atomic::AtomicBool},
    time::Duration,
};
use tokio::{
    net::UnixStream,
    runtime::Handle,
    sync::{Mutex, OnceCell},
};
use tokio_util::sync::CancellationToken;
use {
    vw_api_computer_control::*,
    vw_api_transport::id::TenantScope,
    vw_api_tools::ToolResultContentDto,
};
use config_computer_control::{ComputerControlConfig, GrantDecision};

static GATEWAY_RUNTIME: RwLock<Weak<NativeControlRuntime>> = RwLock::new(Weak::new());
type Owner = (TenantScope, String, Option<std::path::PathBuf>);
type NativeResult<T> = Result<T, NativeObservationError>;
type BackendFactory = dyn Fn(
        Arc<RwLock<ComputerControlPolicy>>,
        Arc<AtomicBool>,
        ControlSessionId,
        PermissionVersion,
        ComputerControlTarget,
        CancellationToken,
    ) -> NativeResult<Arc<dyn NativeBackend>>
    + Send
    + Sync;

// Narrow external OS boundary; host policy, IPC, sequence checks and registry are real.
#[async_trait::async_trait]
pub trait NativeBackend: Send + Sync {
    async fn observe(&self, screenshot: bool) -> NativeResult<ControlOutput>;
    async fn input(&self, input: &NativeInput) -> NativeResult<()>;
    fn resolve(&self, reference: &ScreenshotReference) -> NativeResult<String>;
}
#[async_trait::async_trait]
impl NativeBackend for NativeObserver {
    async fn observe(&self, screenshot: bool) -> NativeResult<ControlOutput> {
        NativeObserver::observe(self, screenshot).await
    }
    async fn input(&self, input: &NativeInput) -> NativeResult<()> {
        self.execute_input(input).await
    }
    fn resolve(&self, reference: &ScreenshotReference) -> NativeResult<String> {
        self.resolve_screenshot(reference)
    }
}
fn native_error(error: computer_control::native::NativeObservationError) -> anyhow::Error {
    anyhow::anyhow!("native control {:?}: {}", error.code(), error.guidance())
}
fn control_error(code: ControlErrorCode) -> anyhow::Error {
    let guidance = match code {
        ControlErrorCode::TargetChanged => "Observe the target again. For click_element, use the observation_id and element_index from the new result. If the app restarted, use its current process_id.",
        ControlErrorCode::TargetNotFocused => "Observe again and prefer click_element if the desired control has an element_index. For keyboard or pointer input, bring the target app to the foreground first.",
        ControlErrorCode::InputPermissionDenied => "macOS denied input posting for ShiJu Computer Use. Check Accessibility for that helper on the gateway Mac.",
        _ => return anyhow::anyhow!("computer control denied: {code:?}"),
    };
    anyhow::anyhow!("computer control denied: {code:?}. {guidance}")
}
fn local_user() -> String {
    // SAFETY: geteuid has no preconditions.
    format!("uid:{}", unsafe { libc::geteuid() })
}

fn native_apps_enabled(policy: &ComputerControlPolicy, user: &str) -> bool {
    policy.config().users.get(user).is_some_and(|config| config.native_apps)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyEditError {
    Stale,
    Invalid,
    Unavailable,
}

pub struct NativeControlRuntime {
    gateway_runtime: Handle,
    policy: Arc<RwLock<ComputerControlPolicy>>,
    host: Arc<ControlHost>,
    locked: Arc<AtomicBool>,
    factory: Arc<BackendFactory>,
    input_gate: Arc<Mutex<()>>,
    sessions: Mutex<HashMap<Owner, Arc<NativeSession>>>,
    policy_edits: Mutex<()>,
    approval_epoch: parking_lot::Mutex<CancellationToken>,
    require_app_approval: bool,
}
impl NativeControlRuntime {
    /// The bootstrap owner keeps this authority alive until gateway shutdown.
    pub fn start(config: ComputerControlConfig) -> anyhow::Result<Arc<Self>> {
        let mut shared = GATEWAY_RUNTIME.write();
        if shared.upgrade().is_some() {
            bail!("computer control host already running");
        }
        let runtime = Self::new(
            Handle::try_current().context("computer control requires the gateway runtime")?,
            Arc::new(RwLock::new(ComputerControlPolicy::new(config))),
            Arc::new(|policy, _locked, _session, _version, target, cancel| {
                Ok(Arc::new(service_backend::ServiceBackend::new(policy.read().config().clone(), target, cancel)))
            }),
            true,
        );
        *shared = Arc::downgrade(&runtime);
        Ok(runtime)
    }
    pub fn shared() -> Option<Arc<Self>> {
        GATEWAY_RUNTIME.read().upgrade()
    }

    pub fn shared_with_native_apps_enabled() -> Option<Arc<Self>> {
        Self::shared().filter(|runtime| native_apps_enabled(&runtime.policy.read(), &local_user()))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn with_factory(
        policy: Arc<RwLock<ComputerControlPolicy>>,
        factory: Arc<BackendFactory>,
    ) -> Arc<Self> {
        Self::new(Handle::current(), policy, factory, false)
    }
    fn new(
        gateway_runtime: Handle,
        policy: Arc<RwLock<ComputerControlPolicy>>,
        factory: Arc<BackendFactory>,
        require_app_approval: bool,
    ) -> Arc<Self> {
        let locked = Arc::new(AtomicBool::new(false));
        Arc::new(Self {
            gateway_runtime,
            host: Arc::new(ControlHost::new(policy.clone(), locked.clone())),
            policy,
            locked,
            factory,
            input_gate: Arc::new(Mutex::new(())),
            sessions: Mutex::new(HashMap::new()),
            policy_edits: Mutex::new(()),
            approval_epoch: parking_lot::Mutex::new(CancellationToken::new()),
            require_app_approval,
        })
    }
    /// Deterministic, instance-local desktop evidence for downstream protocol tests.
    #[cfg(feature = "test-support")]
    pub fn with_factory_and_lock_state(
        policy: Arc<RwLock<ComputerControlPolicy>>,
        factory: Arc<BackendFactory>,
        state: computer_control::native::locked_session::LockState,
    ) -> Arc<Self> {
        let mut runtime = Self::with_factory(policy.clone(), factory);
        Arc::get_mut(&mut runtime).expect("new runtime is uniquely owned").host =
            Arc::new(ControlHost::new_with_lock_state(policy, state));
        runtime
    }

    pub async fn stop_all(&self) {
        std::mem::take(&mut *self.approval_epoch.lock()).cancel();
        let mut sessions = self.sessions.lock().await;
        for session in sessions.values() {
            session.shutdown().await;
        }
        sessions.clear();
    }

    pub fn control_policy(&self) -> &Arc<RwLock<ComputerControlPolicy>> { &self.policy }

    // Both desktop settings and the authenticated app confirmation use this
    // serialized write path. A stale prompt cannot overwrite a later revocation.
    pub async fn update_policy(
        &self,
        expected: PermissionVersion,
        update: impl FnOnce(&mut ComputerControlPolicy) -> Result<PermissionVersion, &'static str>,
    ) -> Result<PermissionVersion, PolicyEditError> {
        let _edit = self.policy_edits.lock().await;
        let mut next = ComputerControlPolicy::new(self.policy.read().config().clone());
        if next.version() != expected { return Err(PolicyEditError::Stale); }
        let version = update(&mut next).map_err(|_| PolicyEditError::Invalid)?;
        agent_config::runtime::update_global_for_tenant(&TenantScope::default(), json!({"computer_control": next.config()}))
            .await.map_err(|_| PolicyEditError::Unavailable)?;
        *self.policy.write() = next;
        Ok(version)
    }

    async fn approve_app(
        self: &Arc<Self>,
        target: &ComputerControlTarget,
        cancel: &CancellationToken,
    ) -> anyhow::Result<PermissionVersion> {
        let ComputerControlTarget::NativeApp { bundle_id, .. } = target;
        let user = local_user();
        let version = {
            let policy = self.policy.read();
            let version = policy.version();
            if !native_apps_enabled(&policy, &user) {
                return Err(control_error(ControlErrorCode::PermissionDenied));
            }
            policy.authorize(&user, target, false, version).map_err(control_error)?;
            if policy.config().users[&user].applications.get(bundle_id) == Some(&GrantDecision::Allow) {
                return Ok(version);
            }
            version
        };
        #[cfg(target_os = "macos")]
        {
            use computer_control::{policy::GrantScope, service::ApplicationApproval};
            let decision = tokio::select! { biased;
                _ = cancel.cancelled() => return Err(control_error(ControlErrorCode::Cancelled)),
                decision = computer_control::service::approval::request(target) => decision.map_err(control_error)?,
            };
            if cancel.is_cancelled() { return Err(control_error(ControlErrorCode::Cancelled)); }
            match decision {
                ApplicationApproval::Declined => bail!("computer control application approval declined. Wait for the user before trying again."),
                ApplicationApproval::TimedOut => bail!("computer control application approval timed out. Wait for the user before trying again."),
                ApplicationApproval::Once => {
                    self.policy.read().authorize(&user, target, false, version).map_err(control_error)?;
                    Ok(version)
                }
                ApplicationApproval::Always => {
                    let runtime = self.clone();
                    let bundle_id = bundle_id.clone();
                    let save_cancel = cancel.clone();
                    // Finish an explicitly confirmed save once it starts even
                    // if the tool caller disconnects during the database write.
                    self.gateway_runtime.spawn(async move {
                        runtime.update_policy(version, |next| {
                            if save_cancel.is_cancelled() { return Err("application approval cancelled"); }
                            next.set_grant(&user, GrantScope::Application(bundle_id), Some(GrantDecision::Allow))
                        }).await
                    }).await?.map_err(|error| match error {
                        PolicyEditError::Stale => control_error(ControlErrorCode::StalePermission),
                        PolicyEditError::Invalid if cancel.is_cancelled() => control_error(ControlErrorCode::Cancelled),
                        _ => anyhow::anyhow!("computer control could not save application approval"),
                    })
                }
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (cancel, version);
            Err(control_error(ControlErrorCode::Unsupported))
        }
    }

    async fn session(
        self: &Arc<Self>,
        owner: Owner,
        target: &ComputerControlTarget,
    ) -> anyhow::Result<Arc<NativeSession>> {
        let approval_epoch = self.approval_epoch.lock().clone();
        let mut sessions = self.sessions.lock().await;
        if approval_epoch.is_cancelled() { return Err(control_error(ControlErrorCode::Cancelled)); }
        sessions.retain(|_, session| {
            session.expires > tokio::time::Instant::now() && !session.task.is_finished()
        });
        if let Some(session) = sessions
            .get(&owner)
            .filter(|s| &s.target == target && s.version == self.policy.read().version())
        {
            return Ok(session.clone());
        }
        if let Some(previous) = sessions.remove(&owner) {
            previous.shutdown().await;
        }
        let approved_version = if self.require_app_approval {
            Some(self.approve_app(target, &approval_epoch).await?)
        } else {
            None
        };
        if approval_epoch.is_cancelled() { return Err(control_error(ControlErrorCode::Cancelled)); }
        if let Some(version) = approved_version {
            sessions.retain(|_, session| {
                if session.version == version { return true; }
                self.host.stop(&session.id);
                false
            });
        }
        let lifetime = Duration::from_secs(300);
        // A tool call may run on a short-lived executor. Register both socket
        // ends with the gateway's reactor and run the host on that same runtime.
        let (client, server) = {
            let _gateway = self.gateway_runtime.enter();
            UnixStream::pair()?
        };
        let ticket = self.host.issue(target.clone(), lifetime).map_err(control_error)?;
        if approved_version.is_some_and(|version| version != ticket.permission_version) {
            self.host.stop(&ticket.session_id);
            return Err(control_error(ControlErrorCode::StalePermission));
        }
        let backend: Arc<OnceCell<Arc<dyn NativeBackend>>> = Arc::new(OnceCell::new());
        let cell = backend.clone();
        let host = self.host.clone();
        let factory = self.factory.clone();
        let policy = self.policy.clone();
        let locked = self.locked.clone();
        let gate = self.input_gate.clone();
        let task = self.gateway_runtime.spawn(async move {
            host.serve(server, |request, cancel| {
                let (cell, factory, policy, locked, gate) =
                    (cell.clone(), factory.clone(), policy.clone(), locked.clone(), gate.clone());
                async move {
                    let user = local_user();
                    if !native_apps_enabled(&policy.read(), &user) {
                        return Err(ControlErrorCode::PermissionDenied);
                    }
                    let backend = cell
                        .get_or_try_init(|| async {
                            factory(
                                policy.clone(),
                                locked.clone(),
                                request.session_id.clone(),
                                request.permission_version,
                                request.target.clone(),
                                cancel.clone(),
                            )
                        })
                        .await
                        .map_err(|error| error.code())?;
                    match request.action {
                        ComputerControlAction::NativeObserve { screenshot } => {
                            backend.observe(screenshot).await.map_err(|error| error.code())
                        }
                        ComputerControlAction::NativeInput { input } => {
                            let _input = gate.lock().await;
                            if cancel.is_cancelled() {
                                return Err(ControlErrorCode::Cancelled);
                            }
                            policy.read().authorize(
                                &user,
                                &request.target,
                                locked.load(std::sync::atomic::Ordering::SeqCst),
                                request.permission_version,
                            )?;
                            backend.input(&input).await.map_err(|error| error.code())?;
                            Ok(ControlOutput::Acknowledged)
                        }
                        ComputerControlAction::Stop => Err(ControlErrorCode::InvalidRequest),
                    }
                }
            })
            .await
        });
        // Construct the guard before any await so cancellation cannot leak a host session.
        let mut session = NativeSession {
            host: self.host.clone(),
            id: ticket.session_id.clone(),
            version: ticket.permission_version,
            target: target.clone(),
            expires: tokio::time::Instant::now() + lifetime,
            client: Mutex::new(Client { stream: client, sequence: 1 }),
            backend,
            task,
        };
        let client = session.client.get_mut();
        write_frame(
            &mut client.stream,
            &HostMessage::Hello { session_id: ticket.session_id, credential: ticket.credential },
        )
        .await?;
        match tokio::time::timeout(
            Duration::from_secs(35),
            read_frame::<_, HostReply>(&mut client.stream),
        )
        .await
        .context("computer control host handshake timed out")??
        {
            HostReply::Ready => {}
            _ => bail!("computer control denied: host handshake failed"),
        }
        let session = Arc::new(session);
        sessions.insert(owner, session.clone());
        Ok(session)
    }
    pub async fn stop_context<H: ContextHost>(&self, context: &ToolUseContext<H>) {
        let owner = (context.tenant_scope(), context.session().into(), context.workspace_root());
        self.stop(&owner).await;
    }

    async fn stop(&self, owner: &Owner) {
        if let Some(session) = self.sessions.lock().await.remove(owner) {
            session.shutdown().await;
        }
    }
}
struct Client {
    stream: UnixStream,
    sequence: u64,
}
struct NativeSession {
    host: Arc<ControlHost>,
    id: ControlSessionId,
    version: PermissionVersion,
    target: ComputerControlTarget,
    expires: tokio::time::Instant,
    client: Mutex<Client>,
    backend: Arc<OnceCell<Arc<dyn NativeBackend>>>,
    task: tokio::task::JoinHandle<std::io::Result<()>>,
}
impl Drop for NativeSession {
    fn drop(&mut self) {
        self.host.stop(&self.id);
        self.task.abort();
    }
}
impl NativeSession {
    async fn shutdown(&self) {
        self.host.stop(&self.id);
        self.task.abort();
        while !self.task.is_finished() {
            tokio::task::yield_now().await;
        }
    }
    async fn call(&self, action: ComputerControlAction) -> anyhow::Result<ToolCallResult> {
        let mut client = self.client.lock().await;
        let request_id = ControlRequestId(uuid::Uuid::new_v4().to_string());
        let request = ComputerControlRequest {
            request_id: request_id.clone(),
            session_id: self.id.clone(),
            permission_version: self.version,
            target: self.target.clone(),
            action,
        };
        let sequence = client.sequence;
        client.sequence = sequence.checked_add(1).context("computer control sequence exhausted")?;
        write_frame(&mut client.stream, &HostMessage::Action { sequence, request }).await?;
        let output = match read_frame::<_, HostReply>(&mut client.stream).await? {
            HostReply::Completed {
                request_id: actual,
                outcome: ControlOutcome::Succeeded { output },
            } if actual == request_id => output,
            HostReply::Rejected { error }
            | HostReply::Completed { outcome: ControlOutcome::Rejected { error }, .. } => {
                return Err(control_error(error));
            }
            _ => bail!("computer control invalid host reply"),
        };
        let mut blocks = Vec::new();
        let mut images = Vec::new();
        match &output {
            ControlOutput::Observation { text, screenshots } => {
                blocks.push(json!({"type":"text","text":text}));
                for reference in screenshots {
                    let backend =
                        self.backend.get().context("computer control backend disconnected")?;
                    let image = backend.resolve(reference).map_err(native_error)?;
                    images.push(format!("[IMAGE:{image}]"));
                    blocks.push(json!({"type":"image","image_url":image}));
                }
            }
            ControlOutput::Acknowledged => blocks.push(json!({"type":"text","text":"Native action completed"})),
        }
        let content_blocks = blocks
            .iter()
            .map(|block| ToolResultContentDto::Json { value: block.clone() })
            .collect();
        Ok(ToolCallResult {
            data: json!({"success":true,"output":output}),
            // Native providers consume tool results as text. Deliver image markers
            // as a user message through the existing multimodal preparation path.
            model_result: Value::String(match &output {
                ControlOutput::Observation { text, .. } => text.clone(),
                ControlOutput::Acknowledged => "Native action completed".into(),
            }),
            extra_messages: if images.is_empty() {
                vec![]
            } else {
                vec![tool_types::ToolExtraMessage {
                    role: "user".into(),
                    content: Value::String(format!(
                        "Native application screenshot\n{}",
                        images.join("\n")
                    )),
                }]
            },
            content_blocks,
            ..Default::default()
        })
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    target: ComputerControlTarget,
    action: ComputerControlAction,
}
fn parse(input: Value) -> anyhow::Result<Input> {
    serde_json::from_value(input).map_err(|_| anyhow::anyhow!("invalid computer control request"))
}

pub struct ComputerControlTool<H: ContextHost> {
    host_type: std::marker::PhantomData<fn() -> H>,
    runtime: Arc<NativeControlRuntime>,
    session: Option<String>,
}
impl<H: ContextHost> ComputerControlTool<H> {
    pub fn new(runtime: Arc<NativeControlRuntime>, session: Option<String>) -> Self {
        Self { runtime, session, host_type: std::marker::PhantomData }
    }
    fn context(&self) -> anyhow::Result<Arc<ToolUseContext<H>>> {
        let context =
            current_tool_use_context::<H>().context("computer control requires executor context")?;
        if context.session().trim().is_empty()
            || self.session.as_ref().is_some_and(|id| id != context.session())
        {
            bail!("computer control denied: session owner mismatch");
        }
        Ok(context)
    }
}
#[async_trait::async_trait]
impl<H: ContextHost> Tool for ComputerControlTool<H> {
    fn name(&self) -> &str {
        "computer_control"
    }
    fn description(&self) -> &str {
        concat!(
            "Control an authorized native macOS app. Observe first and prefer click_element ",
            "with an element_index and observation_id from that observation. This can press a ",
            "control in the app's own focused window even when another app is frontmost. ",
            "Activate the target before observing for keyboard or pointer input. Observe again ",
            "after each input to verify the result and get fresh indices. ",
            "For coordinate clicks or drags, observe with screenshot=true ",
            "and use integer pixels from the screenshot's top-left, within pixel_width and ",
            "pixel_height. Keyboard input operates on the current app state. After a failed input, ",
            "observe the app before deciding whether to retry. If approval is declined or times ",
            "out, tell the user and stop the attempt. No scripts or shell commands."
        )
    }
    fn parameters_schema(&self) -> Value {
        json!({"type":"object","additionalProperties":false,"required":["target","action"],"properties":{
            "target":{"type":"object","additionalProperties":false,"required":["kind","bundle_id","process_id"],"properties":{"kind":{"const":"native_app"},"bundle_id":{"type":"string"},"process_id":{"type":"integer","minimum":1}}},
            "action":{"oneOf":[
                {"type":"object","additionalProperties":false,"required":["action","screenshot"],"properties":{"action":{"const":"native_observe"},"screenshot":{"type":"boolean"}}},
                {"type":"object","additionalProperties":false,"required":["action"],"properties":{"action":{"const":"stop"}}},
                {"type":"object","additionalProperties":false,"required":["action","input"],"properties":{"action":{"const":"native_input"},"input":{"oneOf":[
                    {"type":"object","additionalProperties":false,"required":["kind"],"properties":{"kind":{"const":"activate"}}},
                    {"type":"object","additionalProperties":false,"required":["kind","observation_id","element_index"],"properties":{"kind":{"const":"click_element"},"observation_id":{"type":"string"},"element_index":{"type":"integer","minimum":0}}},
                    {"type":"object","additionalProperties":false,"required":["kind","text"],"properties":{"kind":{"const":"type_text"},"text":{"type":"string","maxLength":16384}}},
                    {"type":"object","additionalProperties":false,"required":["kind","x","y","button"],"properties":{"kind":{"const":"click"},"x":{"type":"integer","minimum":0},"y":{"type":"integer","minimum":0},"button":{"enum":["left","right","middle"]}}},
                    {"type":"object","additionalProperties":false,"required":["kind","path","button","duration_ms"],"properties":{"kind":{"const":"drag"},"path":{"type":"array","minItems":2,"maxItems":128,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer"}}},"button":{"enum":["left","right","middle"]},"duration_ms":{"type":"integer","minimum":1,"maximum":5000}}},
                    {"type":"object","additionalProperties":false,"required":["kind","delta_x","delta_y"],"properties":{"kind":{"const":"scroll"},"delta_x":{"type":"integer"},"delta_y":{"type":"integer"}}},
                    {"type":"object","additionalProperties":false,"required":["kind","key","modifiers"],"properties":{"kind":{"const":"press"},"key":{"type":"string"},"modifiers":{"type":"array","items":{"enum":["shift","control","alt","meta"]},"uniqueItems":true}}}
                ]}}}
            ]}
        }})
    }
    fn validate_input(&self, input: Value) -> anyhow::Result<Value> {
        let parsed = parse(input.clone())?;
        Ok(json!({"target":parsed.target,"action":parsed.action}))
    }
    async fn check_permissions(&self, input: &Value) -> anyhow::Result<()> {
        self.context()?;
        let input = parse(input.clone())?;
        if matches!(input.action, ComputerControlAction::Stop) {
            return Ok(());
        }
        let policy = self.runtime.policy.read();
        let user = local_user();
        if !native_apps_enabled(&policy, &user) {
            return Err(control_error(ControlErrorCode::PermissionDenied));
        }
        policy
            .authorize(
                &user,
                &input.target,
                self.runtime.locked.load(std::sync::atomic::Ordering::SeqCst),
                policy.version(),
            )
            .map_err(control_error)
    }
    async fn execute(&self, _: Value) -> anyhow::Result<ToolResult> {
        bail!("computer control requires structured executor call");
    }
    async fn call(&self, input: Value) -> anyhow::Result<ToolCallResult> {
        // Repeat after hooks; full access and generic tool approval never grant OS scope.
        self.check_permissions(&input).await?;
        let input = parse(input)?;
        let context = self.context()?;
        let owner = (context.tenant_scope(), context.session().into(), context.workspace_root());
        if matches!(input.action, ComputerControlAction::Stop) {
            self.runtime.stop_context(&context).await;
            return Ok(ToolCallResult::from_legacy_result(ToolResult {
                success: true,
                output: "Native control stopped".into(),
                error: None,
            }));
        }
        let acquire = async {
            tokio::time::timeout(Duration::from_secs(50), self.runtime.session(owner.clone(), &input.target))
                .await.context("computer control session setup timed out")?
        };
        let session = if let Some(cancel) = context.abort_token() {
            tokio::select! { biased; _ = cancel.cancelled() => Err(control_error(ControlErrorCode::Cancelled)), session = acquire => session }
        } else {
            acquire.await
        }?;
        let mut in_flight =
            InFlight { host: self.runtime.host.clone(), id: session.id.clone(), armed: true };
        let action = async {
            tokio::time::timeout(Duration::from_secs(30), session.call(input.action))
                .await.context("computer control action timed out; verify the app state before retrying")?
        };
        let result = if let Some(cancel) = context.abort_token() {
            tokio::select! { biased; _ = cancel.cancelled() => Err(control_error(ControlErrorCode::Cancelled)), result = action => result }
        } else {
            action.await
        };
        if result.is_err() {
            self.runtime.stop(&owner).await;
        } else {
            in_flight.armed = false;
        }
        result
    }
    fn spec(&self) -> tool_types::ToolSpec {
        tool_types::ToolSpec::new(self.name(), self.description(), self.parameters_schema())
            .with_destructive(true)
            .with_concurrency_safe(false)
    }
    fn is_concurrency_safe(&self) -> bool {
        false
    }
    fn to_audit_input(&self, input: &Value) -> Value {
        json!({"target":input.get("target"),"action":input.pointer("/action/action")})
    }
}

// Cancels effects even when the executor future is dropped or its task is aborted.
struct InFlight {
    host: Arc<ControlHost>,
    id: ControlSessionId,
    armed: bool,
}
impl Drop for InFlight {
    fn drop(&mut self) {
        if self.armed {
            self.host.stop(&self.id);
        }
    }
}

#[cfg(test)]
#[path = "service_backend_tests.rs"]
mod service_backend_tests;

#[cfg(test)]
mod skill_contract_tests;
