use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;
use tokio::sync::{mpsc, oneshot};
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::types::AcpAgentConfig;

use super::*;

#[derive(Debug, PartialEq, Eq)]
enum RecordedCall {
    NewSession(PathBuf),
    LoadSession { session_id: String, cwd: PathBuf },
    ResumeSession { session_id: String, cwd: PathBuf },
    SetMode { session_id: String, mode_id: String },
    SetConfig { session_id: String, option_name: String, value_id: String },
    SetModel { session_id: String, model: String },
}

#[derive(Default)]
struct TestAgentState {
    calls: Vec<RecordedCall>,
    fail_resume: bool,
    codex_controls: bool,
    claude_controls: bool,
    qwen_controls: bool,
    gemini_controls: bool,
    reasoning_control: Option<(&'static str, &'static [&'static str])>,
    fail_set_config: bool,
    fail_set_model: bool,
    wrong_config: bool,
    delay_config: bool,
}

#[derive(Clone, Default)]
struct TestAgent {
    state: Arc<Mutex<TestAgentState>>,
}

impl TestAgent {
    fn with_fail_resume() -> Self {
        let agent = Self::default();
        agent.state.lock().fail_resume = true;
        agent
    }

    fn with_fail_set_config() -> Self {
        let agent = Self::default();
        agent.state.lock().fail_set_config = true;
        agent
    }

    fn with_fail_set_model() -> Self {
        let agent = Self::default();
        agent.state.lock().fail_set_model = true;
        agent
    }

    fn calls(&self) -> Vec<RecordedCall> {
        std::mem::take(&mut self.state.lock().calls)
    }
}

fn reasoning_options(id: &str, current: &str, levels: &[&str]) -> Vec<acp::SessionConfigOption> {
    let mut option = acp::SessionConfigOption::select(
        id.to_owned(),
        "Thought Level",
        current.to_owned(),
        levels
            .iter()
            .map(|&level| acp::SessionConfigSelectOption::new(level.to_owned(), level.to_owned()))
            .collect::<Vec<_>>(),
    );
    option.category = Some(acp::SessionConfigOptionCategory::ThoughtLevel);
    vec![option]
}

#[async_trait(?Send)]
impl acp::Agent for TestAgent {
    async fn initialize(
        &self,
        args: acp::InitializeRequest,
    ) -> acp::Result<acp::InitializeResponse> {
        Ok(acp::InitializeResponse::new(args.protocol_version))
    }

    async fn authenticate(
        &self,
        _args: acp::AuthenticateRequest,
    ) -> acp::Result<acp::AuthenticateResponse> {
        Ok(acp::AuthenticateResponse::default())
    }

    async fn new_session(
        &self,
        args: acp::NewSessionRequest,
    ) -> acp::Result<acp::NewSessionResponse> {
        self.state.lock().calls.push(RecordedCall::NewSession(args.cwd));
        let response = acp::NewSessionResponse::new("created-session");
        Ok(if self.state.lock().codex_controls {
            response.config_options(codex_tests::options("agent"))
        } else if self.state.lock().qwen_controls {
            response.config_options(qwen_tests::options("default"))
        } else if self.state.lock().claude_controls {
            response.config_options(claude_tests::options("default"))
        } else if self.state.lock().gemini_controls {
            response.modes(gemini_tests::modes("default"))
        } else {
            response
        })
    }

    async fn load_session(
        &self,
        args: acp::LoadSessionRequest,
    ) -> acp::Result<acp::LoadSessionResponse> {
        let mut state = self.state.lock();
        state.calls.push(RecordedCall::LoadSession {
            session_id: args.session_id.0.to_string(),
            cwd: args.cwd,
        });
        let response = acp::LoadSessionResponse::new();
        Ok(if let Some((id, levels)) = state.reasoning_control {
            response.config_options(reasoning_options(id, "low", levels))
        } else if state.codex_controls {
            response.config_options(codex_tests::options("agent"))
        } else if state.qwen_controls {
            response.config_options(qwen_tests::options("default"))
        } else if state.claude_controls {
            response.config_options(claude_tests::options("default"))
        } else if state.gemini_controls {
            response.modes(gemini_tests::modes("default"))
        } else {
            response
        })
    }

    async fn resume_session(
        &self,
        args: acp::ResumeSessionRequest,
    ) -> acp::Result<acp::ResumeSessionResponse> {
        let mut state = self.state.lock();
        state.calls.push(RecordedCall::ResumeSession {
            session_id: args.session_id.0.to_string(),
            cwd: args.cwd,
        });
        if state.fail_resume {
            return Err(acp::Error::method_not_found());
        }
        let response = acp::ResumeSessionResponse::new().modes(acp::SessionModeState::new(
            "default",
            vec![acp::SessionMode::new("plan", "Plan")],
        ));
        Ok(if let Some((id, levels)) = state.reasoning_control {
            response.config_options(reasoning_options(id, "low", levels))
        } else if state.codex_controls {
            response.config_options(codex_tests::options("agent"))
        } else if state.qwen_controls {
            response.config_options(qwen_tests::options("default"))
        } else if state.claude_controls {
            response.config_options(claude_tests::options("default"))
        } else {
            response
        })
    }

    async fn set_session_mode(
        &self,
        args: acp::SetSessionModeRequest,
    ) -> acp::Result<acp::SetSessionModeResponse> {
        self.state.lock().calls.push(RecordedCall::SetMode {
            session_id: args.session_id.0.to_string(),
            mode_id: args.mode_id.0.to_string(),
        });
        Ok(acp::SetSessionModeResponse::new())
    }

    async fn set_session_config_option(
        &self,
        args: acp::SetSessionConfigOptionRequest,
    ) -> acp::Result<acp::SetSessionConfigOptionResponse> {
        if self.state.lock().delay_config {
            std::future::pending::<()>().await;
        }
        let mut state = self.state.lock();
        state.calls.push(RecordedCall::SetConfig {
            session_id: args.session_id.0.to_string(),
            option_name: args.config_id.0.to_string(),
            value_id: args
                .value
                .as_value_id()
                .ok_or_else(acp::Error::invalid_params)?
                .0
                .to_string(),
        });
        if state.fail_set_config {
            return Err(acp::Error::invalid_params());
        }
        if let Some((id, levels)) = state.reasoning_control {
            let value = args.value.as_value_id().unwrap().0.as_ref();
            if args.config_id.0.as_ref() != id || !levels.contains(&value) {
                return Err(acp::Error::invalid_params());
            }
            return Ok(acp::SetSessionConfigOptionResponse::new(reasoning_options(
                id, value, levels,
            )));
        }
        if state.qwen_controls {
            return Ok(acp::SetSessionConfigOptionResponse::new(qwen_tests::options(
                if state.wrong_config {
                    "default"
                } else {
                    args.value.as_value_id().unwrap().0.as_ref()
                },
            )));
        }
        if state.claude_controls {
            return Ok(acp::SetSessionConfigOptionResponse::new(claude_tests::options(
                if state.wrong_config {
                    "default"
                } else {
                    args.value.as_value_id().unwrap().0.as_ref()
                },
            )));
        }
        if state.codex_controls {
            return Ok(acp::SetSessionConfigOptionResponse::new(codex_tests::options(
                if state.wrong_config {
                    "agent"
                } else {
                    args.value.as_value_id().unwrap().0.as_ref()
                },
            )));
        }
        Ok(acp::SetSessionConfigOptionResponse::new(vec![acp::SessionConfigOption::select(
            args.config_id,
            "Control",
            if state.wrong_config {
                "default".to_string()
            } else {
                args.value.as_value_id().unwrap().to_string()
            },
            vec![acp::SessionConfigSelectOption::new("high", "High")],
        )]))
    }

    async fn set_session_model(
        &self,
        args: acp::SetSessionModelRequest,
    ) -> acp::Result<acp::SetSessionModelResponse> {
        let mut state = self.state.lock();
        state.calls.push(RecordedCall::SetModel {
            session_id: args.session_id.0.to_string(),
            model: args.model_id.0.to_string(),
        });
        if state.fail_set_model {
            return Err(acp::Error::invalid_params());
        }
        Ok(acp::SetSessionModelResponse::new())
    }

    async fn prompt(&self, _args: acp::PromptRequest) -> acp::Result<acp::PromptResponse> {
        Err(acp::Error::method_not_found())
    }

    async fn cancel(&self, _args: acp::CancelNotification) -> acp::Result<()> {
        Ok(())
    }
}

struct RuntimeFixture {
    client: AcpClient,
    runtime: Option<ActorRuntime>,
    agent_conn: acp::AgentSideConnection,
}

impl RuntimeFixture {
    async fn new(agent: TestAgent, cwd: &Path) -> Self {
        let client = AcpClient::new(
            "test-agent",
            AcpAgentConfig {
                command: "sh".to_string(),
                args: vec!["-c".to_string(), "sleep 30".to_string()],
                env: HashMap::new(),
            },
        );
        let (runtime, agent_conn) = runtime_for(&client, agent.clone(), cwd).await;
        Self { client, runtime: Some(runtime), agent_conn }
    }

    async fn shutdown(mut self) {
        if let Some(runtime) = self.runtime.take() {
            self.client.shutdown_actor_runtime(runtime, Some("test_done"), false).await;
        }
    }
}

async fn runtime_for(
    client: &AcpClient,
    agent: TestAgent,
    cwd: &Path,
) -> (ActorRuntime, acp::AgentSideConnection) {
    let ProcessHandles { child, stderr_task } =
        client.spawn_child().expect("test child should spawn");
    let (client_out, agent_in) = tokio::io::duplex(4096);
    let (agent_out, client_in) = tokio::io::duplex(4096);
    let expected_session_id = Arc::new(Mutex::new(None::<String>));
    let (event_tx, event_rx) = mpsc::unbounded_channel();

    let (conn, client_io_task) = acp::ClientSideConnection::new(
        client.build_event_client(cwd, expected_session_id.clone(), event_tx),
        client_out.compat(),
        client_in.compat(),
        |fut| {
            tokio::task::spawn_local(fut);
        },
    );
    let (agent_conn, agent_io_task) =
        acp::AgentSideConnection::new(agent, agent_out.compat(), agent_in.compat(), |fut| {
            tokio::task::spawn_local(fut);
        });

    let (io_closed_tx, io_closed_rx) = oneshot::channel();
    let io_task = tokio::task::spawn_local(async move {
        let _ = client_io_task.await;
        let _ = io_closed_tx.send(());
    });
    tokio::task::spawn_local(agent_io_task);
    (
        ActorRuntime {
            cwd: cwd.to_path_buf(),
            child: child.into(),
            stderr_task,
            expected_session_id,
            event_rx,
            conn,
            prompt_capabilities: acp::PromptCapabilities::default(),
            io_closed_rx,
            io_task,
        },
        agent_conn,
    )
}

async fn with_fixture<R>(agent: TestAgent, f: impl AsyncFnOnce(&mut RuntimeFixture) -> R) -> R {
    let local_set = tokio::task::LocalSet::new();
    local_set
        .run_until(async {
            let cwd = PathBuf::from("/tmp/vw-acp-session-control");
            let mut fixture = RuntimeFixture::new(agent, &cwd).await;
            let output = f(&mut fixture).await;
            fixture.shutdown().await;
            output
        })
        .await
}

fn expected_session_id(runtime: &Option<ActorRuntime>) -> Option<String> {
    runtime.as_ref().and_then(|runtime| runtime.expected_session_id.lock().clone())
}

#[tokio::test]
async fn actor_create_session_stores_created_session_for_reuse() {
    let agent = TestAgent::default();
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");

        let session = fixture
            .client
            .actor_create_session(&mut fixture.runtime, cwd.clone())
            .await
            .expect("session should be created");

        assert_eq!(session.session_id, "created-session");
        assert_eq!(expected_session_id(&fixture.runtime), Some("created-session".to_string()));
        assert!(fixture.client.has_reusable_session("created-session"));
        assert_eq!(agent.calls(), vec![RecordedCall::NewSession(cwd)]);
    })
    .await;
}

#[tokio::test]
async fn actor_load_and_resume_session_update_runtime_state() {
    let agent = TestAgent::default();
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");

        let loaded = fixture
            .client
            .actor_load_session(&mut fixture.runtime, "load-id".to_string(), cwd.clone())
            .await
            .expect("session should load");
        assert_eq!(loaded.session_id, "load-id");
        assert_eq!(expected_session_id(&fixture.runtime), Some("load-id".to_string()));
        assert!(fixture.client.has_reusable_session("load-id"));

        let resumed = fixture
            .client
            .actor_resume_session(&mut fixture.runtime, "resume-id".to_string(), cwd.clone())
            .await
            .expect("session should resume");
        assert_eq!(resumed.session_id, "resume-id");
        assert_eq!(expected_session_id(&fixture.runtime), Some("resume-id".to_string()));
        assert!(fixture.client.has_reusable_session("resume-id"));

        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::LoadSession { session_id: "load-id".to_string(), cwd: cwd.clone() },
                RecordedCall::ResumeSession { session_id: "resume-id".to_string(), cwd },
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn actor_set_session_mode_resolves_existing_session_before_setting_mode() {
    let agent = TestAgent::default();
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");

        fixture
            .client
            .actor_set_session_mode(
                &mut fixture.runtime,
                "mode-session".to_string(),
                cwd.clone(),
                "plan".to_string(),
            )
            .await
            .expect("mode should be set");

        assert_eq!(expected_session_id(&fixture.runtime), Some("mode-session".to_string()));
        assert!(fixture.client.has_reusable_session("mode-session"));
        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::ResumeSession { session_id: "mode-session".to_string(), cwd },
                RecordedCall::SetMode {
                    session_id: "mode-session".to_string(),
                    mode_id: "plan".to_string(),
                },
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn actor_set_config_option_falls_back_to_load_when_resume_fails() {
    let agent = TestAgent::with_fail_resume();
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");

        let response = fixture
            .client
            .actor_set_session_config_option(
                &mut fixture.runtime,
                "config-session".to_string(),
                cwd.clone(),
                "verbosity".to_string(),
                "high".to_string(),
            )
            .await
            .expect("config option should be set through load fallback");

        assert_eq!(response.config_options.len(), 1);
        assert_eq!(expected_session_id(&fixture.runtime), Some("config-session".to_string()));
        assert!(fixture.client.has_reusable_session("config-session"));
        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::ResumeSession {
                    session_id: "config-session".to_string(),
                    cwd: cwd.clone(),
                },
                RecordedCall::LoadSession { session_id: "config-session".to_string(), cwd },
                RecordedCall::SetConfig {
                    session_id: "config-session".to_string(),
                    option_name: "verbosity".to_string(),
                    value_id: "high".to_string(),
                },
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn opencode_sends_native_effort_after_restoring_the_session() {
    let agent = TestAgent::with_fail_resume();
    let levels: &'static [&'static str] = &["low", "medium", "high"];
    agent.state.lock().reasoning_control = Some(("effort", levels));
    with_fixture(agent.clone(), async |fixture| {
        fixture.client.agent_name = "opencode".into();
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");
        let session_id = "config-session".to_owned();

        let response = fixture
            .client
            .actor_set_session_config_option(
                &mut fixture.runtime,
                session_id.clone(),
                cwd.clone(),
                "reasoning_effort".into(),
                "medium".into(),
            )
            .await
            .expect("OpenCode should confirm its advertised medium effort");

        assert_eq!(response.config_options, reasoning_options("effort", "medium", levels));
        assert!(fixture.client.ensure_session_controls_ready(&session_id).is_ok());
        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::ResumeSession { session_id: session_id.clone(), cwd: cwd.clone() },
                RecordedCall::LoadSession { session_id: session_id.clone(), cwd },
                RecordedCall::SetConfig {
                    session_id,
                    option_name: "effort".into(),
                    value_id: "medium".into(),
                },
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn reasoning_alias_uses_advertised_vendor_id_and_rejects_unsupported_value() {
    let agent = TestAgent::default();
    let levels = &["low", "high"];
    agent.state.lock().reasoning_control = Some(("thinking_budget", levels));
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");
        let session_id = "config-session".to_owned();

        fixture
            .client
            .actor_resume_session(&mut fixture.runtime, session_id.clone(), cwd.clone())
            .await
            .expect("session should resume with its advertised thinking control");
        let conn = &fixture.runtime.as_ref().unwrap().conn;
        for id in ["thought_level", "thinking_budget"] {
            let error = fixture
                .client
                .confirmed_config_control(conn, &session_id, id, "medium")
                .await
                .expect_err("agent does not advertise medium for this model");
            assert!(matches!(error, AcpError::SetSessionConfigOption(_)));
            let message = error.to_string();
            assert!(message.contains("medium") && message.contains("low") && message.contains("high"));
        }
        assert!(fixture.client.ensure_session_controls_ready(&session_id).is_ok());
        assert_eq!(
            agent.calls(),
            vec![RecordedCall::ResumeSession { session_id: session_id.clone(), cwd }]
        );

        let response = fixture
            .client
            .confirmed_config_control(conn, &session_id, " thought_level ", "high")
            .await
            .expect("valid alias should target the advertised vendor control");

        assert_eq!(response.config_options, reasoning_options("thinking_budget", "high", levels));
        assert_eq!(
            agent.calls(),
            vec![RecordedCall::SetConfig {
                session_id,
                option_name: "thinking_budget".into(),
                value_id: "high".into(),
            }]
        );
    })
    .await;
}

#[tokio::test]
async fn codex_unadvertised_reasoning_leaves_session_ready_for_prompt() {
    let agent = TestAgent::default();
    agent.state.lock().codex_controls = true;
    with_fixture(agent.clone(), async |fixture| {
        fixture.client.agent_name = "codex".into();
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");
        let session_id = "config-session".to_owned();

        let result = fixture
            .client
            .actor_set_session_config_option(
                &mut fixture.runtime,
                session_id.clone(),
                cwd.clone(),
                "reasoning_effort".into(),
                "high".into(),
            )
            .await;

        assert!(matches!(result, Err(AcpError::UnadvertisedReasoningOption(_))));
        assert!(fixture.client.ensure_session_controls_ready(&session_id).is_ok());
        assert_eq!(agent.calls(), [RecordedCall::ResumeSession { session_id, cwd }]);
    })
    .await;
}

#[tokio::test]
async fn actor_set_config_option_wraps_agent_error_with_context() {
    let agent = TestAgent::with_fail_set_config();
    with_fixture(agent, async |fixture| {
        let err = fixture
            .client
            .actor_set_session_config_option(
                &mut fixture.runtime,
                "config-session".to_string(),
                PathBuf::from("/tmp/vw-acp-session-control"),
                "verbosity".to_string(),
                "high".to_string(),
            )
            .await
            .expect_err("config option error should be wrapped");
        let message = err.to_string();

        assert!(matches!(err, AcpError::SetSessionConfigOption(_)));
        assert!(message.contains("session/set_config_option"));
        assert!(message.contains(r#"for "verbosity"="high""#));
    })
    .await;
}

#[tokio::test]
async fn actor_set_session_model_wraps_agent_error_with_context() {
    let agent = TestAgent::with_fail_set_model();
    with_fixture(agent, async |fixture| {
        let err = fixture
            .client
            .actor_set_session_model(
                &mut fixture.runtime,
                "model-session".to_string(),
                PathBuf::from("/tmp/vw-acp-session-control"),
                "bad-model".to_string(),
            )
            .await
            .expect_err("model error should be wrapped");
        let message = err.to_string();

        assert!(matches!(err, AcpError::SetSessionModel(_)));
        assert!(message.contains("session/set_model"));
        assert!(message.contains(r#"for model "bad-model""#));
    })
    .await;
}

#[tokio::test]
async fn actor_set_session_model_stores_session_for_reuse() {
    let agent = TestAgent::default();
    with_fixture(agent.clone(), async |fixture| {
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");

        fixture
            .client
            .actor_set_session_model(
                &mut fixture.runtime,
                "model-session".to_string(),
                cwd.clone(),
                "test-model".to_string(),
            )
            .await
            .expect("model should be set");

        assert_eq!(expected_session_id(&fixture.runtime), Some("model-session".to_string()));
        assert!(fixture.client.has_reusable_session("model-session"));
        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::ResumeSession { session_id: "model-session".to_string(), cwd },
                RecordedCall::SetModel {
                    session_id: "model-session".to_string(),
                    model: "test-model".to_string(),
                },
            ]
        );
    })
    .await;
}

#[path = "access_policy_tests.rs"]
mod access_policy_tests;

#[path = "codex_tests.rs"]
mod codex_tests;

#[path = "claude_tests.rs"]
mod claude_tests;

#[path = "gemini_tests.rs"]
mod gemini_tests;

#[path = "qwen_tests.rs"]
mod qwen_tests;

#[path = "dimcode_tests.rs"]
mod dimcode_tests;

#[tokio::test]
async fn managed_omp_model_selection_uses_confirmed_config_option() {
    let agent = TestAgent::with_fail_set_model();
    with_fixture(agent.clone(), async |fixture| {
        fixture.client.agent_name = "omp".into();
        fixture.client.config.env.insert("VW_ACP_LAUNCH_REFERENCE".into(), "fixture".into());
        let cwd = PathBuf::from("/tmp/vw-acp-session-control");
        let session_id = "model-session".to_string();
        let model = "shiju-session/selected-model".to_string();

        let evidence = fixture
            .client
            .actor_set_session_model(&mut fixture.runtime, session_id.clone(), cwd.clone(), model.clone())
            .await
            .expect("OMP model must be confirmed through config options");
        assert_eq!(evidence, crate::ModelControlEvidence::ConfigReadback);

        assert_eq!(
            agent.calls(),
            vec![
                RecordedCall::ResumeSession { session_id: session_id.clone(), cwd },
                RecordedCall::SetConfig { session_id, option_name: "model".into(), value_id: model },
            ]
        );
    })
    .await;
}

#[path = "corust_tests.rs"]
mod corust_tests;

#[tokio::test]
async fn acp_native_02_typed_control_cannot_retarget_or_clear_approval() {
    let agent = TestAgent::default();
    with_fixture(agent.clone(), async |fixture| {
        let client = &fixture.client;
        let runtime = fixture.runtime.as_ref().unwrap();
        client.record_actor_start(runtime.child.id());
        client.store_reusable_session(Some("s".into()));
        *runtime.expected_session_id.lock() = Some("s".into());
        {
            let mut state = client.actor_state.lock();
            state.pending_controls.insert(("s".into(), "mode".into()), "default".into());
            state.session_capabilities = Some(crate::SessionCapabilities {
                session_id: "s".into(),
                modes: None,
                models: None,
                config_options: Some(vec![
                    acp::SessionConfigOption::boolean("mode", "Mode", false),
                    acp::SessionConfigOption::boolean("flag", "Flag", false),
                ]),
            });
        }
        for (id, cwd, option) in [
            ("s", runtime.cwd.as_path(), "mode"),
            ("other", runtime.cwd.as_path(), "flag"),
            ("s", Path::new("elsewhere"), "flag"),
        ] {
            assert!(
                client
                    .actor_set_session_config_value(
                        runtime,
                        id,
                        cwd,
                        option,
                        acp::SessionConfigOptionValue::boolean(true),
                    )
                    .await
                    .is_err()
            );
        }
        assert!(agent.calls().is_empty());
        assert!(client.ensure_session_controls_ready("s").is_err());
    })
    .await;
}
