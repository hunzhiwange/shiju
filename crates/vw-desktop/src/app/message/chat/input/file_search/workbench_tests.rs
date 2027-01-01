use super::*;
use session_ui_types::CollaborationDraft;
use vw_api_acp_model::native_options::{
    AcpNativeAddress, AcpNativeEntry, AcpNativeSelection, AcpNativeValue,
};

fn profile(runtime: Runtime) -> Candidate {
    Candidate {
        key: "acp-codex".into(),
        label: "Codex CLI".into(),
        target: WorkbenchTarget { project: "project".into(), directory: "/repo".into(), runtime },
    }
}

#[test]
fn workbench_revalidation_keeps_options_and_rejects_changed_bindings() {
    let current = [
        profile(Runtime::ClientAcp { backend: "codex".into(), model: None }),
        profile(Runtime::NativeAcp { backend: "codex".into(), selection: None }),
        profile(Runtime::Tui),
    ];
    let mut draft = CollaborationDraft::default();
    let selection = AcpNativeSelection {
        backend: "codex".into(),
        values: vec![AcpNativeEntry {
            address: AcpNativeAddress::Model,
            value: AcpNativeValue::Select("native-model".into()),
        }],
    };
    for runtime in [
        Runtime::NativeAcp { backend: "codex".into(), selection: Some(selection) },
        Runtime::ClientAcp { backend: "codex".into(), model: Some("chosen/model".into()) },
        Runtime::Tui,
    ] {
        let candidate = profile(runtime);
        draft.insert_workbench(&candidate.key, &candidate.label, candidate.target).unwrap();
        draft.paste(" ").unwrap();
    }
    let mut snapshot = draft.snapshot();
    assert_eq!(check_bindings(&snapshot, &current), Ok(()));
    assert_eq!(check_bindings(&snapshot, &current[1..]), Err("identity_conflict"));
    snapshot.workbench.get_mut(&0).unwrap().project = "other".into();
    assert_eq!(check_bindings(&snapshot, &current), Err("identity_conflict"));
    let target = snapshot.workbench.get_mut(&0).unwrap();
    target.project = "project".into();
    let Runtime::NativeAcp { selection: Some(selection), .. } = &mut target.runtime else {
        panic!()
    };
    selection.backend = "other".into();
    assert_eq!(check_bindings(&snapshot, &current), Err("invalid_input"));
}
