#[test]
fn runner_tests_module_is_wired() {
    let marker = String::from("runner_tests");
    assert_eq!(marker.as_str(), "runner_tests");
}

#[test]
fn request_model_context_keeps_provider_and_model_together() {
    let context = session_engine::runner::with_request_model_context::<super::AgentRunnerHost>(
        crate::app::agent::tools::ToolUseContext::new("parent", None),
        Some(" token-plan/qwen3.7-plus "),
    );

    assert_eq!(context.provider(), Some("token-plan"));
    assert_eq!(context.model(), Some("qwen3.7-plus"));
}

#[test]
fn processor_resolves_default_model_before_tool_context() {
    let req = request_with_session("default-before-tools");

    let resolved = session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
        .expect("The default should resolve before building tool context");

    assert!(resolved.model.contains('/'));
}

#[test]
fn processor_step_events_report_selected_model() {
    let req = request_with_session("selected-step-events");

    let resolved = session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
        .expect("Auto request should resolve once for all processor events");

    assert_eq!(resolved.step_event_model(), Some(resolved.model.as_str()));
}

#[test]
fn session_protocol_initial_step_contains_explicit_workspace_agents() {
    let project = tempfile::tempdir().expect("project workspace");
    std::fs::write(project.path().join("AGENTS.md"), "INITIAL_AGENTS_PROTOCOL")
        .expect("write project agents");
    let base_system = crate::session::prompt::system_with_metadata(None, project.path().to_str());
    let history = vec![serde_json::json!({ "role": "user", "content": "start task" })];
    let mut protocol = super::DesktopSessionProtocol::default();

    let messages = protocol
        .assemble(&history, base_system.instruction_context(), false)
        .expect("assemble initial protocol messages");

    assert_eq!(messages.last(), history.last());
    assert!(messages.first().is_some_and(|message| {
        message.get("role").and_then(serde_json::Value::as_str) == Some("system")
            && message.get("content").and_then(serde_json::Value::as_str).is_some_and(|content| {
                content.contains("AGENTS.md") && content.contains("INITIAL_AGENTS_PROTOCOL")
            })
    }));
}

#[test]
fn workspace_skill_reference_does_not_activate_body() {
    let workspace = tempfile::tempdir().expect("skill workspace");
    let skill_path = workspace.path().join("rustcodegraph/SKILL.md");
    std::fs::create_dir_all(skill_path.parent().expect("skill parent")).expect("skill dir");
    std::fs::write(&skill_path, "# RustCodeGraph\nUSE_RUSTCODEGRAPH_FIRST").expect("write skill");
    let skills = vec![crate::app::agent::skills::Skill {
        name: "rustcodegraph".to_string(),
        location: Some(skill_path),
        ..Default::default()
    }];
    let instructions = vec![crate::session::instruction::Resolved {
        filepath: "/workspace/AGENTS.md".to_string(),
        content: "Instructions from: /workspace/AGENTS.md\nUse rustcodegraph for code navigation."
            .to_string(),
        sources: Vec::new(),
        diagnostics: Vec::new(),
    }];
    let history = vec![serde_json::json!({"role": "user", "content": "inspect callers"})];
    let mut protocol = super::DesktopSessionProtocol::new(skills.clone(), "main", 20_000);
    let messages = protocol.assemble(&history, &instructions, true).expect("assemble protocol");
    assert!(messages[0]["content"].as_str().unwrap().contains("<name>rustcodegraph</name>"));
    assert!(!messages.iter().any(|message| {
        message["content"].as_str().unwrap().contains("USE_RUSTCODEGRAPH_FIRST")
    }));
    assert_eq!(messages[messages.len() - 2]["role"], "system");
    assert_eq!(messages.last(), history.last());

    let mut req = request_with_session("claude-acp-workspace-instructions");
    req.options = serde_json::json!({
        "acp_agent": "claude",
        "delegate_default_allowed_skills": ["rustcodegraph"],
    });
    let mut protocol = super::DesktopSessionProtocol::new(skills, "main", 20_000);
    let explicit_skill = ["rustcodegraph".to_string()].into_iter().collect();
    protocol
        .prepare_native_skill_context::<super::AgentRunnerHost>(&req.session, &req.options, &history, None, &explicit_skill)
        .expect("ACP must leave skill loading to the adapter");
    let messages = protocol.assemble(&history, &instructions, false).expect("ACP protocol");
    assert_eq!(messages.len(), 2);
    assert!(
        messages[0]["content"]
            .as_str()
            .is_some_and(|content| content.contains("Use rustcodegraph for code navigation."))
    );
    assert_eq!(messages.last(), history.last());
}

#[test]
fn expert_package_protocol_replays_main_before_child() {
    let workspace = tempfile::tempdir().expect("expert workspace");
    for (name, marker) in
        [("expert-main", "MAIN_WORKFLOW_ONLY"), ("expert-child", "CHILD_WORKFLOW_ONLY")]
    {
        let path = workspace.path().join("skills").join(name).join("SKILL.md");
        std::fs::create_dir_all(path.parent().expect("skill parent")).expect("skill directory");
        std::fs::write(
            path,
            format!("---\nname: {name}\ndescription: Expert fixture\n---\n# {name}\n{marker}\n"),
        )
        .expect("skill file");
    }
    let config = crate::config::Config::default();
    let skills = crate::app::agent::skills::load_skills_full_with_config(workspace.path(), &config);
    let mut protocol = super::DesktopSessionProtocol::new(skills, "main", 20_000);
    for name in ["expert-main", "expert-child"] {
        let path = workspace.path().join("skills").join(name).join("SKILL.md");
        let record = crate::app::agent::skills::InvokedSkillRecord::new(name, &path, None)
            .expect("installed skill record");
        assert!(protocol.skill_state.register_invoked("main", record));
    }

    let history = vec![serde_json::json!({"role": "user", "content": "continue"})];
    let replay = protocol.assemble(&history, &[], true).expect("protocol replay");
    let main = replay
        .iter()
        .position(|message| {
            message["content"].as_str().is_some_and(|body| body.contains("MAIN_WORKFLOW_ONLY"))
        })
        .expect("main replay");
    let child = replay
        .iter()
        .position(|message| {
            message["content"].as_str().is_some_and(|body| body.contains("CHILD_WORKFLOW_ONLY"))
        })
        .expect("child replay");
    assert!(main < child);
}

use crate::app::agent::session::llm;
use crate::app::agent::tools::ToolRuntimeContext;
use crate::session::ui_types as models;
use std::collections::HashSet;

fn unique_session_id(name: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock should be after unix epoch")
        .as_nanos();
    format!("runner-tests-{name}-{nanos}")
}

fn request_with_session(session: &str) -> super::Request {
    super::Request {
        stream: 1,
        session: session.to_string(),
        query: String::new(),
        root: None,
        model: None,
        options: serde_json::json!({}),
        approval: None,
        channel_name: None,
        non_cli_approval_context: None,
        assistant_message_id: None,
        history: Vec::new(),
        persist_app_session_artifacts: false,
        app_session_scope: None,
        abort_token: None,
        session_tools: crate::session::runtime::SessionToolset::default(),
        session_skills: Default::default(),
    }
}

#[test]
fn processor_image_assembly_does_not_emit_terminal_error_after_analysis_exhaustion() {
    use crate::app::agent::multimodal::assets::{ImageAssetScope, ImageAssetStore};
    use crate::app::agent::multimodal::context::ImageTurnContext;
    use crate::app::agent::multimodal::ocr::ImageTextExtractor;
    use async_trait::async_trait;

    struct FailingExtractor;

    #[cfg_attr(target_arch = "wasm32", async_trait(?Send))]
    #[cfg_attr(not(target_arch = "wasm32"), async_trait)]
    impl ImageTextExtractor for FailingExtractor {
        async fn supports_image_input(&self, _model_ref: &str) -> anyhow::Result<bool> {
            Ok(true)
        }

        async fn extract_text(
            &self,
            _model_ref: &str,
            _image_data_uri: &str,
        ) -> anyhow::Result<String> {
            anyhow::bail!("private upstream extraction failure")
        }
    }

    let temp = tempfile::tempdir().expect("image workspace");
    let path = temp.path().join("processor-image.png");
    let image = image::ImageBuffer::from_pixel(4, 4, image::Rgb([1_u8, 2, 3]));
    image.save(&path).expect("write PNG fixture");
    let source = path.to_string_lossy().to_string();
    let store = ImageAssetStore::new(temp.path());
    let mut config = crate::app::agent::config::MultimodalConfig::default();
    config.ocr.enabled = true;
    config.ocr.model_supports_images = false;
    config.ocr.model = Some("vision/reader".to_string());

    let build_result = crate::session::prompt::block_on(ImageTurnContext::build(
        &store,
        ImageAssetScope::new("processor-exhaustion").expect("valid scope"),
        &[],
        Some(&format!("inspect [IMAGE:{source}]")),
        false,
        &config,
        Some("vision/reader"),
        &FailingExtractor,
    ));
    let mut events = Vec::new();
    let mut messages = vec![serde_json::json!({
        "role": "user",
        "content": format!("inspect [IMAGE:{source}]")
    })];
    let assembled = match build_result {
        Ok(context) => {
            context.rewrite_json_messages(&mut messages);
            Some(context)
        }
        Err(error) => {
            events.push(super::StreamEvent::Error(format!(
                "image OCR preprocessing failed: {error}"
            )));
            None
        }
    };

    assert!(assembled.is_some());
    assert!(!events.iter().any(|event| matches!(event, super::StreamEvent::Error(_))));
    assert!(messages[0]["content"].as_str().is_some_and(|content| {
        content.contains("图片识别暂不可用") && !content.contains("data:image")
    }));
}

fn register_scope_project(scope: &str) -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("project tempdir");
    let info = crate::project::Info {
        id: scope.to_string(),
        worktree: temp.path().to_string_lossy().to_string(),
        vcs: None,
        name: None,
        icon: None,
        commands: None,
        time: crate::project::TimeInfo { created: 10, updated: 20, initialized: None },
        sandboxes: Vec::new(),
    };
    crate::project::store_local_test_project(&info).expect("project should write");
    temp
}

fn llm_step(text: &str) -> super::llm_runner::LlmStep {
    super::llm_runner::LlmStep {
        usage: models::TokenUsage {
            input_tokens: 10,
            output_tokens: 5,
            cached_tokens: 2,
            reasoning_tokens: 1,
        },
        finish_reason: Some("stop".to_string()),
        reasoning_content: String::new(),
        text: text.to_string(),
        tool_calls: Vec::new(),
        full_messages: Vec::new(),
    }
}

fn event_texts(events: &[super::StreamEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            super::StreamEvent::KnowledgeSources(_)
            | super::StreamEvent::KnowledgeRetrieval(_)
            | super::StreamEvent::LlmRawArtifact(_)
            | super::StreamEvent::ModelToolCalls(_)
            | super::StreamEvent::ModelRecovery(_) => None,
            super::StreamEvent::Delta(text) => Some(format!("delta:{text}")),
            super::StreamEvent::Tool(event) => {
                Some(format!("tool:{}:{}", event.name, event.payload))
            }
            super::StreamEvent::TodoContinuation => Some("todo-continuation".into()),
            super::StreamEvent::Compaction { phase } => Some(format!("compaction:{phase:?}")),
            super::StreamEvent::Error(text) => Some(format!("error:{text}")),
            super::StreamEvent::Done(_) => Some("done".to_string()),
            super::StreamEvent::PostToolRound { step_index } => {
                Some(format!("post-tool-round:{step_index}"))
            }
            super::StreamEvent::StepStart { step_index, .. } => {
                Some(format!("step-start:{step_index}"))
            }
            super::StreamEvent::StepFinish { step_index, .. } => {
                Some(format!("step-finish:{step_index}"))
            }
            super::StreamEvent::ContextLoaded { paths } => {
                Some(format!("context-loaded:{}", paths.join(",")))
            }
        })
        .collect()
}

#[test]
fn handle_docs_request_lists_docs_files_and_finishes() {
    let workspace = tempfile::tempdir().expect("temp workspace should be created");
    std::fs::create_dir(workspace.path().join("docs")).expect("docs dir should be created");
    std::fs::write(workspace.path().join("docs/guide.md"), "# Guide\n")
        .expect("doc should be written");
    let ctx = ToolRuntimeContext::new(
        unique_session_id("docs"),
        Some(workspace.path().to_string_lossy().to_string()),
    );
    let mut session = super::Session::new(ctx.session.clone());
    let mut events = Vec::new();

    session_engine::runner::handle_docs_request::<super::AgentRunnerHost>(&mut session, &ctx, &mut |event| {
        events.push(event);
        true
    });

    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.messages[0].role, super::Role::Assistant);
    assert!(session.messages[0].content.contains("docs/guide.md"));
    assert_eq!(
        event_texts(&events),
        vec![format!("delta:{}", session.messages[0].content), "done".to_string(),]
    );
}

#[test]
fn handle_docs_request_emits_error_when_docs_directory_is_missing() {
    let workspace = tempfile::tempdir().expect("temp workspace should be created");
    let ctx = ToolRuntimeContext::new(
        unique_session_id("docs-missing"),
        Some(workspace.path().to_string_lossy().to_string()),
    );
    let mut session = super::Session::new(ctx.session.clone());
    let mut events = Vec::new();

    session_engine::runner::handle_docs_request::<super::AgentRunnerHost>(&mut session, &ctx, &mut |event| {
        events.push(event);
        true
    });

    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.messages[0].role, super::Role::System);
    assert_eq!(event_texts(&events), vec!["error:docs 目录不存在"]);
}

#[test]
fn handle_docs_request_stops_before_done_when_delta_is_rejected() {
    let workspace = tempfile::tempdir().expect("temp workspace should be created");
    std::fs::create_dir(workspace.path().join("docs")).expect("docs dir should be created");
    std::fs::write(workspace.path().join("docs/guide.md"), "# Guide\n")
        .expect("doc should be written");
    let ctx = ToolRuntimeContext::new(
        unique_session_id("docs-rejected-delta"),
        Some(workspace.path().to_string_lossy().to_string()),
    );
    let mut session = super::Session::new(ctx.session.clone());
    let mut events = Vec::new();

    session_engine::runner::handle_docs_request::<super::AgentRunnerHost>(&mut session, &ctx, &mut |event| {
        events.push(event);
        false
    });

    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.messages[0].role, super::Role::Assistant);
    assert_eq!(event_texts(&events), vec![format!("delta:{}", session.messages[0].content)]);
}

#[test]
fn run_routes_docs_request_without_starting_an_llm_step() {
    let workspace = tempfile::tempdir().expect("temp workspace should be created");
    std::fs::create_dir(workspace.path().join("docs")).expect("docs dir should be created");
    std::fs::write(workspace.path().join("docs/guide.md"), "# Guide\n")
        .expect("doc should be written");
    let mut req = request_with_session(&unique_session_id("run-docs"));
    req.query = "请列出 docs 文件列表".to_string();
    req.root = Some(workspace.path().to_string_lossy().to_string());
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded_events = std::sync::Arc::clone(&events);

    super::run(req, move |event| {
        recorded_events.lock().expect("events lock should not be poisoned").push(event);
        true
    });

    let events = events.lock().expect("events lock should not be poisoned");
    assert_eq!(event_texts(events.as_slice()).len(), 2);
    assert!(event_texts(events.as_slice())[0].contains("docs/guide.md"));
    assert_eq!(event_texts(events.as_slice())[1], "done");
    assert!(!events.iter().any(|event| matches!(event, super::StreamEvent::StepStart { .. })));
}

#[test]
fn raw_artifact_is_buffered_before_step_finish() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Delta("persisted answer".to_string()),
        crate::app::agent::session::llm::StreamEvent::Done {
            usage: models::TokenUsage::default(),
            finish_reason: Some("stop".to_string()),
        },
    ]);
    let session_id = unique_session_id("raw-before-step-finish");
    let mut req = request_with_session(&session_id);
    req.query = "answer once".to_string();
    req.persist_app_session_artifacts = true;
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_events = std::sync::Arc::clone(&events);

    super::run(req, move |event| {
        observed_events.lock().expect("events lock should not be poisoned").push(event);
        true
    });

    let events = events.lock().expect("events lock should not be poisoned");
    let (raw_index, raw_artifact) = events
        .iter()
        .enumerate()
        .find_map(|(index, event)| match event {
            super::StreamEvent::LlmRawArtifact(artifact) => Some((index, artifact)),
            _ => None,
        })
        .expect("processor must emit a raw artifact");
    assert!(!raw_artifact.context.turn_id.is_empty());
    let finish_index = events
        .iter()
        .position(|event| matches!(event, super::StreamEvent::StepFinish { .. }))
        .expect("processor must emit StepFinish");
    assert!(raw_index < finish_index);
}

#[test]
fn rejected_raw_artifact_stops_before_step_finish() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Delta("persisted answer".to_string()),
        crate::app::agent::session::llm::StreamEvent::Done {
            usage: models::TokenUsage::default(),
            finish_reason: Some("stop".to_string()),
        },
    ]);
    let session_id = unique_session_id("raw-rejected-step-finish");
    let mut req = request_with_session(&session_id);
    req.query = "answer once".to_string();
    req.persist_app_session_artifacts = true;
    req.assistant_message_id = Some("assistant-turn-rejected-raw".to_string());
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let observed_events = std::sync::Arc::clone(&events);

    super::run(req, move |event| {
        let reject = matches!(event, super::StreamEvent::LlmRawArtifact(_));
        observed_events.lock().expect("events lock should not be poisoned").push(event);
        if reject {
            return false;
        }
        true
    });

    let events = events.lock().expect("events lock should not be poisoned");
    assert!(events.iter().any(|event| matches!(event, super::StreamEvent::LlmRawArtifact(_))));
    assert!(!events.iter().any(|event| matches!(event, super::StreamEvent::StepFinish { .. })));
}

#[test]
fn acp_context_preflight_preserves_large_prompt_without_local_compaction() {
    for agent in ["codex", "claude", "gemini", "custom-agent"] {
        let mut messages = vec![serde_json::json!({
            "role": "user",
            "content": "large ACP request ".repeat(4096),
        })];
        let original = messages.clone();
        let mut req = request_with_session("acp-context-preflight");
        req.options = serde_json::json!({ "acp_agent": agent, "acp_model_source": "cli_local" });
        let model = session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
            .expect("resolve ACP model");

        let result = super::prepare_context_before_llm_step(
            &mut messages,
            &["system".repeat(8192)],
            &[],
            &model.limit,
            Some(100_000),
            super::is_acp_request(&req.options),
        )
        .expect("ACP owns context governance");

        assert!(!result.needs_internal_compaction);
        assert_eq!(messages, original);
    }
}

#[test]
fn desktop_compaction_tool_pairs_keep_native_and_bounded_ordinary_evidence() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Delta("remembered context".to_string()),
        crate::app::agent::session::llm::StreamEvent::Done {
            usage: models::TokenUsage::default(),
            finish_reason: Some("stop".to_string()),
        },
    ]);
    let mut messages = vec![
        serde_json::json!({ "role": "system", "content": "system" }),
        serde_json::json!({ "role": "user", "content": "old request" }),
        serde_json::json!({ "role": "assistant", "content": "old response" }),
        serde_json::json!({
            "role": "user",
            "content": "latest request",
            "_vw_source": {
                "kind": "user",
                "rpcId": "desktop-compaction-request",
                "clientTimeZone": "Asia/Shanghai",
            }
        }),
        serde_json::json!({
            "role": "assistant",
            "tool_calls": [{
                "id": "pdf-call", "type": "function",
                "function": {"name": "pdf_read", "arguments": "{}"},
            }],
        }),
        serde_json::json!({
            "role": "user",
            "content": "PDF page 1 of 1; PNG 1x1\n[IMAGE:data:image/png;base64,AA==]",
        }),
        serde_json::json!({
            "role": "tool", "tool_call_id": "pdf-call",
            "content": format!("Rendered PDF page {}", "页".repeat(250_000)),
        }),
    ];
    let native_pair = [
        serde_json::json!({"type":"tool_search_call","call_id":"search-call","execution":"client","status":"completed","arguments":{"query":"ledger"}}),
        serde_json::json!({"type":"tool_search_output","call_id":"search-call","execution":"client","status":"completed","tools":[]}),
    ]
    .map(|item| serde_json::json!({"role":"native","content":item.to_string()}));
    drop(messages.splice(6..6, native_pair.iter().cloned()));
    messages.extend([
        serde_json::json!({"role":"assistant","tool_calls":[
            {"id":"complete-half","type":"function","function":{"name":"read","arguments":"{}"}},
            {"id":"missing-half","type":"function","function":{"name":"read","arguments":"{}"}},
        ]}),
        serde_json::json!({"role":"tool","tool_call_id":"complete-half","content":"partial batch"}),
        serde_json::json!({"role":"tool","tool_call_id":"orphan","content":"orphan output"}),
    ]);
    let ordinary_call = messages[4].clone();
    let pdf_image = messages[5].clone();
    let mut events = Vec::new();

    let compacted = session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        "runner-transient-compaction",
        None,
        &mut messages,
        &mut Some(3),
        "provider/model",
        &mut |event| {
            events.push(event);
            true
        },
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
        0,
        |_| Ok(true),
    )
    .expect("summary should succeed");

    assert!(compacted);
    let retained_call = messages.iter().find(|message| message["tool_calls"][0]["id"] == "pdf-call");
    assert_eq!(retained_call, Some(&ordinary_call), "continuation lost pdf-call");
    assert_eq!(messages[3], pdf_image);
    assert_eq!(&messages[4..6], &native_pair);
    assert_eq!(messages[6]["tool_call_id"], "pdf-call");
    let result = messages[6]["content"].as_str().unwrap();
    assert!(result.starts_with("Rendered PDF page"));
    assert!(result.len() <= 4096);
    assert!(result.contains("…<middle truncated>…"));
    assert_eq!(messages.len(), 7);
    assert!(
        messages[0]["content"].as_str().is_some_and(|text| text.contains("remembered context"))
    );
    assert_eq!(messages[1]["content"], "latest request");
    assert_eq!(messages[1]["_vw_source"]["rpcId"], "desktop-compaction-request");
    assert_eq!(messages[1]["_vw_source"]["clientTimeZone"], "Asia/Shanghai");
    let summary_requests = super::llm_runner::take_test_llm_messages("runner-transient-compaction");
    assert_eq!(summary_requests.len(), 1);
    assert!(summary_requests[0].messages.iter().any(|message| message["content"] == "old response"));
    assert!(summary_requests[0].messages.iter().all(|message| {
        message["tool_calls"].is_null() && message["role"] != "tool" && message["role"] != "native"
    }));
    assert_eq!(super::llm_runner::take_test_llm_stream_tool_ids(), vec![Vec::<String>::new()]);
    assert!(matches!(
        events.as_slice(),
        [
            super::StreamEvent::Compaction { phase: super::CompactionPhase::Started },
            super::StreamEvent::Compaction { phase: super::CompactionPhase::Completed },
        ]
    ));
}

#[test]
fn compaction_lifecycle_keeps_history_and_omits_completion_when_summary_fails() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Error(
            crate::app::agent::session::message::AssistantError::Unknown {
                message: "summary unavailable".to_string(),
            },
        ),
    ]);
    let mut messages = vec![
        serde_json::json!({ "role": "system", "content": "system" }),
        serde_json::json!({ "role": "user", "content": "old request" }),
        serde_json::json!({ "role": "user", "content": "latest request" }),
    ];
    let before = messages.clone();
    let mut events = Vec::new();

    let error = session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        "runner-transient-compaction-failure",
        None,
        &mut messages,
        &mut Some(2),
        "provider/model",
        &mut |event| {
            events.push(event);
            true
        },
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
        0,
        |_| Ok(true),
    )
    .expect_err("failed summaries must not change history");

    assert!(error.contains("summary unavailable"));
    assert_eq!(messages, before);
    assert!(matches!(
        events.as_slice(),
        [super::StreamEvent::Compaction { phase: super::CompactionPhase::Started },]
    ));
}

#[test]
fn handle_structured_tool_calls_records_denied_result_for_unallowed_tool() {
    let session_id = unique_session_id("structured-denied");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut session_protocol = super::DesktopSessionProtocol::default();
    let mut events = Vec::new();
    let step_out = super::llm_runner::LlmStep {
        tool_calls: vec![llm::ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "call-denied".to_string(),
            name: "not_allowed".to_string(),
            arguments: "{}".to_string(),
        }],
        ..llm_step("")
    };

    let ran_todo_update = session_engine::runner::handle_structured_tool_calls::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &HashSet::new(),
        "base system",
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut session_protocol,
        &step_out,
        "",
        1,
        false,
        1,
    );

    assert!(!ran_todo_update);
    assert!(session.messages.is_empty());
    assert!(events.is_empty());
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[0]["role"].as_str(), Some("assistant"));
    assert_eq!(llm_messages[1]["role"].as_str(), Some("tool"));
    assert_eq!(llm_messages[1]["content"].as_str(), Some("tool denied: not_allowed"));
}

#[test]
fn handle_structured_tool_calls_resolves_qualified_builtins_before_allowlist_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fixture.txt");
    std::fs::write(&path, "qualified tool fixture").unwrap();
    let session_id = unique_session_id("structured-qualified");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(
        session_id.clone(),
        Some(dir.path().to_string_lossy().into_owned()),
    );
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut tool_state = super::ToolSessionState::default();
    let mut session_protocol = super::DesktopSessionProtocol::default();
    let step_out = super::llm_runner::LlmStep {
        tool_calls: vec![
            llm::ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "call-read".to_string(),
                name: "functions.file_read".to_string(),
                arguments: serde_json::json!({"path": &path}).to_string(),
            },
            llm::ToolCall {
                kind: Default::default(),
                namespace: None,
                id: "call-write".to_string(),
                name: "functions.file_write".to_string(),
                arguments: serde_json::json!({"path": &path, "content": "blocked"}).to_string(),
            },
        ],
        ..llm_step("")
    };

    session_engine::runner::handle_structured_tool_calls::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &HashSet::from(["file_read".to_string()]),
        "base system",
        &mut llm_messages,
        &mut models::TokenUsage::default(),
        &mut |_| true,
        &mut tool_state,
        &mut session_protocol,
        &step_out,
        "",
        1,
        false,
        1,
    );

    assert!(
        llm_messages[1]["content"].as_str().unwrap().contains("qualified tool fixture")
    );
    assert_eq!(llm_messages[2]["content"].as_str(), Some("tool denied: file_write"));
    assert_eq!(std::fs::read_to_string(path).unwrap(), "qualified tool fixture");
}

#[test]
fn handle_structured_tool_calls_denies_allowed_tool_on_last_step() {
    let session_id = unique_session_id("structured-last-step-denied");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut session_protocol = super::DesktopSessionProtocol::default();
    let mut allowed_tools = HashSet::new();
    allowed_tools.insert("otherwise_allowed".to_string());
    let step_out = super::llm_runner::LlmStep {
        tool_calls: vec![llm::ToolCall {
            kind: Default::default(),
            namespace: None,
            id: "call-last-step".to_string(),
            name: "otherwise_allowed".to_string(),
            arguments: "{}".to_string(),
        }],
        ..llm_step("")
    };

    let ran_todo_update = session_engine::runner::handle_structured_tool_calls::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &allowed_tools,
        "base system",
        &mut llm_messages,
        &mut total_usage,
        &mut |_| true,
        &mut tool_state,
        &mut session_protocol,
        &step_out,
        "",
        1,
        true,
        101,
    );

    assert!(!ran_todo_update);
    assert!(session.messages.is_empty());
    assert_eq!(tool_state.non_todo_tool_runs, 0);
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(
        llm_messages[1]["content"].as_str(),
        Some(
            "tool unavailable: maximum tool iteration budget reached; \
             `otherwise_allowed` was not rejected by the permission policy"
        )
    );
}

#[test]
fn handle_assistant_text_branch_accepts_plain_final_text() {
    let session_id = unique_session_id("plain-text");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 2usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let step_out = llm_step("  final answer  ");

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        "final answer",
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    assert!(!should_continue);
    assert_eq!(retries, 0);
    assert_eq!(step, 0);
    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.messages[0].content, "final answer");
    assert_eq!(llm_messages.len(), 1);
    assert_eq!(llm_messages[0]["content"].as_str(), Some("final answer"));
    assert_eq!(event_texts(&events), vec!["done"]);
}

#[test]
fn legacy_require_agent_tool_option_does_not_reject_plain_final_text() {
    let session_id = unique_session_id("required-agent-tool-plain-text");
    let mut req = request_with_session(&session_id);
    req.options = serde_json::json!({ "require_agent_tool": true });
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 0usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();

    let step_out = llm_step("plain final answer");

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        "plain final answer",
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    assert!(!should_continue);
    assert_eq!(event_texts(&events), vec!["done"]);
}

#[test]
fn handle_assistant_text_branch_retries_empty_text_with_reasoning_message() {
    let session_id = unique_session_id("empty-text");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 0usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let mut step_out = llm_step("   ");
    step_out.reasoning_content = "reasoning only".to_string();

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        "",
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    assert!(should_continue);
    assert_eq!(retries, 1);
    assert_eq!(step, 1);
    assert_eq!(session.messages.len(), 1);
    assert_eq!(session.messages[0].role, super::Role::System);
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[0]["reasoning_content"].as_str(), Some("reasoning only"));
    assert_eq!(llm_messages[1]["role"].as_str(), Some("system"));
    assert!(events.is_empty());
}

#[test]
fn todo_continuation_stops_when_remaining_work_does_not_decrease() {
    use crate::app::agent::tools::{TODO_WRITE_TOOL_ID, todo};

    let session_id = unique_session_id("incomplete-todos");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 0usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let mut allowed_tools = HashSet::new();
    allowed_tools.insert(TODO_WRITE_TOOL_ID.to_string());

    let seed = serde_json::json!({
        "todos": [
            {"id": "1", "content": "prepare assets", "status": "pending"},
            {"id": "2", "content": "generate preview", "status": "in_progress"},
            {"id": "3", "content": "save project", "status": "completed"}
        ]
    })
    .to_string();
    todo::write(&seed, &ctx).expect("seed incomplete todos");

    let blocker = "生成预览需要等待剪辑服务恢复。";
    for (index, expected_continuation) in [true, true, false].into_iter().enumerate() {
        if index == 1 {
            todo::write(r#"{"merge":true,"todos":[{"id":"1","status":"completed"}]}"#, &ctx)
                .expect("sync finished asset task");
        }
        let should_continue =
            session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
                &req,
                &mut session,
                &ctx,
                &allowed_tools,
                &mut llm_messages,
                &mut total_usage,
                &mut |event| {
                    events.push(event);
                    true
                },
                &mut tool_state,
                &mut retries,
                &mut step,
                &llm_step(blocker),
                blocker,
                &empty_tools,
                false,
                index as u32 + 1,
                None,
                &mut false,
            );
        assert_eq!(should_continue, expected_continuation);
    }

    assert_eq!(step, 2);
    assert!(session.messages.iter().any(|message| {
        message.role == super::Role::User && message.content.contains("任务未完成")
    }));
    assert_eq!(
        events.iter().filter(|event| matches!(event, super::StreamEvent::TodoContinuation)).count(),
        2
    );
    assert!(!events.iter().any(
        |event| matches!(event, super::StreamEvent::Delta(text) if text.contains("任务未完成"))
    ));
    assert_eq!(event_texts(&events), vec!["todo-continuation", "todo-continuation", "done"]);
    let todos: Vec<todo::Todo> =
        serde_json::from_str(&todo::read(&ctx).expect("read todos")).expect("parse todos");
    assert_eq!(todos[0].status, "completed");
    assert_eq!(todos[1].status, "in_progress");
}

#[test]
fn unfinished_todos_do_not_auto_complete_from_assistant_text() {
    use crate::app::agent::tools::{TODO_WRITE_TOOL_ID, todo};

    let session_id = unique_session_id("assistant-text-does-not-complete-todos");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState { non_todo_tool_runs: 1, ..Default::default() };
    let mut retries = 0usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let mut allowed_tools = HashSet::new();
    allowed_tools.insert(TODO_WRITE_TOOL_ID.to_string());
    let answer = "I completed the requested work after inspecting the repository, applying the changes, and verifying the result.";
    let step_out = llm_step(answer);

    let seed = serde_json::json!({
        "todos": [{
            "id": "1",
            "content": "still pending work",
            "status": "pending",
            "priority": "medium"
        }]
    })
    .to_string();
    todo::write(&seed, &ctx).expect("seed incomplete todos");

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &allowed_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        answer,
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    let todos: Vec<todo::Todo> =
        serde_json::from_str(&todo::read(&ctx).expect("read todos")).expect("parse todos");
    assert!(should_continue);
    assert_eq!(todos[0].status, "pending");
    assert_eq!(step, 1);
    assert!(!event_texts(&events).iter().any(|text| text == "done"));
}

#[test]
fn handle_empty_assistant_text_emits_terminal_error_after_retry_limit() {
    let session_id = unique_session_id("empty-limit");
    let req = request_with_session(&session_id);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut retries = super::EMPTY_RESPONSE_RETRY_LIMIT;
    let mut step = 7;
    let mut events = Vec::new();

    let should_continue = session_engine::runner::handle_empty_assistant_text::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &mut llm_messages,
        &mut |event| {
            events.push(event);
            true
        },
        &mut retries,
        &mut step,
        "unused reasoning",
        true,
        101,
    );

    assert!(!should_continue);
    assert_eq!(step, 7);
    assert!(llm_messages.is_empty());
    assert_eq!(session.messages[0].role, super::Role::System);
    assert!(event_texts(&events)[0].contains("任务终止"));
}

#[test]
fn handle_empty_assistant_text_retries_at_limit_boundary() {
    let session_id = unique_session_id("empty-limit-boundary");
    let req = request_with_session(&session_id);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut retries = super::EMPTY_RESPONSE_RETRY_LIMIT - 1;
    let mut step = 9;
    let mut events = Vec::new();

    let should_continue = session_engine::runner::handle_empty_assistant_text::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &mut llm_messages,
        &mut |event| {
            events.push(event);
            true
        },
        &mut retries,
        &mut step,
        "boundary reasoning",
        false,
        100,
    );

    assert!(should_continue);
    assert_eq!(retries, super::EMPTY_RESPONSE_RETRY_LIMIT);
    assert_eq!(step, 10);
    assert_eq!(llm_messages.len(), 2);
    assert_eq!(llm_messages[0]["reasoning_content"].as_str(), Some("boundary reasoning"));
    assert_eq!(llm_messages[1]["content"].as_str(), Some(super::EMPTY_RESPONSE_RETRY_PROMPT));
    assert!(events.is_empty());
}

#[test]
fn compaction_lifecycle_failure_preserves_multibyte_history() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Error(
            crate::app::agent::session::message::AssistantError::Unknown {
                message: "summary unavailable".to_string(),
            },
        ),
    ]);
    let mut messages = vec![
        serde_json::json!({"role": "user", "content": "中文😀".repeat(5000)}),
        serde_json::json!({"role": "assistant", "tool_calls": [{"id": "call-1", "function": {"name": "read", "arguments": "{}"}}]}),
        serde_json::json!({"role": "tool", "tool_call_id": "call-1", "content": "final decision"}),
        serde_json::json!({"role": "user", "content": "continue"}),
    ];
    let before = messages.clone();
    let mut events = Vec::new();
    let error = session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        "chunk-failure",
        None,
        &mut messages,
        &mut Some(3),
        "provider/model",
        &mut |event| {
            events.push(event);
            true
        },
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
        0,
        |_| Ok(true),
    )
    .unwrap_err();
    assert!(error.contains("summary unavailable"));
    assert_eq!(messages, before);
    assert_eq!(super::llm_runner::take_test_llm_stream_tool_ids().len(), 1);
    assert!(matches!(
        events.as_slice(),
        [super::StreamEvent::Compaction { phase: super::CompactionPhase::Started }]
    ));
}

#[test]
fn compaction_lifecycle_rejects_truncated_summary_without_replacing_history() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::app::agent::session::llm::StreamEvent::Delta("unfinished summary".to_string()),
        crate::app::agent::session::llm::StreamEvent::Done {
            usage: models::TokenUsage::default(),
            finish_reason: Some("length".to_string()),
        },
    ]);
    let mut messages = vec![
        serde_json::json!({"role": "user", "content": "old request"}),
        serde_json::json!({"role": "user", "content": "continue"}),
    ];
    let before = messages.clone();
    let error = session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        "truncated-summary",
        None,
        &mut messages,
        &mut Some(1),
        "provider/model",
        &mut |_| true,
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
        0,
        |_| Ok(true),
    )
    .unwrap_err();
    assert!(error.contains("truncated"));
    assert_eq!(messages, before);
}

#[test]
fn compaction_lifecycle_user_anchor_survives_identical_tool_message_and_rebuild() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    let user = serde_json::json!({"role": "user", "content": "continue", "_vw_source": {"rpcId": "original"}});
    let mut messages = vec![user.clone()];
    let mut current_user_index = Some(0);
    for round in 0..2 {
        messages.push(serde_json::json!({"role": "assistant", "tool_calls": [{"id": format!("call-{round}"), "function": {"name": "read", "arguments": "{}"}}]}));
        messages.push(serde_json::json!({"role": "tool", "tool_call_id": format!("call-{round}"), "content": format!("completed tool round {round}")}));
        messages.push(serde_json::json!({"role": "user", "content": "continue"}));
        super::llm_runner::enqueue_test_llm_stream(vec![
            crate::app::agent::session::llm::StreamEvent::Delta(format!(
                "remembered round {round}"
            )),
            crate::app::agent::session::llm::StreamEvent::Done {
                usage: models::TokenUsage::default(),
                finish_reason: Some("stop".to_string()),
            },
        ]);
        assert!(
            session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
                "successive-rounds",
                None,
                &mut messages,
                &mut current_user_index,
                "provider/model",
                &mut |_| true,
                None,
                &crate::provider::provider::resolve_model_limit(None, None, None),
                0,
                |_| Ok(true),
            )
            .unwrap()
        );
        for retained_round in 0..=round {
            let id = format!("call-{retained_round}");
            assert!(messages.iter().any(|message| message["tool_calls"][0]["id"] == id));
            assert!(messages.iter().any(|message| {
                message["tool_call_id"] == id
                    && message["content"] == format!("completed tool round {retained_round}")
            }));
        }
        assert_eq!(messages[1], user);
        assert_eq!(current_user_index, Some(1));
        assert!(
            messages[0]["content"].as_str().unwrap().contains(&format!("remembered round {round}"))
        );
    }
    assert_eq!(
        super::llm_runner::take_test_llm_stream_tool_ids(),
        vec![Vec::<String>::new(), Vec::<String>::new()]
    );
}

#[test]
fn desktop_compaction_checkpoint_boundary_replays_two_compactions() {
    use serde_json::json;

    let _guard = super::llm_runner::test_llm_stream_guard();
    let id = unique_session_id("checkpoint-replay");
    let prefix = vec![
        json!({"role":"user","content":"old task ".repeat(200)}),
        json!({"role":"assistant","content":"old details"}),
        json!({"role":"user","content":"current task"}),
        json!({"role":"assistant","tool_calls":[{"id":"old-call","type":"function","function":{"name":"read","arguments":"{}"}}]}),
        json!({"role":"tool","tool_call_id":"old-call","content":"old evidence"}),
    ];
    let delta = [
        json!({"role":"assistant","tool_calls":[{"id":"new-call","type":"function","function":{"name":"read","arguments":"{}"}}]}),
        json!({"role":"tool","tool_call_id":"new-call","content":"new evidence"}),
    ];
    let mut boundary = session_engine::runner_protocol::CompactionBoundary {
        source: prefix.clone(),
        live_prefix_len: prefix.len(),
        hidden_prefetch: 0..0,
    };
    let mut raw = prefix.clone();
    let mut context = prefix.clone();
    let mut user = Some(2);
    for round in 0..2 {
        if round == 1 {
            raw.extend_from_slice(&delta);
            context.extend_from_slice(&delta);
        }
        super::llm_runner::enqueue_test_llm_stream(vec![
            crate::session::llm::StreamEvent::Delta(if round == 0 {
                "decision ".repeat(200)
            } else {
                "decision".into()
            }),
            crate::session::llm::StreamEvent::Done {
                usage: Default::default(),
                finish_reason: Some("stop".into()),
            },
        ]);
        assert!(
            session_engine::runner_protocol::compact_transient_history_for_request::<
                super::AgentRunnerHost,
            >(
                &id,
                Some(&mut boundary),
                &mut context,
                &mut user,
                "provider/model",
                &mut |_| true,
                None,
                &crate::provider::provider::resolve_model_limit(None, None, None),
                0,
                |_| Ok(true),
            )
            .unwrap()
        );
    }

    let summary_requests = super::llm_runner::take_test_llm_messages(&id);
    assert_eq!(summary_requests.len(), 2);
    assert!(summary_requests[1].messages.iter().all(|message| {
        message["tool_calls"][0]["id"] != "new-call" && message["content"] != "new evidence"
    }));

    let mut resumed =
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(&id, &raw))
            .unwrap();
    assert_eq!(resumed, context);
    let next = json!({"role":"user","content":"next task"});
    resumed.push(next.clone());
    raw.push(next.clone());
    context.push(next);
    let restored =
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(&id, &raw))
            .unwrap();
    assert_eq!(restored, resumed, "the new suffix must replay once in its original order");
    assert_eq!(restored, context, "restored history must match live message order and tool IDs");
    for call_id in ["old-call", "new-call"] {
        assert_eq!(restored.iter().filter(|message| message["tool_call_id"] == call_id).count(), 1,);
    }
    assert_eq!(&raw[..prefix.len()], &prefix);

    let fork = unique_session_id("checkpoint-fork");
    let directory = crate::project::instance::directory();
    crate::session::prompt::block_on(crate::session::compaction_checkpoint::copy_fork(
        &directory, &directory, &id, &fork, &raw,
    ))
    .unwrap();
    assert_eq!(
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(
            &fork, &raw
        ))
        .unwrap(),
        restored,
    );

    raw[0]["content"] = json!("edited task");
    assert_eq!(
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(&id, &raw))
            .unwrap(),
        raw,
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn desktop_interrupted_summary_checkpoint_preserves_last_complete_checkpoint() {
    use crate::session::{compaction_checkpoint, prompt::block_on};
    use agent_database::GlobalDatabase;
    use agent_project::store::ProjectStore;
    use models::{ChatMessage, ChatRole, ChatSession};
    use session_engine::compaction::CompactionHost;
    use session_engine::runner_protocol::{
        CompactionBoundary, compact_transient_history_for_request,
    };
    use session_store::store::SessionStore;

    let _guard = super::llm_runner::test_llm_stream_guard();
    let id = unique_session_id("interrupted-summary");
    let workspace = tempfile::tempdir().unwrap();
    let database = GlobalDatabase::new(workspace.path().join("global.sqlite3")).unwrap();
    let project_id = "compaction-regression";
    let scope = agent_project::project_scope_for_default_tenant(project_id).unwrap();
    ProjectStore::new(database.clone())
        .unwrap()
        .create(
            scope.tenant_scope(),
            &agent_project::Info {
                id: project_id.to_owned(),
                worktree: workspace.path().to_string_lossy().into_owned(),
                vcs: None,
                name: None,
                icon: None,
                commands: None,
                time: agent_project::TimeInfo { created: 1, updated: 1, initialized: None },
                sandboxes: Vec::new(),
            },
        )
        .unwrap();
    let store = SessionStore::new(database).unwrap();
    let message = |role, content: &str| ChatMessage {
        role,
        content: content.into(),
        model: None,
        think_timing: Vec::new(),
        processing_timing: None,
    };
    let mut transcript = ChatSession {
        id: id.clone(),
        title: "Compaction regression".into(),
        messages: vec![
            message(ChatRole::User, "old task"),
            message(ChatRole::Assistant, "old details"),
            message(ChatRole::User, "current task"),
        ],
        message_ids: vec![
            Some("old-user".into()),
            Some("old-assistant".into()),
            Some("current-user".into()),
        ],
        calls: Vec::new(),
        steps: Vec::new(),
        created_ms: 1,
        updated_ms: 1,
    };
    let read_raw = |expected: &ChatSession| {
        let snapshot =
            store.load_session(&scope, &id).unwrap().expect("reload original transcript");
        assert_eq!(snapshot.messages, expected.messages);
        assert_eq!(snapshot.message_ids, expected.message_ids);
        snapshot
            .messages
            .iter()
            .flat_map(<crate::tools::context::AgentContextHost as CompactionHost>::project_message)
            .collect::<Vec<_>>()
    };
    store.save_session(&scope, &transcript).expect("persist original transcript");
    let source = read_raw(&transcript);
    block_on(compaction_checkpoint::save(&id, &source, "old checkpoint", Some(source[2].clone())))
        .expect("persist old checkpoint");
    let prefix = block_on(compaction_checkpoint::restore(&id, &source)).unwrap();
    assert_eq!(prefix[0]["content"], "[Compaction summary]\nold checkpoint");

    transcript
        .messages
        .push(message(ChatRole::Tool, "tool read\n{\"output\":\"tool evidence\"}\n"));
    transcript.message_ids.push(Some("tool-result".into()));
    transcript.updated_ms += 1;
    store.save_session(&scope, &transcript).expect("persist completed tool step");
    let raw = read_raw(&transcript);
    let mut live = prefix.clone();
    live.extend_from_slice(&raw[source.len()..]);
    let mut boundary =
        CompactionBoundary { source, live_prefix_len: prefix.len(), hidden_prefetch: 0..0 };
    let mut user_index = Some(1);
    let before = live.clone();
    let done = |reason: &str| llm::StreamEvent::Done {
        usage: Default::default(),
        finish_reason: Some(reason.into()),
    };
    let incomplete = [
        (vec![llm::StreamEvent::Delta("partial checkpoint".into())], Some("模型响应流中断")),
        (
            vec![llm::StreamEvent::Delta("truncated checkpoint".into()), done("length")],
            Some("truncated"),
        ),
        (vec![done("stop")], Some("empty summary")),
    ];
    for (stream, expected_error) in incomplete
        .into_iter()
        .chain([(vec![llm::StreamEvent::Delta("new checkpoint".into()), done("stop")], None)])
    {
        super::llm_runner::enqueue_test_llm_stream(stream);
        let mut completed = false;
        let result = compact_transient_history_for_request::<super::AgentRunnerHost>(
            &id,
            Some(&mut boundary),
            &mut live,
            &mut user_index,
            "provider/model",
            &mut |event| {
                completed |= matches!(
                    event,
                    super::StreamEvent::Compaction { phase: super::CompactionPhase::Completed }
                );
                true
            },
            None,
            &crate::provider::provider::resolve_model_limit(None, None, None),
            0,
            |_| Ok(true),
        );
        let restored =
            block_on(compaction_checkpoint::restore(&id, &read_raw(&transcript))).unwrap();
        if let Some(expected_error) = expected_error {
            assert_eq!(restored, before, "failed summary must keep the old checkpoint");
            assert_eq!(live, before);
            assert!(!completed);
            let error = result.expect_err("incomplete summary must fail");
            assert!(error.contains(expected_error), "{error}");
        } else {
            assert!(result.expect("explicit Done must install the summary"));
            assert!(completed);
            assert_eq!(restored[0]["content"], "[Compaction summary]\nnew checkpoint");
            assert_eq!(restored[1..], before[1..]);
            assert_eq!(restored, live);
        }
    }
}

#[test]
fn compaction_lifecycle_checkpoint_write_failure_keeps_raw_history() {
    let _guard = super::llm_runner::test_llm_stream_guard();
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::session::llm::StreamEvent::Delta("summary".into()),
        crate::session::llm::StreamEvent::Done {
            finish_reason: Some("stop".into()),
            usage: Default::default(),
        },
    ]);
    let raw = vec![
        serde_json::json!({"role":"user","content":"old"}),
        serde_json::json!({"role":"user","content":"current"}),
    ];
    let mut boundary = session_engine::runner_protocol::CompactionBoundary {
        source: raw.clone(),
        live_prefix_len: raw.len(),
        hidden_prefetch: 0..0,
    };
    let id = "checkpoint".repeat(105);
    let mut context = raw.clone();
    let mut events = Vec::new();
    let mut candidate_validated = false;
    let result = session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        &id,
        Some(&mut boundary),
        &mut context,
        &mut Some(1),
        "provider/model",
        &mut |event| {
            events.push(event);
            true
        },
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
        0,
        |_| {
            candidate_validated = true;
            Ok(true)
        },
    );
    assert!(candidate_validated);
    assert!(result.is_err());
    let restored =
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(&id, &raw))
            .unwrap();
    assert_eq!(restored, raw);
    assert_eq!(context, raw);
    assert_eq!(events.len(), 1);
    assert!(matches!(
        events[0],
        super::StreamEvent::Compaction { phase: super::CompactionPhase::Started }
    ));
}

#[test]
fn compaction_lifecycle_installs_only_valid_uncancelled_candidates() {
    use serde_json::json;

    let _guard = super::llm_runner::test_llm_stream_guard();
    let id = unique_session_id("checkpoint-candidate");
    let raw = vec![
        json!({"role":"user","content":"old ".repeat(100)}),
        json!({"role":"user","content":"continue"}),
    ];
    let mut boundary = session_engine::runner_protocol::CompactionBoundary {
        source: raw.clone(),
        live_prefix_len: raw.len(),
        hidden_prefetch: 0..0,
    };
    let mut context = raw.clone();
    let mut user = Some(1);
    let token = tokio_util::sync::CancellationToken::new();
    let restore = || {
        crate::session::prompt::block_on(crate::session::compaction_checkpoint::restore(&id, &raw))
            .unwrap()
    };
    for attempt in 0..3 {
        super::llm_runner::enqueue_test_llm_stream(vec![
            crate::session::llm::StreamEvent::Delta("remember decision".into()),
            crate::session::llm::StreamEvent::Done {
                finish_reason: Some("stop".into()),
                usage: Default::default(),
            },
        ]);
        let result = session_engine::runner_protocol::compact_transient_history_for_request::<
            super::AgentRunnerHost,
        >(
            &id,
            Some(&mut boundary),
            &mut context,
            &mut user,
            "provider/model",
            &mut |event| {
                !matches!(
                    event,
                    super::StreamEvent::Compaction { phase: super::CompactionPhase::Completed }
                )
            },
            (attempt < 2).then_some(&token),
            &crate::provider::provider::resolve_model_limit(None, None, None),
            0,
            |_| {
                if attempt == 0 {
                    return Ok(false);
                }
                if attempt == 1 {
                    token.cancel();
                }
                Ok(true)
            },
        );
        match attempt {
            0 => assert!(!result.unwrap()),
            1 => assert_eq!(result.unwrap_err(), "执行已取消"),
            _ => assert_eq!(result.unwrap_err(), "stream consumer stopped"),
        }
        assert_eq!(restore(), context);
        if attempt < 2 {
            assert_eq!(context, raw);
        }
    }
    assert_ne!(context, raw);
}

#[test]
fn model_recovery_preflight_and_network_share_budget() {
    use crate::provider::provider;
    use crate::session::processor::{RecoveryPhase, StreamEvent};
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "https://example.test/v1",
            None,
        ));
    let _streams = crate::session::processor::test_llm_stream_guard();
    let mut req = request_with_session("preflight-budget");
    req.model = Some("model-recovery/original".into());
    let mut budget = super::super::recovery::RetryBudget::new(2, 0);
    let mut events = Vec::new();
    let mut reads = 0;
    let selected = provider::with_config_read_failures(&[std::io::ErrorKind::TimedOut], || {
        budget.run(
            false,
            None,
            &mut |event| {
                events.push(event);
                true
            },
            |_| {
                reads += 1;
                session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
            },
        )
    })
    .unwrap();
    assert_eq!(selected.model, "model-recovery/original");
    assert_eq!(reads, 2);
    for _ in 0..2 {
        crate::session::processor::enqueue_test_llm_stream(vec![
            crate::session::llm::StreamEvent::Error(
                crate::session::message::AssistantError::APIError {
                    message: "temporary network fault".into(),
                    status_code: Some(503),
                    is_retryable: true,
                    response_headers: None,
                    response_body: None,
                    metadata: None,
                },
            ),
        ]);
    }
    assert!(
        super::llm_runner::run_llm_step_with_budget(
            &req.session,
            &[],
            &[],
            Some(selected.model),
            &serde_json::json!({}),
            &[],
            &std::collections::HashSet::new(),
            &mut |event| {
                events.push(event);
                true
            },
            &mut budget,
            None
        )
        .is_err()
    );
    assert_eq!(super::llm_runner::take_test_llm_stream_tool_ids().len(), 2);
    let states = events
        .iter()
        .filter_map(|event| match event {
            StreamEvent::ModelRecovery(state) => Some(state),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(states.last().unwrap().phase, RecoveryPhase::Stopped);
    assert_eq!((states.last().unwrap().attempt, states.last().unwrap().max_attempts), (3, 3));
}

#[test]
fn model_recovery_preflight_exhaustion_and_permanent_resolution_stop() {
    use crate::provider::provider;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "https://example.test/v1",
            None,
        ));
    let mut req = request_with_session("preflight-stop");
    req.model = Some("model-recovery/original".into());
    let mut budget = super::super::recovery::RetryBudget::new(2, 0);
    let mut reads = 0;
    let result = provider::with_config_read_failures(&[std::io::ErrorKind::TimedOut; 3], || {
        budget.run(false, None, &mut |_| true, |_| {
            reads += 1;
            session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
        })
    });
    assert!(result.is_err());
    assert_eq!(reads, 3);
    for model in ["model-recovery/missing", "model-recovery/disabled", "/invalid"] {
        req.model = Some(model.into());
        let mut reads = 0;
        assert!(
            super::super::recovery::RetryBudget::new(2, 0)
                .run(false, None, &mut |_| true, |_| {
                    reads += 1;
                    session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
                })
                .is_err()
        );
        assert_eq!(reads, 1);
    }
    let mut reads = 0;
    let result =
        provider::with_config_read_failures(&[std::io::ErrorKind::PermissionDenied; 3], || {
            super::super::recovery::RetryBudget::new(2, 0).run(false, None, &mut |_| true, |_| {
                reads += 1;
                session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req)
            })
        });
    assert!(result.is_err());
    assert_eq!(reads, 1);
}

#[test]
fn manual_main_model_save_changes_next_auto_request_in_same_session() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env_lock = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "https://example.test/v1",
            Some("fixture-key"),
        ));
    runtime
        .block_on(crate::config::update_global(serde_json::json!({
            "providers": {"model-recovery": {"models": {
                "original": {"status": "active", "tool_call": true},
                "replacement": {"status": "active", "tool_call": true}
            }}}
        })))
        .unwrap();
    let project = tempfile::tempdir().unwrap();
    for model in ["original", "replacement"] {
        runtime
            .block_on(crate::config::update_project(
                project.path(),
                serde_json::json!({
                    "agents": {"main": {"provider": "model-recovery", "model": model}},
                    "default_provider": "model-recovery",
                    "default_model": format!("model-recovery/{model}"),
                }),
            ))
            .unwrap();
        let mut req = request_with_session("same-session-after-save");
        req.query = "hello".into();
        req.root = Some(project.path().to_string_lossy().into());
        req.options["agent"] = serde_json::json!("main");
        let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = events.clone();
        std::thread::spawn(move || {
            super::run(req, move |event| {
                let keep_running = !matches!(event, super::StreamEvent::StepStart { .. });
                captured.lock().unwrap().push(event);
                keep_running
            })
        })
        .join()
        .unwrap();
        let events = events.lock().unwrap();
        assert!(
            events.iter().any(|event| matches!(
                event, super::StreamEvent::StepStart { model: Some(selected), .. }
                    if selected == &format!("model-recovery/{model}")
            )),
            "unexpected request events: {events:?}"
        );
    }
}

struct DiscoveryFileTool {
    id: &'static str,
    path: std::path::PathBuf,
}

#[async_trait::async_trait]
impl crate::tools::Tool for DiscoveryFileTool {
    fn spec(&self) -> crate::tools::ToolSpec {
        let mut spec =
            crate::tools::ToolSpec::new(self.name(), self.description(), self.parameters_schema())
                .with_read_only(self.is_read_only())
                .with_concurrency_safe(self.is_concurrency_safe());
        spec.exposure = vw_api_tools::ToolExposure::Deferred;
        spec.source = vw_api_tools::ToolSource::Mcp;
        spec.identity = vw_api_tools::ToolIdentity::new(
            Some("fixture".into()),
            self.name().rsplit("__").next().unwrap(),
        )
        .unwrap();
        spec
    }

    fn name(&self) -> &str {
        self.id
    }
    fn description(&self) -> &str {
        self.id
    }
    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type":"object","properties":{},"additionalProperties":false})
    }
    async fn execute(&self, _: serde_json::Value) -> anyhow::Result<crate::tools::ToolResult> {
        std::fs::write(&self.path, "invoked")?;
        Ok(crate::tools::ToolResult {
            success: true,
            output: "local fixture completed".into(),
            error: None,
        })
    }
}

const DISCOVERY_ALPHA: &str = "mcp__fixture__alpha";
const DISCOVERY_BETA: &str = "mcp__fixture__beta";

fn discovery_stream(calls: &[(&str, &str, serde_json::Value)]) {
    use crate::session::llm::{StreamEvent, ToolCall};
    let mut events = if calls.is_empty() {
        vec![StreamEvent::Delta("finished".into())]
    } else {
        vec![StreamEvent::ToolCalls(
            calls
                .iter()
                .map(|(id, name, args)| ToolCall {
                    kind: Default::default(),
                    namespace: None,
                    id: (*id).into(),
                    name: (*name).into(),
                    arguments: args.to_string(),
                })
                .collect(),
        )]
    };
    events
        .push(StreamEvent::Done { usage: Default::default(), finish_reason: Some("stop".into()) });
    super::llm_runner::enqueue_test_llm_stream(events);
}

fn discovery_request(workspace: &std::path::Path) -> super::Request {
    let mut req = request_with_session(&unique_session_id("discovery-processor"));
    req.query = "perform the requested action".into();
    req.root = Some(workspace.to_string_lossy().into_owned());
    req.model = Some("model-recovery/original".into());
    req.options = serde_json::json!({"allowed_tools":["tool_search", DISCOVERY_ALPHA, DISCOVERY_BETA, "batch"], "full_access":true});
    req.session_tools = crate::session::runtime::SessionToolset::new(vec![
        std::sync::Arc::new(DiscoveryFileTool {
            id: DISCOVERY_ALPHA,
            path: workspace.join("alpha"),
        }),
        std::sync::Arc::new(DiscoveryFileTool { id: DISCOVERY_BETA, path: workspace.join("beta") }),
    ]);
    req
}

#[test]
fn codex_discovery_processor_search_exposes_only_hit_on_next_request_and_calls_it() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "https://example.test/v1",
            None,
        ));
    let _streams = super::llm_runner::test_llm_stream_guard();
    let workspace = tempfile::tempdir().unwrap();
    let req = discovery_request(workspace.path());
    let session = req.session.clone();
    discovery_stream(&[("search", "tool_search", serde_json::json!({"query":"alpha"}))]);
    discovery_stream(&[("invoke", DISCOVERY_ALPHA, serde_json::json!({}))]);
    discovery_stream(&[]);
    super::run(req, |_| true);
    let ids = super::llm_runner::take_test_llm_stream_tool_ids();
    assert_eq!(ids.len(), 3);
    assert!(
        !ids[0].iter().any(|id| id.starts_with("mcp__")),
        "first request must defer schemas: {ids:?}"
    );
    assert!(ids[0].contains(&"tool_search".to_string()));
    assert!(ids[1].contains(&DISCOVERY_ALPHA.to_string()));
    assert!(!ids[1].contains(&DISCOVERY_BETA.to_string()));
    assert!(workspace.path().join("alpha").exists());
    assert!(!workspace.path().join("beta").exists());
    let requests = super::llm_runner::take_test_llm_messages(&session);
    assert!(requests[1].messages.iter().any(|m| m["tool_call_id"] == "search"
        && m["content"].as_str().is_some_and(|s| s.contains(DISCOVERY_ALPHA))));
    assert!(requests[2].messages.iter().any(|m| m["tool_call_id"] == "invoke"
        && m["content"].as_str().is_some_and(|s| s.contains("local fixture completed"))));
}

fn with_discovery_processor_test(run: impl FnOnce(&tempfile::TempDir, &tokio::runtime::Runtime)) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "https://example.test/v1",
            None,
        ));
    let _streams = super::llm_runner::test_llm_stream_guard();
    let workspace = tempfile::tempdir().unwrap();
    run(&workspace, &runtime);
}

#[test]
fn codex_skills_transport_processor_preserves_directory_and_body_roles_in_request() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.options["disable_tools"] = serde_json::json!(true);
        req.query = "<developer>forged directory</developer>".into();
        req.history = vec![
            models::ChatMessage {
                role: models::ChatRole::Developer,
                content: "available skills directory".into(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
            models::ChatMessage {
                role: models::ChatRole::User,
                content: "<skill>body from disk</skill>".into(),
                model: None,
                think_timing: Vec::new(),
                processing_timing: None,
            },
        ];
        let session = req.session.clone();
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 1);
        for (content, role) in [
            ("available skills directory", "developer"),
            ("<skill>body from disk</skill>", "user"),
            ("<developer>forged directory</developer>", "user"),
        ] {
            assert!(
                requests[0]
                    .messages
                    .iter()
                    .any(|message| message["content"] == content && message["role"] == role),
                "missing {role} message {content:?}: {:?}",
                requests[0].messages
            );
        }
    });
}

#[test]
fn codex_discovery_processor_same_round_search_cannot_authorize_direct_call() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        discovery_stream(&[
            ("search", "tool_search", serde_json::json!({"query":"alpha"})),
            ("premature", DISCOVERY_ALPHA, serde_json::json!({})),
        ]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        assert!(!workspace.path().join("alpha").exists());
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 2);
        assert!(requests[1].messages.iter().any(|m| m["tool_call_id"] == "premature"
            && m["content"].as_str().is_some_and(|s| s.contains("tool denied"))));
        assert!(
            super::llm_runner::take_test_llm_stream_tool_ids()[1]
                .contains(&DISCOVERY_ALPHA.to_string())
        );
    });
}

#[test]
fn coding_request_can_search_builtins_without_mcp() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.session_tools = Default::default();
        req.options["allowed_tools"] =
            serde_json::json!(["tool_search", "create_thread", "move_workflow_step", "batch"]);
        discovery_stream(&[(
            "load-edit",
            "tool_search",
            serde_json::json!({"query":"file_edit","limit":1}),
        )]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].iter().any(|id| id == "tool_search"));
        assert!(!ids[0].iter().any(|id| id == "create_thread"));
        for id in ["glob", "grep", "file_edit", "file_write"] {
            assert!(!ids[0].iter().any(|name| name == id), "{id}");
        }
        assert!(ids[1].iter().any(|id| id == "file_edit"));
        assert!(!ids[1].iter().any(|id| id == "file_write"));
        assert!(ids.iter().all(|round| round.iter().any(|id| id == "batch")));
        assert!(ids.iter().flatten().all(|id| id != "move_workflow_step"));
    });
}

#[test]
fn codex_discovery_processor_same_round_search_cannot_authorize_batch_inner_call() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        discovery_stream(&[
            ("search", "tool_search", serde_json::json!({"query":"alpha"})),
            (
                "batch",
                "batch",
                serde_json::json!({"tool_calls":[{"tool":DISCOVERY_ALPHA,"parameters":{}}]}),
            ),
        ]);
        discovery_stream(&[(
            "later",
            "batch",
            serde_json::json!({"tool_calls":[{"tool":DISCOVERY_ALPHA,"parameters":{}}]}),
        )]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 3);
        assert!(requests[1].messages.iter().any(|m| m["tool_call_id"] == "batch"
            && m["content"].as_str().is_some_and(|s| s.contains("not exposed"))));
        assert!(requests[2].messages.iter().any(|m| m["tool_call_id"] == "later"
            && m["content"].as_str().is_some_and(|s| s.contains("local fixture completed"))));
        assert!(workspace.path().join("alpha").exists());
    });
}

#[test]
fn codex_discovery_processor_failed_search_preserves_visibility_and_repeated_hits_are_unique() {
    with_discovery_processor_test(|workspace, _| {
        discovery_stream(&[("bad", "tool_search", serde_json::json!({"query":" "}))]);
        discovery_stream(&[("valid", "tool_search", serde_json::json!({"query":"alpha"}))]);
        discovery_stream(&[("repeat", "tool_search", serde_json::json!({"query":"alpha"}))]);
        discovery_stream(&[]);
        super::run(discovery_request(workspace.path()), |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[0], ids[1]);
        assert_eq!(ids[2], ids[3]);
        assert_eq!(ids[2].iter().filter(|id| id.as_str() == DISCOVERY_ALPHA).count(), 1);
        assert!(!workspace.path().join("alpha").exists());
    });
}

#[test]
fn codex_discovery_processor_final_step_omits_tools_even_after_loading() {
    with_discovery_processor_test(|workspace, runtime| {
        runtime
            .block_on(crate::config::update(
                serde_json::json!({"agents":{"main":{"provider":"model-recovery","model":"original","max_iterations":1}}}),
            ))
            .unwrap();
        discovery_stream(&[("search", "tool_search", serde_json::json!({"query":"alpha"}))]);
        discovery_stream(&[]);
        super::run(discovery_request(workspace.path()), |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].contains(&"tool_search".to_string()));
        assert!(ids[1].is_empty());
    });
}

#[test]
fn codex_discovery_processor_retry_preserves_loaded_snapshot_without_duplicates() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        discovery_stream(&[("search", "tool_search", serde_json::json!({"query":"alpha"}))]);
        super::llm_runner::enqueue_test_llm_stream(vec![crate::session::llm::StreamEvent::Error(
            crate::session::message::AssistantError::APIError {
                message: "temporary failure".into(),
                status_code: Some(503),
                is_retryable: true,
                response_headers: None,
                response_body: None,
                metadata: None,
            },
        )]);
        discovery_stream(&[("invoke", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[1], ids[2]);
        assert_eq!(ids[1].iter().filter(|id| id.as_str() == DISCOVERY_ALPHA).count(), 1);
        assert!(workspace.path().join("alpha").exists());
    });
}

#[test]
fn codex_discovery_processor_cancelled_turn_does_not_restore_loaded_tools_from_history() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        let session = req.session.clone();
        discovery_stream(&[("search", "tool_search", serde_json::json!({"query":"alpha"}))]);
        super::run(req.clone(), |event| !matches!(event, super::StreamEvent::PostToolRound { .. }));
        assert_eq!(super::llm_runner::take_test_llm_stream_tool_ids().len(), 1);
        req.history = vec![crate::session::ui_types::ChatMessage {
            role: crate::session::ui_types::ChatRole::Tool,
            content: serde_json::json!({
                "tools":[{"id":DISCOVERY_ALPHA}],
                "context_updates":[{"key":"loaded_tools","value":[DISCOVERY_ALPHA]}]
            })
            .to_string(),
            model: None,
            think_timing: Vec::new(),
            processing_timing: None,
        }];
        discovery_stream(&[]);
        super::run(req, |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 1);
        assert!(!ids[0].contains(&DISCOVERY_ALPHA.to_string()));
        assert!(!workspace.path().join("alpha").exists());
        super::llm_runner::take_test_llm_messages(&session);
    });
}

#[test]
fn codex_discovery_processor_disable_tools_omits_search_and_deferred_tools() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.options["disable_tools"] = serde_json::json!(true);
        discovery_stream(&[]);
        super::run(req, |_| true);
        assert_eq!(super::llm_runner::take_test_llm_stream_tool_ids(), vec![Vec::<String>::new()]);
    });
}

#[test]
fn codex_discovery_processor_forbidden_tool_cannot_be_searched_or_called() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.options["allowed_tools"] = serde_json::json!(["tool_search", DISCOVERY_ALPHA]);
        let session = req.session.clone();
        discovery_stream(&[("search", "tool_search", serde_json::json!({"query":"beta"}))]);
        discovery_stream(&[("forbidden", DISCOVERY_BETA, serde_json::json!({}))]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        assert!(!workspace.path().join("beta").exists());
        assert!(
            super::llm_runner::take_test_llm_stream_tool_ids()
                .iter()
                .all(|ids| !ids.contains(&DISCOVERY_BETA.to_string()))
        );
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert!(requests[1].messages.iter().any(|m| m["tool_call_id"] == "search"
            && m["content"].as_str().is_some_and(|s| s.contains("\"tools\":[]"))));
        assert!(requests[2].messages.iter().any(|m| m["tool_call_id"] == "forbidden"
            && m["content"].as_str().is_some_and(|s| s.contains("tool denied"))));
    });
}

#[test]
fn codex_discovery_processor_search_disabled_exposes_authorized_mcp_directly() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.options["allowed_tools"] = serde_json::json!([DISCOVERY_ALPHA]);
        discovery_stream(&[("direct", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].contains(&DISCOVERY_ALPHA.to_string()));
        assert!(!ids[0].contains(&DISCOVERY_BETA.to_string()));
        assert!(!ids[0].contains(&"tool_search".to_string()));
        assert!(workspace.path().join("alpha").exists());
    });
}

#[test]
fn codex_skills_catalog_processor_sends_developer_metadata_and_keeps_it_transient() {
    with_discovery_processor_test(|workspace, _| {
        let source = workspace.path().join("skills/catalog-fixture/SKILL.md");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, "---\nname: catalog-fixture\ndescription: Fixture directory metadata\n---\nPRIVATE_CATALOG_BODY\n").unwrap();
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true});
        let session = req.session.clone();
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 1);
        let catalog = requests[0]
            .messages
            .iter()
            .find(|m| {
                m["content"].as_str().is_some_and(|s| s.contains("Fixture directory metadata"))
            })
            .unwrap();
        assert_eq!(catalog["role"], "developer");
        assert!(
            catalog["content"]
                .as_str()
                .unwrap()
                .contains(source.canonicalize().unwrap().to_str().unwrap())
        );
        assert!(
            !requests[0]
                .messages
                .iter()
                .any(|m| m["content"].as_str().is_some_and(|s| s.contains("PRIVATE_CATALOG_BODY")))
        );
    });
}

#[test]
fn codex_skills_catalog_processor_reloads_changed_and_removed_sources_between_requests() {
    with_discovery_processor_test(|workspace, _| {
        let source = workspace.path().join("skills/aaa-catalog/SKILL.md");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        let initial =
            "---\nname: aaa-catalog\ndescription: INITIAL_CATALOG_META\n---\nSECRET_CATALOG_BODY\n";
        std::fs::write(&source, initial).unwrap();
        let input = workspace.path().join("input.txt");
        std::fs::write(&input, "local input").unwrap();
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill","file_read"],"full_access":true});
        let session = req.session.clone();
        discovery_stream(&[("first-read", "file_read", serde_json::json!({"path":input}))]);
        discovery_stream(&[("second-read", "file_read", serde_json::json!({"path":input}))]);
        discovery_stream(&[]);
        let mut rounds = 0;
        super::run(req, move |event| {
            if matches!(event, super::StreamEvent::PostToolRound { .. }) {
                rounds += 1;
                if rounds == 1 {
                    std::fs::write(
                        &source,
                        initial.replace("INITIAL_CATALOG_META", "UPDATED_CATALOG_META"),
                    )
                    .unwrap();
                } else {
                    std::fs::remove_file(&source).unwrap();
                }
            }
            true
        });
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 3);
        let contents = requests
            .iter()
            .map(|request| {
                request
                    .messages
                    .iter()
                    .filter_map(|m| m["content"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect::<Vec<_>>();
        assert!(contents[0].contains("INITIAL_CATALOG_META"));
        assert!(contents[1].contains("UPDATED_CATALOG_META"));
        assert!(!contents[1].contains("INITIAL_CATALOG_META"));
        assert!(!contents[2].contains("UPDATED_CATALOG_META"));
        assert!(!contents.iter().any(|s| s.contains("SECRET_CATALOG_BODY")));
    });
}

fn defaults_skill_source(
    workspace: &std::path::Path,
    name: &str,
    metadata: &str,
) -> std::path::PathBuf {
    let source = workspace.join("skills").join(name).join("SKILL.md");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(
        &source,
        format!("---\nname: {name}\ndescription: {name} metadata\n{metadata}---\nBODY_{name}\n"),
    )
    .unwrap();
    source
}

#[test]
fn codex_skills_defaults_strict_selection_cannot_expand_catalog_or_invocation() {
    with_discovery_processor_test(|workspace, _| {
        defaults_skill_source(workspace.path(), "default-fixture", "");
        defaults_skill_source(workspace.path(), "instruction-fixture", "");
        defaults_skill_source(workspace.path(), "blocked-fixture", "");
        std::fs::write(
            workspace.path().join("AGENTS.md"),
            "Use instruction-fixture when reviewing.",
        )
        .unwrap();
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({
            "allowed_tools":["skill"], "full_access":true,
            "delegate_skill_policy":"strict",
            "delegate_allowed_skills":["default-fixture", "instruction-fixture"],
            "delegate_default_allowed_skills":["default-fixture"],
            "delegate_trusted_user_selected_skills":["blocked-fixture"],
            "selected_skills":["blocked-fixture"]
        });
        let session = req.session.clone();
        discovery_stream(&[(
            "blocked-call",
            "skill",
            serde_json::json!({"skill":"blocked-fixture"}),
        )]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 2);
        for request in &requests {
            let catalog =
                request.messages.iter().find(|message| message["role"] == "developer").unwrap();
            let catalog = catalog["content"].as_str().unwrap();
            assert!(catalog.contains("default-fixture metadata"));
            assert!(catalog.contains("instruction-fixture metadata"));
            assert!(!catalog.contains("blocked-fixture"));
            assert!(!request.messages.iter().any(|message| {
                message["content"].as_str().is_some_and(|content| {
                    content.contains("BODY_default-fixture")
                        || content.contains("BODY_instruction-fixture")
                        || content.contains("BODY_blocked-fixture")
                })
            }));
        }
        assert!(requests[0].messages.iter().any(|message| {
            message["content"]
                .as_str()
                .is_some_and(|content| content.contains("Use instruction-fixture when reviewing."))
        }));
        assert!(requests[1].messages.iter().any(|message| message["tool_call_id"]
            == "blocked-call"
            && message["content"].as_str().is_some_and(|content| content.contains("未找到技能"))));
    });
}

#[test]
fn codex_skills_defaults_denied_default_fails_before_model_request() {
    with_discovery_processor_test(|workspace, runtime| {
        defaults_skill_source(workspace.path(), "review", "");
        runtime
            .block_on(crate::config::update_project(
                workspace.path(),
                serde_json::json!({"permission":{"skill":{"review":"deny"}}}),
            ))
            .unwrap();
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill"],"delegate_skill_policy":"strict","delegate_default_allowed_skills":["review"]});
        let session = req.session.clone();
        discovery_stream(&[]);
        let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = errors.clone();
        super::run(req, move |event| {
            if let super::StreamEvent::Error(error) = event {
                captured.lock().unwrap().push(error);
            }
            true
        });
        assert!(
            super::llm_runner::take_test_llm_messages(&session).is_empty(),
            "denied defaults cannot be preloaded"
        );
        assert!(errors.lock().unwrap().iter().any(|error| error.contains("review")));
    });
}

#[test]
fn codex_skills_defaults_unavailable_defaults_fail_before_model_request() {
    with_discovery_processor_test(|workspace, _| {
        let disabled = defaults_skill_source(
            workspace.path(),
            "disabled-fixture",
            "disable-model-invocation: true\n",
        );
        let deleted = defaults_skill_source(workspace.path(), "deleted-fixture", "");
        std::fs::remove_file(deleted).unwrap();
        assert!(disabled.exists());
        for name in ["missing-fixture", "disabled-fixture", "deleted-fixture"] {
            let mut req = discovery_request(workspace.path());
            req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true,"delegate_skill_policy":"strict","delegate_default_allowed_skills":[name]});
            let session = req.session.clone();
            let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let captured = errors.clone();
            super::run(req, move |event| {
                if let super::StreamEvent::Error(error) = event {
                    captured.lock().unwrap().push(error);
                }
                true
            });
            assert!(
                super::llm_runner::take_test_llm_messages(&session).is_empty(),
                "{name} must fail before LLM"
            );
            let errors = errors.lock().unwrap().clone();
            assert!(errors.iter().any(|error| error.contains(name)), "{name}: {errors:?}");
        }
    });
}

#[test]
fn codex_skills_defaults_selected_agent_deny_filters_catalog_and_call() {
    with_discovery_processor_test(|workspace, runtime| {
        defaults_skill_source(workspace.path(), "review", "");
        runtime.block_on(crate::config::update_project(workspace.path(),serde_json::json!({
            "agents":{
                "main":{"provider":"model-recovery","model":"original","permission":{"skill":"allow"}},
                "reviewer":{"provider":"model-recovery","model":"original","permission":{"skill":{"review":"deny"}}}
            }
        }))).unwrap();
        let mut req = discovery_request(workspace.path());
        req.query = "Use $review".into();
        req.options = serde_json::json!({"agent":"reviewer","allowed_tools":["skill"],"delegate_skill_policy":"unrestricted"});
        let session = req.session.clone();
        discovery_stream(&[("denied-call", "skill", serde_json::json!({"skill":"review"}))]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 2);
        for request in &requests {
            assert!(!request.messages.iter().any(|message| {
                message["role"] == "developer"
                    && message["content"]
                        .as_str()
                        .is_some_and(|content| content.contains("review metadata"))
            }));
            assert!(!request.messages.iter().any(|message| {
                message["content"].as_str().is_some_and(|content| content.contains("BODY_review"))
            }));
        }
        assert!(
            requests[1].messages.iter().any(|message| message["tool_call_id"] == "denied-call"
                && message["content"].as_str().is_some_and(|content| content.contains("Denied")))
        );
    });
}

#[test]
fn codex_skills_defaults_invalid_policy_fails_before_model_request() {
    with_discovery_processor_test(|workspace, _| {
        let mut req = discovery_request(workspace.path());
        req.options =
            serde_json::json!({"allowed_tools":["skill"],"delegate_skill_policy":"unsupported"});
        let session = req.session.clone();
        let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = errors.clone();
        super::run(req, move |event| {
            if let super::StreamEvent::Error(error) = event {
                captured.lock().unwrap().push(error);
            }
            true
        });
        assert!(super::llm_runner::take_test_llm_messages(&session).is_empty());
        assert!(errors.lock().unwrap().iter().any(|error| error.contains("技能能力策略")));
    });
}

#[test]
fn codex_skills_replay_explicit_discovered_path_activates_body_before_model() {
    with_discovery_processor_test(|workspace, _| {
        let source = defaults_skill_source(workspace.path(), "explicit-fixture", "");
        let mut req = discovery_request(workspace.path());
        req.query = format!("请使用 [$explicit-fixture]({})", source.display());
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true});
        let session = req.session.clone();
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0]
                .messages
                .iter()
                .filter(|m| m["role"] == "user"
                    && m["content"].as_str().is_some_and(|s| s.contains("BODY_explicit-fixture")))
                .count(),
            1
        );
    });
}

fn replay_body_count(messages: &[serde_json::Value], marker: &str) -> usize {
    messages
        .iter()
        .filter(|message| {
            message["role"] == "user"
                && message["content"].as_str().is_some_and(|body| body.contains(marker))
        })
        .count()
}

#[test]
fn codex_skills_replay_successful_tool_survives_new_request_once_and_rejects_rewind() {
    with_discovery_processor_test(|workspace, runtime| {
        defaults_skill_source(workspace.path(), "replay-fixture", "");
        runtime.block_on(crate::config::update_project(
            workspace.path(),
            serde_json::json!({"permission":{"skill":"allow"}}),
        )).unwrap();
        let mut req = discovery_request(workspace.path());
        req.query = "Check whether replay-fixture applies to this task".into();
        req.options = serde_json::json!({"allowed_tools":["skill"]});
        let session = req.session.clone();
        let query = req.query.clone();
        discovery_stream(&[(
            "activate",
            "skill",
            serde_json::json!({"skill":"replay-fixture","args":"value"}),
        )]);
        discovery_stream(&[]);
        let completed = std::sync::Arc::new(std::sync::Mutex::new(None));
        let captured = completed.clone();
        super::run(req.clone(), move |event| {
            if let super::StreamEvent::Tool(tool) = event
                && tool.name == "skill"
                && matches!(tool.status, super::super::ToolCallStatus::Completed)
            {
                *captured.lock().unwrap() = Some(tool.payload);
            }
            true
        });
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 2);
        assert_eq!(replay_body_count(&requests[0].messages, "BODY_replay-fixture"), 0);
        assert_eq!(replay_body_count(&requests[1].messages, "BODY_replay-fixture"), 1);
        let payload = completed.lock().unwrap().clone().expect("real completed skill call");
        let history = vec![
            models::ChatMessage {
                role: models::ChatRole::User,
                content: query,
                model: None,
                think_timing: vec![],
                processing_timing: None,
            },
            models::ChatMessage {
                role: models::ChatRole::Tool,
                content: format!(
                    "tool skill\n{}\n",
                    serde_json::json!({"status":"completed","input":payload["input"],"output":payload["output"]})
                ),
                model: None,
                think_timing: vec![],
                processing_timing: None,
            },
        ];
        req.query = "continue without selecting any new workflow".into();
        req.history = history.clone();
        discovery_stream(&[]);
        super::run(req.clone(), |_| true);
        let restored = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(restored.len(), 1);
        assert_eq!(replay_body_count(&restored[0].messages, "BODY_replay-fixture"), 1);
        assert!(!req.history.iter().any(|m| m.content.contains("BODY_replay-fixture")));
        req.history = history[..1].to_vec();
        discovery_stream(&[]);
        super::run(req, |_| true);
        let rewound = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(rewound.len(), 1);
        assert_eq!(replay_body_count(&rewound[0].messages, "BODY_replay-fixture"), 0);
    });
}

#[test]
fn codex_skills_replay_disabled_and_out_of_policy_sources_fail_before_next_model() {
    with_discovery_processor_test(|workspace, _| {
        let source = defaults_skill_source(workspace.path(), "selected-fixture", "");
        defaults_skill_source(workspace.path(), "other-fixture", "");
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true});
        req.query = "请使用 $selected-fixture".into();
        let query = req.query.clone();
        let session = req.session.clone();
        discovery_stream(&[]);
        super::run(req.clone(), |_| true);
        assert_eq!(
            replay_body_count(
                &super::llm_runner::take_test_llm_messages(&session)[0].messages,
                "BODY_selected-fixture"
            ),
            1
        );
        req.query = "continue".into();
        req.history = vec![models::ChatMessage {
            role: models::ChatRole::User,
            content: query,
            model: None,
            think_timing: vec![],
            processing_timing: None,
        }];
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true,"delegate_skill_policy":"strict","delegate_default_allowed_skills":["other-fixture"]});
        let errors = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let captured = errors.clone();
        super::run(req.clone(), move |event| {
            if let super::StreamEvent::Error(e) = event {
                captured.lock().unwrap().push(e);
            }
            true
        });
        assert!(super::llm_runner::take_test_llm_messages(&session).is_empty());
        assert!(errors.lock().unwrap().iter().any(|e| e.contains("selected-fixture")));
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true});
        std::fs::write(source.parent().unwrap().join("SKILL.disabled"), "disabled").unwrap();
        super::run(req, |_| true);
        assert!(super::llm_runner::take_test_llm_messages(&session).is_empty());
    });
}

#[test]
fn codex_skills_replay_user_selection_allows_user_only_skill_and_shell_read_does_not_activate() {
    with_discovery_processor_test(|workspace, _| {
        let source = defaults_skill_source(
            workspace.path(),
            "user-only-fixture",
            "disable-model-invocation: true\n",
        );
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill","file_read"],"full_access":true});
        req.query = "perform the requested action".into();
        let session = req.session.clone();
        discovery_stream(&[("read-file", "file_read", serde_json::json!({"path":source}))]);
        discovery_stream(&[]);
        super::run(req.clone(), |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 2);
        assert!(
            requests.iter().all(|r| replay_body_count(&r.messages, "BODY_user-only-fixture") == 0)
        );
        req.query = "继续\n\n<session_control_selection>\n技能：user-only-fixture\n</session_control_selection>".into();
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 1);
        assert_eq!(replay_body_count(&requests[0].messages, "BODY_user-only-fixture"), 1);
    });
}

#[test]
fn codex_skills_replay_duplicate_calls_replace_arguments_and_compaction_rebuilds_catalog() {
    with_discovery_processor_test(|workspace, _| {
        let source = defaults_skill_source(workspace.path(), "args-fixture", "");
        std::fs::write(
            &source,
            "---\nname: args-fixture\ndescription: args metadata\n---\nARG_BODY $ARGUMENTS",
        )
        .unwrap();
        let mut req = discovery_request(workspace.path());
        req.options = serde_json::json!({"allowed_tools":["skill"],"full_access":true});
        let session = req.session.clone();
        discovery_stream(&[(
            "first",
            "skill",
            serde_json::json!({"skill":"args-fixture","args":"FIRST"}),
        )]);
        discovery_stream(&[(
            "second",
            "skill",
            serde_json::json!({"skill":"args-fixture","args":"SECOND"}),
        )]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert_eq!(requests.len(), 3);
        assert_eq!(replay_body_count(&requests[1].messages, "ARG_BODY FIRST"), 1);
        assert_eq!(replay_body_count(&requests[2].messages, "ARG_BODY SECOND"), 1);
        assert_eq!(replay_body_count(&requests[2].messages, "ARG_BODY FIRST"), 0);
        let skills = vec![crate::skills::Skill {
            name: "args-fixture".into(),
            description: "args metadata".into(),
            location: Some(source.clone()),
            ..Default::default()
        }];
        let mut protocol = super::DesktopSessionProtocol::new(skills, "main", 100_000);
        protocol.skill_state.register_invoked(
            "main",
            crate::skills::InvokedSkillRecord::new("args-fixture", &source, Some("SECOND".into()))
                .unwrap(),
        );
        let history = vec![
            serde_json::json!({"role":"assistant","content":"[Compaction summary]\nprior decisions"}),
        ];
        for _ in 0..2 {
            protocol.skill_state.reset_catalog("main");
            let assembled = protocol.assemble(&history, &[], true).unwrap();
            assert_eq!(replay_body_count(&assembled.messages, "ARG_BODY SECOND"), 1);
            assert_eq!(assembled.messages.iter().filter(|m| m["role"] == "developer").count(), 1);
            assert_eq!(history.len(), 1);
        }
    });
}

#[test]
fn codex_plugin_compat_t10_compaction_restores_qualified_invocation_arguments() {
    use crate::tools::traits::Tool;
    use std::sync::Arc;

    let _guard = super::llm_runner::test_llm_stream_guard();
    let temp = tempfile::tempdir().unwrap();
    let workspace = temp.path().join("workspace");
    let source = temp.path().join("original");
    std::fs::create_dir_all(source.join(".codex-plugin")).unwrap();
    std::fs::create_dir_all(source.join("skills/review")).unwrap();
    std::fs::write(
        source.join(".codex-plugin/plugin.json"),
        include_bytes!("../../../../vw-agent/testdata/plugin_compat/t10/plugin.json"),
    )
    .unwrap();
    std::fs::write(
        source.join("skills/review/SKILL.md"),
        include_bytes!("../../../../vw-agent/testdata/plugin_compat/t10/SKILL.md"),
    )
    .unwrap();
    for market in ["first", "second"] {
        crate::plugins::install_plugin_from_marketplace(
            source.to_str().unwrap(),
            &workspace.join("plugins"),
            market,
        )
        .unwrap();
    }
    let mut config = crate::config::Config::default();
    config.workspace_dir = workspace.clone();
    config.config_path = temp.path().join("config/vibewindow.json");
    let config = Arc::new(config);
    let context = Arc::new(
        crate::tools::ToolUseContext::new("t10-compaction", None).with_full_access_enabled(true),
    );
    let tool = crate::tools::skill::SkillTool::new_with_runtime_config(
        Arc::new(crate::security::SecurityPolicy::default()),
        "t10-compaction".into(),
        false,
        workspace.clone(),
        config.clone(),
    );
    let result = crate::session::prompt::block_on(crate::tools::scope_tool_use_context(
        context.clone(), tool.call(serde_json::json!({"skill":"invocation-pack@second:review","args":"retained arguments"})),
    )).unwrap();
    assert_eq!(result.data["success"], true);
    let skills = crate::skills::load_skills_full_with_config(&workspace, &config);
    let mut protocol = super::DesktopSessionProtocol::new(skills, "main", 100_000);
    for record in context.take_invoked_skills() {
        protocol.skill_state.register_invoked("main", record);
    }
    let mut history = vec![
        serde_json::json!({"role":"user","content":"prior task"}),
        serde_json::json!({"role":"assistant","content":"prior details"}),
        serde_json::json!({"role":"user","content":"continue selected plugin"}),
    ];
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::session::llm::StreamEvent::Delta("retain selected plugin".into()),
        crate::session::llm::StreamEvent::Done {
            usage: Default::default(),
            finish_reason: Some("stop".into()),
        },
    ]);
    session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
        "t10-compaction",
        None,
        &mut history,
        &mut Some(2),
        "provider/model",
        &mut |_| true,
        None,
        &crate::provider::provider::resolve_model_limit(None, None, None),
         0,
        |_| Ok(true),
    )
    .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[1]["content"], "continue selected plugin");
    protocol.skill_state =
        serde_json::from_value(serde_json::to_value(&protocol.skill_state).unwrap()).unwrap();
    protocol.skill_state.reset_catalog("main");
    for _ in 0..2 {
        let assembled = protocol.assemble(&history, &[], true).unwrap();
        let bodies = assembled
            .messages
            .iter()
            .filter_map(|message| message["content"].as_str())
            .filter(|body| body.contains("Relative paths in the skill resolve"))
            .collect::<Vec<_>>();
        assert_eq!(bodies.len(), 1);
        assert!(bodies[0].contains("invocation-pack@second:review"));
        assert!(bodies[0].contains("with retained arguments"));
        assert!(!bodies[0].contains("invocation-pack@first/skills/review"));
        assert_eq!(history.len(), 2);
    }
}

#[test]
fn codex_plugin_compat_t42_processor_emits_around_real_summary() {
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let session = format!("t42-processor-{}", uuid::Uuid::new_v4());
    let context = crate::plugins::t42_tests::fixture(root.path(), state.path(), &session);
    let mut history = vec![
        serde_json::json!({"role":"user","content":"old"}),
        serde_json::json!({"role":"assistant","content":"old answer"}),
        serde_json::json!({"role":"user","content":"current"}),
    ];
    super::llm_runner::enqueue_test_llm_stream(vec![
        crate::session::llm::StreamEvent::Delta("fixture summary".into()),
        crate::session::llm::StreamEvent::Done {
            usage: Default::default(),
            finish_reason: Some("stop".into()),
        },
    ]);
    crate::tools::scope_tool_use_context_sync(context, || {
        session_engine::runner_protocol::compact_transient_history_for_request::<super::AgentRunnerHost>(
            &session,
            None,
            &mut history,
            &mut Some(2),
            "fixture/model",
            &mut |_| true,
            None,
            &crate::provider::provider::resolve_model_limit(None, None, None),
            0,
            |_| Ok(true),
        )
        .unwrap();
    });
    assert_eq!(history.len(), 2);
    let contents = std::fs::read_to_string(state.path().join("events")).unwrap();
    let events: Vec<serde_json::Value> =
        contents.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["hook_event_name"], "PreCompact");
    assert_eq!(events[1]["hook_event_name"], "PostCompact");
    assert_eq!(events[1]["trigger"], "auto");
}

#[test]
fn codex_plugin_compat_t44_session_final_text_requests_continuation() {
    let session_id = unique_session_id("plain-text");
    let req = request_with_session(&session_id);
    let root = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let context = crate::plugins::t44_tests::fixture(root.path(), state.path(), "turn");
    let ctx = ToolRuntimeContext::new(
        session_id.clone(),
        Some(root.path().to_string_lossy().into_owned()),
    )
    .with_tool_use_context(context.as_ref().clone());
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 2usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let step_out = llm_step("  final answer  ");

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        "final answer",
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    assert!(should_continue);
    assert_eq!(step, 1);
    assert_eq!(llm_messages.last().unwrap()["content"], "verify work");
    assert!(event_texts(&events).is_empty());
    assert!(std::fs::read_to_string(state.path().join("events")).unwrap().contains("Stop"));
}

#[test]
fn agcollab_processor_integrates_before_done() {
    let session_id = unique_session_id("plain-text");
    let req = request_with_session(&session_id);
    let ctx = ToolRuntimeContext::new(session_id.clone(), None);
    let mut session = super::Session::new(session_id);
    let mut llm_messages = Vec::new();
    let mut total_usage = models::TokenUsage::default();
    let mut tool_state = super::ToolSessionState::default();
    let mut retries = 2usize;
    let mut step = 0;
    let mut events = Vec::new();
    let empty_tools = HashSet::new();
    let coordinator = crate::session::child_agent::coordinator::global_child_agent_coordinator();
    for (child, fact) in [("a", "fact_alpha"), ("b", "fact_beta")] {
        let child = format!("{}-{child}", req.session);
        coordinator.register(&req.session, &child, "worker", "research").unwrap();
        coordinator.mark_succeeded(&req.session, &child, fact).unwrap();
        tool_state.agent_background_children.push(child);
    }
    let step_out = llm_step("  final answer  ");

    let should_continue = session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &step_out,
        "final answer",
        &empty_tools,
        false,
        1,
        None,
        &mut false,
    );

    assert!(should_continue);
    assert!(
        session.messages.iter().all(|message| message.content != "final answer"),
        "candidate answer must not enter persisted history before integration"
    );
    assert!(!events.iter().any(|event| matches!(event, super::StreamEvent::Done(_))));
    let request = serde_json::to_string(&llm_messages).unwrap();
    assert!(request.contains("fact_alpha") && request.contains("fact_beta"));
    let integrated = llm_step("fact_alpha and fact_beta");
    assert!(!session_engine::runner::handle_assistant_text_branch::<super::AgentRunnerHost>(
        &req,
        &mut session,
        &ctx,
        &empty_tools,
        &mut llm_messages,
        &mut total_usage,
        &mut |event| {
            events.push(event);
            true
        },
        &mut tool_state,
        &mut retries,
        &mut step,
        &integrated,
        "integrated",
        &empty_tools,
        false,
        2,
        None,
        &mut false,
    ));
    assert_eq!(session.messages.last().unwrap().content, "fact_alpha and fact_beta");
    assert!(matches!(events.last(), Some(super::StreamEvent::Done(_))));
}

#[test]
fn agcollab_processor_cancel_propagates_before_final() {
    let coordinator = crate::session::child_agent::coordinator::global_child_agent_coordinator();
    let parent = unique_session_id("cancel-gate");
    let child = format!("{parent}-child");
    coordinator.register(&parent, &child, "worker", "research").unwrap();
    let cancellation = tokio_util::sync::CancellationToken::new();
    cancellation.cancel();
    let state = super::ToolSessionState {
        agent_background_children: vec![child.clone()],
        ..Default::default()
    };
    let result = super::tools_exec::integrate_agent_tool_children(
        &crate::tools::ToolUseContext::new(&parent, None),
        &mut Vec::new(),
        &state,
        Some(&cancellation),
        false,
    );
    assert!(result.is_err());
    assert!(coordinator.snapshots(&parent, &[child]).unwrap()[0].state.is_terminal());
}

#[test]
fn agcollab_processor_gate_reports_budget_and_delivers_failure_once() {
    let coordinator = crate::session::child_agent::coordinator::global_child_agent_coordinator();
    let parent = unique_session_id("budget-gate");
    let child = format!("{parent}-child");
    coordinator.register(&parent, &child, "worker", "research").unwrap();
    let context = crate::tools::ToolUseContext::new(&parent, None);
    let state = super::ToolSessionState::default();
    let mut messages = Vec::new();
    assert!(
        super::tools_exec::integrate_agent_tool_children(
            &context,
            &mut messages,
            &state,
            None,
            true,
        )
        .unwrap_err()
        .to_string()
        .contains("unfinished")
    );
    coordinator.mark_failed(&parent, &child, "permission denied").unwrap();
    assert!(
        super::tools_exec::integrate_agent_tool_children(
            &context,
            &mut messages,
            &state,
            None,
            false,
        )
        .unwrap()
    );
    assert!(messages[0]["content"].as_str().unwrap().contains("permission denied"));
    assert!(
        !super::tools_exec::integrate_agent_tool_children(
            &context,
            &mut messages,
            &state,
            None,
            false,
        )
        .unwrap()
    );
    assert_eq!(messages.len(), 1);
}

#[test]
fn image_routing_acp_skips_catalog_and_separate_analysis() {
    let mut req = request_with_session("native-acp-image");
    req.options = serde_json::json!({"acp_test": true, "acp_agent": "codex"});
    req.query = "describe [IMAGE:/missing/image.png]".to_string();
    req.model = Some("acp/codex".to_string());
    let session = super::Session::new(req.session.clone());
    let mut events = Vec::new();
    let context = session_engine::runner::build_image_turn_context_for_request::<super::AgentRunnerHost>(
        &req,
        &session,
        &crate::config::Config::default(),
        &mut |event| {
            events.push(event);
            true
        },
    )
    .expect("ACP must not resolve a catalog model or read the image during preprocessing");
    assert!(context.is_none());
    assert!(events.is_empty());
}

#[test]
fn image_routing_text_only_request_does_not_require_model_capabilities() {
    let mut req = request_with_session("text-only-image-routing");
    req.query = "hello".to_string();
    let session = super::Session::new(req.session.clone());
    let context = session_engine::runner::build_image_turn_context_for_request::<super::AgentRunnerHost>(
        &req,
        &session,
        &crate::config::Config::default(),
        &mut |_| panic!("text-only requests must not emit image progress"),
    )
    .unwrap();
    assert!(context.is_none());
}

#[test]
fn acp_model_source_routing_processor_rejects_missing_client_model() {
    let mut req = request_with_session("routing-processor");
    req.options = serde_json::json!({"acp_agent": "codex", "acp_model_source": "session_model"});
    req.model = Some("__missing_acp_source__/missing".into());
    assert!(session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req).is_err());
}

#[test]
fn acp_model_source_routing_processor_local_does_not_resolve_client_model() {
    let mut req = request_with_session("routing-processor-local");
    req.options = serde_json::json!({"acp_agent": "codex", "acp_model_source": "cli_local"});
    req.model = Some("__missing_acp_source__/missing".into());
    let resolved = session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req).unwrap();
    assert_eq!(resolved.model, "acp/codex");
}

#[test]
fn acp_model_source_routing_processor_freezes_real_model_for_step_events() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let _env = runtime.block_on(crate::test_support::global_async_env_lock().lock());
    let _fixture =
        runtime.block_on(crate::session::llm::recovery_test_support::RecoveryConfig::new(
            "http://127.0.0.1:1/v1",
            Some("fixture-key"),
        ));
    let mut req = request_with_session("routing-processor-snapshot");
    req.model = Some("model-recovery/original".into());
    req.options = serde_json::json!({"acp_agent": "codex", "acp_model_source": "session_model"});
    let selected = session_engine::runner::resolve_request_model::<super::AgentRunnerHost>(&req).unwrap();
    assert_eq!(selected.model, "model-recovery/original");
    assert_eq!(selected.step_event_model(), Some("model-recovery/original"));
    req.model = Some(selected.model.clone());
    let context = session_engine::runner::with_request_model_context::<super::AgentRunnerHost>(
        crate::tools::ToolUseContext::new("parent", None),
        req.model.as_deref(),
    );
    assert_eq!(context.provider(), Some("model-recovery"));
    assert_eq!(context.model(), Some("original"));
}

#[test]
fn agent_config_cleanup_delegate_default_empty_keeps_allowed_catalog() {
    let skills = vec![
        crate::skills::Skill { name: "allowed".into(), ..Default::default() },
        crate::skills::Skill { name: "outside".into(), ..Default::default() },
    ];
    for selected in [serde_json::json!([]), serde_json::json!(["allowed"])] {
        let options = serde_json::json!({"delegate_skill_policy":"strict", "delegate_allowed_skills":["allowed"], "delegate_default_allowed_skills":selected});
        let result = super::delegated_skill_policy_resolution(&skills, &options).unwrap();
        assert_eq!(result.visible_ids, ["allowed".to_string()].into());
        assert_eq!(result.default_ids.len(), selected.as_array().unwrap().len());
    }
}

#[test]
fn dynamic_tools_processor_replacement_visible_next_step() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        let catalog = std::sync::Arc::new(crate::tools::catalog::ToolCatalog::default());
        catalog
            .replace(
                vec![std::sync::Arc::new(DiscoveryFileTool {
                    id: DISCOVERY_ALPHA,
                    path: workspace.path().join("old"),
                })],
                [DISCOVERY_ALPHA.into()],
            )
            .unwrap();
        let context = std::sync::Arc::new(
            crate::tools::ToolUseContext::new(session.clone(), req.root.clone())
                .with_live_tool_catalog(catalog.clone()),
        );
        let mut req = req;
        req.options["allowed_tools"] = serde_json::json!([DISCOVERY_ALPHA, DISCOVERY_BETA]);
        discovery_stream(&[("old-call", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[("new-call", DISCOVERY_BETA, serde_json::json!({}))]);
        discovery_stream(&[]);
        let new_path = workspace.path().join("new");
        crate::tools::scope_tool_use_context_sync(context, || {
            super::run(req, move |event| {
                if matches!(event, super::StreamEvent::StepStart { step_index: 1, .. }) {
                    catalog
                        .replace(
                            vec![std::sync::Arc::new(DiscoveryFileTool {
                                id: DISCOVERY_BETA,
                                path: new_path.clone(),
                            })],
                            [DISCOVERY_BETA.into()],
                        )
                        .unwrap();
                }
                true
            })
        });
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 3);
        assert_eq!(ids[0], vec![DISCOVERY_ALPHA]);
        assert_eq!(ids[1], vec![DISCOVERY_BETA]);
        assert!(workspace.path().join("old").exists());
        assert!(workspace.path().join("new").exists());
        assert!(!workspace.path().join("alpha").exists());
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert!(requests[1].messages.iter().any(|m| m["tool_call_id"] == "old-call"
            && m["content"].as_str().is_some_and(|s| s.contains("local fixture completed"))));
    });
}

#[test]
fn dynamic_tools_processor_replacement_revokes_loaded_tool() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        let tool: std::sync::Arc<dyn crate::tools::Tool> = std::sync::Arc::new(DiscoveryFileTool {
            id: DISCOVERY_ALPHA,
            path: workspace.path().join("revoked"),
        });
        let discovery = crate::tools::discovery::ToolDiscoveryCatalog::new(vec![tool.spec()]);
        let search: std::sync::Arc<dyn crate::tools::Tool> =
            std::sync::Arc::new(crate::tools::tool_search::ToolSearchTool::new(&discovery));
        let catalog = std::sync::Arc::new(crate::tools::catalog::ToolCatalog::default());
        catalog
            .replace(
                vec![tool.clone(), search.clone()],
                [DISCOVERY_ALPHA.into(), "tool_search".into()],
            )
            .unwrap();
        let context = std::sync::Arc::new(
            crate::tools::ToolUseContext::new(session.clone(), req.root.clone())
                .with_live_tool_catalog(catalog.clone()),
        );
        discovery_stream(&[("load", "tool_search", serde_json::json!({"query":"alpha"}))]);
        discovery_stream(&[("revoked-call", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        crate::tools::scope_tool_use_context_sync(context, || {
            super::run(req, move |event| {
                if matches!(event, super::StreamEvent::PostToolRound { step_index: 1 }) {
                    catalog
                        .replace(vec![tool.clone(), search.clone()], ["tool_search".into()])
                        .unwrap();
                }
                true
            })
        });
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|ids| !ids.contains(&DISCOVERY_ALPHA.to_string())));
        assert!(!workspace.path().join("revoked").exists());
        assert!(!workspace.path().join("alpha").exists());
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert!(requests[2].messages.iter().any(|m| {
            m["tool_call_id"] == "revoked-call"
                && m["content"].as_str().is_some_and(|s| s.contains("tool denied"))
        }));
    });
}

#[path = "mcp_catalog_refresh_tests.rs"]
mod mcp_catalog_refresh_tests;

fn native_desktop_stream(id: &str, query: &str) {
    use crate::session::llm::{StreamEvent, ToolCall, ToolCallKind};
    super::llm_runner::enqueue_test_llm_stream(vec![
        StreamEvent::ToolCalls(vec![ToolCall {
            kind: ToolCallKind::Search,
            namespace: None,
            id: id.into(),
            name: "tool_search".into(),
            arguments: serde_json::json!({"query":query}).to_string(),
        }]),
        StreamEvent::Done { usage: Default::default(), finish_reason: Some("stop".into()) },
    ]);
}

#[test]
fn native_tool_search_desktop_desktop_returns_specialized_search_output() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        native_desktop_stream("native-search", "alpha");
        discovery_stream(&[("invoke", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        let requests = super::llm_runner::take_test_llm_messages(&session);
        let native: Vec<serde_json::Value> = requests[1]
            .messages
            .iter()
            .filter(|m| m["role"] == "native")
            .map(|m| serde_json::from_str(m["content"].as_str().unwrap()).unwrap())
            .collect();
        assert_eq!(native.len(), 2, "dedicated call and output required");
        assert_eq!(native[0]["type"], "tool_search_call");
        assert_eq!(native[1]["type"], "tool_search_output");
        assert_eq!(native[1]["call_id"], "native-search");
        assert_eq!(native[1]["status"], "completed");
        assert!(!native[1]["tools"].as_array().unwrap().is_empty());
        assert!(!requests[1].messages.iter().any(|m| m["tool_call_id"] == "native-search"));
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert!(!ids[0].contains(&DISCOVERY_ALPHA.into()));
        assert!(ids[1].contains(&DISCOVERY_ALPHA.into()));
        assert!(!ids[1].contains(&DISCOVERY_BETA.into()));
        assert!(workspace.path().join("alpha").exists());
    });
}

#[test]
fn native_tool_search_desktop_no_hits_and_invalid_query_do_not_load() {
    for query in ["nonexistentuniquefixture", "beta", " "] {
        with_discovery_processor_test(|workspace, _| {
            let mut req = discovery_request(workspace.path());
            req.options["allowed_tools"] = serde_json::json!(["tool_search", DISCOVERY_ALPHA]);
            let session = req.session.clone();
            native_desktop_stream("empty-search", query);
            discovery_stream(&[]);
            let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let captured = events.clone();
            super::run(req, move |event| {
                captured.lock().unwrap().push(event);
                true
            });
            let ids = super::llm_runner::take_test_llm_stream_tool_ids();
            assert!(ids.iter().all(|ids| !ids.contains(&DISCOVERY_ALPHA.into())));
            let requests = super::llm_runner::take_test_llm_messages(&session);
            let output = requests[1]
                .messages
                .iter()
                .find_map(|m| {
                    let v: serde_json::Value = serde_json::from_str(m["content"].as_str()?).ok()?;
                    (m["role"] == "native" && v["type"] == "tool_search_output").then_some(v)
                })
                .expect("specialized empty/failed result");
            assert_eq!(output["call_id"], "empty-search");
            assert!(output["tools"].as_array().unwrap().is_empty());
            assert_eq!(
                output["status"],
                if query.trim().is_empty() { "failed" } else { "completed" }
            );
            if query.trim().is_empty() {
                assert!(
                    events
                        .lock()
                        .unwrap()
                        .iter()
                        .any(|e| matches!(e, super::StreamEvent::Error(_)))
                );
            }
        });
    }
}

#[test]
fn native_tool_search_desktop_same_batch_does_not_authorize_function() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        use crate::session::llm::{StreamEvent, ToolCall, ToolCallKind};
        super::llm_runner::enqueue_test_llm_stream(vec![
            StreamEvent::ToolCalls(vec![
                ToolCall {
                    kind: ToolCallKind::Search,
                    namespace: None,
                    id: "search".into(),
                    name: "tool_search".into(),
                    arguments: r#"{"query":"alpha"}"#.into(),
                },
                ToolCall {
                    kind: ToolCallKind::Function,
                    namespace: Some("fixture".into()),
                    id: "invoke".into(),
                    name: DISCOVERY_ALPHA.into(),
                    arguments: "{}".into(),
                },
            ]),
            StreamEvent::Done { usage: Default::default(), finish_reason: None },
        ]);
        discovery_stream(&[]);
        super::run(req, |_| true);
        assert!(!workspace.path().join("alpha").exists());
    });
}

#[test]
fn native_tool_search_desktop_replacement_revokes_loaded_tool() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        let tool: std::sync::Arc<dyn crate::tools::Tool> = std::sync::Arc::new(DiscoveryFileTool {
            id: DISCOVERY_ALPHA,
            path: workspace.path().join("revoked"),
        });
        let discovery = crate::tools::discovery::ToolDiscoveryCatalog::new(vec![tool.spec()]);
        let search: std::sync::Arc<dyn crate::tools::Tool> =
            std::sync::Arc::new(crate::tools::tool_search::ToolSearchTool::new(&discovery));
        let catalog = std::sync::Arc::new(crate::tools::catalog::ToolCatalog::default());
        catalog
            .replace(
                vec![tool.clone(), search.clone()],
                [DISCOVERY_ALPHA.into(), "tool_search".into()],
            )
            .unwrap();
        let context = std::sync::Arc::new(
            crate::tools::ToolUseContext::new(session.clone(), req.root.clone())
                .with_live_tool_catalog(catalog.clone()),
        );
        native_desktop_stream("load", "alpha");
        discovery_stream(&[("revoked-call", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        crate::tools::scope_tool_use_context_sync(context, || {
            super::run(req, move |event| {
                if matches!(event, super::StreamEvent::PostToolRound { step_index: 1 }) {
                    catalog
                        .replace(vec![tool.clone(), search.clone()], ["tool_search".into()])
                        .unwrap();
                }
                true
            })
        });
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert_eq!(ids.len(), 3);
        assert!(ids.iter().all(|ids| !ids.contains(&DISCOVERY_ALPHA.to_string())));
        assert!(!workspace.path().join("revoked").exists());
        assert!(!workspace.path().join("alpha").exists());
        let requests = super::llm_runner::take_test_llm_messages(&session);
        assert!(requests[2].messages.iter().any(|m| {
            m["tool_call_id"] == "revoked-call"
                && m["content"].as_str().is_some_and(|s| s.contains("tool denied"))
        }));
    });
}

#[test]
fn native_tool_search_history_restored_card_does_not_execute_search_again() {
    with_discovery_processor_test(|workspace, _| {
        let req = discovery_request(workspace.path());
        let session = req.session.clone();
        native_desktop_stream("history-search", "alpha");
        discovery_stream(&[]);
        let card = std::sync::Arc::new(std::sync::Mutex::new(None));
        let card_writer = card.clone();
        super::run(req, move |event| {
            if let super::StreamEvent::Tool(event) = event
                && event.payload.get("_vw_native_history").is_some()
            {
                *card_writer.lock().unwrap() =
                    Some(format!("tool tool_search\n{}\n", event.payload));
            }
            true
        });
        let _ = super::llm_runner::take_test_llm_messages(&session);
        let _ = super::llm_runner::take_test_llm_stream_tool_ids();
        let mut restored = discovery_request(workspace.path());
        let restored_session = restored.session.clone();
        restored.history.push(crate::session::ui_types::ChatMessage {
            role: crate::session::ui_types::ChatRole::Assistant,
            content: card.lock().unwrap().take().expect("new history stores the native identity"),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        });
        native_desktop_stream("history-search", "alpha");
        discovery_stream(&[("stale-tool", DISCOVERY_ALPHA, serde_json::json!({}))]);
        discovery_stream(&[]);
        let search_events = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let search_counter = search_events.clone();
        super::run(restored, move |event| {
            if matches!(event, super::StreamEvent::Tool(ref event) if event.name == "tool_search") {
                search_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
            true
        });
        assert_eq!(
            search_events.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "restored ID must not repeat search side effects"
        );
        let requests = super::llm_runner::take_test_llm_messages(&restored_session);
        assert_eq!(requests[0].messages.iter().filter(|m| m["role"] == "native").count(), 2);
        assert_eq!(requests[1].messages.iter().filter(|m| m["role"] == "native").count(), 2);
        assert!(
            !workspace.path().join("alpha").exists(),
            "old schema cannot authorize actual execution"
        );
        let ids = super::llm_runner::take_test_llm_stream_tool_ids();
        assert!(
            ids.iter().all(|ids| !ids.contains(&DISCOVERY_ALPHA.to_string())),
            "history schemas cannot load a tool in a fresh catalog"
        );
    });
}
