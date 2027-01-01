use super::*;
use models::{Action, NativeAction};
use vw_api_acp_model::{acp_model_source::AcpModelSource::CliLocal, native_options::*};

#[test]
fn acp_native_25_draft_requires_confirmed_choice_and_preserves_it_for_regeneration() {
    let mut ai = AiState {
        directory: Some(AiDirectory {
            agents: vec![],
            selected: AiAgent { id: "writer".into(), label: "Writer".into() },
            default_model: None,
            acp_backend: Some("codex".into()),
            acp_sources: Some(vec![AcpModelSourceCapability::Supported { source: CliLocal }]),
            models: None,
        }),
        ..Default::default()
    };
    let context = ai.directory.as_ref().unwrap().model_context();
    let mut catalog = AcpNativeCatalog {
        backend: "codex".into(),
        options: vec![AcpNativeOption {
            address: AcpNativeAddress::Model,
            category: Some("model".into()),
            name: "Model".into(),
            description: None,
            kind: AcpNativeKind::Select(
                ["default", "A/起草"]
                    .into_iter()
                    .map(|id| AcpNativeChoice {
                        unavailable: false,
                        id: id.into(),
                        name: id.into(),
                        description: None,
                        group: None,
                    })
                    .collect(),
            ),
            current: Some(AcpNativeValue::Select("default".into())),
            state: AcpNativeState::Confirmed,
            read_only: None,
        }],
    };
    for action in [Action::Source(CliLocal), Action::Open] {
        let _ = ai.model.update::<()>(context, MODEL_PICKER_ID, action);
    }
    let load = ai.model.take_native_request().unwrap();
    assert!(
        ai.model
            .apply_native_response(load.generation, AcpNativeResponse::Catalog(catalog.clone()))
    );
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Model,
        value: AcpNativeValue::Select("A/起草".into()),
    };
    let _ = ai.model.update::<()>(
        context,
        MODEL_PICKER_ID,
        Action::Native(NativeAction::Select(entry.clone())),
    );
    let pending = ai.model.take_native_request().unwrap();
    ai.model.open = false;
    assert!(ai.draft_request("title", "").is_none());
    catalog.options[0].current = Some(entry.value.clone());
    assert!(
        ai.model.apply_native_response(pending.generation, AcpNativeResponse::Catalog(catalog))
    );
    let request = ai.draft_request("title", "").unwrap();
    assert_eq!(request.model_source, CliLocal);
    assert!(request.model.is_none() && request.reasoning_effort.is_none());
    assert_eq!(request.acp_native_selection.unwrap().values, [entry]);
    ai.preview = Some(
        AgentSchedulerTaskCreationDraft {
            title: "title".into(),
            description: "body".into(),
            subtask_phase: None,
            children: vec![],
        }
        .into(),
    );
    assert!(ai.draft_request("title", "").is_none());
    ai.preview = None;
    assert_eq!(
        ai.draft_request("again", "").unwrap().acp_native_selection,
        pending.acp_native_selection
    );
}
