use super::*;
use desktop_session::message::chat::input::task_mode::TaskPicker;
use desktop_task_model::TASK_MODEL_ACP_NATIVE;
use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};

#[test]
fn acp_native_21_picker_isolated_pending_and_executor_clear() {
    let mut state = TaskPicker::default();
    state.sources =
        Some(vec![AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal }]);
    let context = picker_context(&[], None, Some("custom"), state.sources.as_deref());
    let mut picker = picker::Picker::for_task(&state, "", None);
    let _ = picker.update::<()>(context, PICKER_ID, picker::Action::Open);
    let _ =
        picker.update::<()>(context, PICKER_ID, picker::Action::Source(AcpModelSource::CliLocal));
    assert!(picker.native_pending());
    assert!(!picker.can_submit(context));
    let mut runtime = desktop_session::session::agent::SessionRuntimeState::<()>::with_defaults(
        "chat/model".into(),
    );
    runtime.task_mode_executor = Some("custom".into());
    runtime.task_picker = state;
    picker.save_task(&mut runtime);
    assert_eq!(runtime.task_mode_model, TASK_MODEL_ACP_NATIVE);
    assert_eq!(runtime.model, "chat/model");
    assert!(!runtime.acp_options_state.native.native_pending());
    runtime.change_task_executor(None);
    assert!(runtime.task_mode_model.is_empty());
    assert!(runtime.task_picker.sources.is_none());
    assert!(!runtime.task_picker.native.native_pending());
    assert_eq!(runtime.model, "chat/model");
}
