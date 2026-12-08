use desktop_chat_input::input_panel::execution_model_picker::Action;
use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};
use desktop_task_board::creation::{AiAgent, AiDirectory, AiPreview, AiState, MODEL_PICKER_ID};
use desktop_task_board::detail::reply::{Reference, ReferenceKind, ReferencePicker};
use iced::widget::text_editor;
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
use vw_api_agent_scheduler::AgentSchedulerTaskCreationDraft;

#[test]
fn task_board_ai_create_revalidates_acp_source_and_model_against_project_catalog() {
    let agent = AiAgent { id: "codex-profile".into(), label: "Codex".into() };
    let directory = AiDirectory {
        agents: vec![agent.clone()],
        selected: agent,
        default_model: None,
        acp_backend: Some("codex".into()),
        acp_sources: Some(vec![
            AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
            AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel },
        ]),
        models: Some(vec![ProviderModelsSummary {
            id: "test".into(),
            name: "Test provider".into(),
            models: vec![ModelSummary {
                id: "model".into(),
                name: "Test model".into(),
                enabled: true,
                toolcall: true,
                attachment: false,
                context_limit: 1024,
                detail: serde_json::json!({}),
            }],
        }]),
    };
    let mut ai = AiState { directory: Some(directory), use_plan_skill: true, ..Default::default() };
    let context = ai.directory.as_ref().unwrap().model_context();
    ai.model.reconcile(context);
    assert!(ai.draft_request("", "Test instructions").is_none());
    let _ = ai.model.update::<()>(
        context,
        MODEL_PICKER_ID,
        Action::Model { provider_id: "test".into(), model: "model".into() },
    );
    ai.references.catalog.items.push(Reference {
        id: "review".into(),
        label: "Review".into(),
        description: String::new(),
        kind: ReferenceKind::Skill,
    });
    ai.references.set_picker(Some(ReferencePicker::Direct(ReferenceKind::Skill)));
    ai.references.toggle(ReferenceKind::Skill, "review".into());
    ai.references.toggle(ReferenceKind::Skill, "unavailable".into());
    assert!(ai.draft_request("Draft title", "Test instructions").is_none());
    ai.references.set_picker(None);
    let relay = ai.draft_request("Draft title", "Test instructions").unwrap();
    assert_eq!(relay.model_source, AcpModelSource::SessionModel);
    assert_eq!(relay.model.as_deref(), Some("test/model"));
    assert_eq!(relay.text, "Draft title\n\nTest instructions");
    assert!(relay.use_plan_skill);
    assert_eq!(relay.references.skill_ids, ["review"]);

    ai.directory.as_mut().unwrap().models = Some(vec![]);
    ai.model.reconcile(ai.directory.as_ref().unwrap().model_context());
    assert!(ai.draft_request("Draft title", "Test instructions").is_none());
}

#[test]
fn task_board_ai_create_requires_every_preview_node_to_be_nonempty() {
    fn node(
        title: &str,
        description: &str,
        phase: Option<u16>,
        children: Vec<AgentSchedulerTaskCreationDraft>,
    ) -> AgentSchedulerTaskCreationDraft {
        AgentSchedulerTaskCreationDraft {
            title: title.into(),
            description: description.into(),
            subtask_phase: phase,
            children,
        }
    }

    let mut preview = AiPreview::from(node(
        " Root ",
        " Overview ",
        None,
        vec![node(
            "Child",
            "Instructions",
            Some(1),
            vec![node("Grandchild", "   ", Some(2), vec![])],
        )],
    ));
    assert!(!preview.can_confirm());
    assert!(preview.node_mut(&[0, 1]).is_none());
    let grandchild = preview.node_mut(&[0, 0]).unwrap();
    grandchild.title = " Fixed title ".into();
    grandchild.description = text_editor::Content::with_text(" Revised instructions ");
    assert!(preview.can_confirm());
    let edited = preview.edited();
    assert_eq!(edited.title, "Root");
    assert_eq!(edited.description, "Overview");
    assert_eq!(
        edited.children[0].children[0],
        node("Fixed title", "Revised instructions", Some(2), vec![])
    );
}
