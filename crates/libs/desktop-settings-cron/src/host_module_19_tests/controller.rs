use super::*;
fn app() -> Fixture {
    fixture()
}
fn history_app() -> Fixture {
    let mut app = fixture();

    select_tab(&mut app, CronSettingsTab::History);
    app
}
mod cron_history {
    use super::*;
    pub use crate::message::HistoryMessage as CronHistoryMessage;
    pub fn update(
        app: &mut Fixture,
        event: CronHistoryMessage,
    ) -> iced::Task<crate::update::messages::Message> {
        super::update(app, SettingsMessage::CronHistory(event))
    }
}
fn job(id: &str) -> CronJobDto {
    CronJobDto {
        timezone: None,
        anchor_date: None,
        weekdays: None,
        hour: None,
        minute: None,
        starts_at: None,
        ends_at: None,

        id: id.to_string(),
        name: Some(format!("job-{id}")),
        job_type: "shell".to_string(),
        schedule_kind: "cron".to_string(),
        expression: "* * * * *".to_string(),
        at: None,
        every_ms: None,
        command: "echo hi".to_string(),
        prompt: None,
        model: Some("openai/gpt-5".to_string()),
        reasoning_effort: None,
        acp_model_source: None,
        acp_native_selection: None,
        tool_ids: None,
        agent: Some("main".to_string()),
        acp_agent: Some("codex".to_string()),
        project_path: Some("/tmp/project".to_string()),
        wake: false,
        fallbacks: vec!["slack".to_string()],
        full_access: false,
        delivery_mode: "channel".to_string(),
        delivery_channel: Some("slack".to_string()),
        delivery_to: Some("#ops".to_string()),
        delivery_best_effort: true,
        delete_after_run: false,
        next_run: "2026-06-11T00:00:00Z".to_string(),
        last_run: None,
        last_status: None,
        last_output: None,
        enabled: true,
    }
}

fn history_response() -> gateway_cron::CronHistoryResponse {
    gateway_cron::CronHistoryResponse {
        runs: vec![gateway_cron::CronHistoryRunDto {
            id: Some(1),
            execution_id: None,
            job_id: "a".into(),
            name: Some("备份".into()),
            started_at: "start".into(),
            finished_at: Some("end".into()),
            duration_ms: Some(1),
            status: "ok".into(),
            output: None,
        }],
        finished_limit: 200,
        truncated: false,
    }
}

fn history_loaded(
    app: &mut Fixture,
    generation: u64,
    result: Result<(gateway_cron::CronHistoryResponse, Vec<CronJobDto>), String>,
) {
    let _ =
        cron_history::update(app, cron_history::CronHistoryMessage::Loaded { generation, result });
}

#[test]
fn cron_history_refresh_error_preserves_rows() {
    use cron_history::{self, CronHistoryMessage};
    let mut app = history_app();
    let generation = app.cron_settings.history.generation;
    history_loaded(&mut app, generation, Ok((history_response(), vec![job("a")])));
    app.cron_settings.history.search = "备份".into();
    let _ = cron_history::update(&mut app, CronHistoryMessage::Refresh);
    let generation = app.cron_settings.history.generation;
    let _ = cron_history::update(&mut app, CronHistoryMessage::Refresh);
    assert_eq!(generation, app.cron_settings.history.generation);
    history_loaded(&mut app, generation, Err("offline".into()));
    assert_eq!(app.cron_settings.history.runs.len(), 1);
    assert_eq!(app.cron_settings.history.search, "备份");
    assert_eq!(app.cron_settings.history.error.as_deref(), Some("offline"));
    assert!(!app.cron_settings.history.loading);
    assert_eq!(app.cron_settings.jobs[0].id, "a");
}

#[test]
fn cron_history_stale_response_is_ignored() {
    let mut app = history_app();
    let generation = app.cron_settings.history.generation;
    select_tab(&mut app, CronSettingsTab::Jobs);
    select_tab(&mut app, CronSettingsTab::History);
    let current = app.cron_settings.history.generation;
    assert!(current > generation);
    history_loaded(&mut app, generation, Ok((history_response(), vec![job("old")])));
    assert!(app.cron_settings.history.runs.is_empty());
    assert!(app.cron_settings.history.loading);
    history_loaded(&mut app, current, Ok((history_response(), vec![job("a")])));
    assert_eq!(app.cron_settings.history.runs.len(), 1);
    assert_eq!(app.cron_settings.jobs[0].id, "a");
    history_loaded(&mut app, current, Err("late".into()));
    assert!(app.cron_settings.history.error.is_none());
}

#[test]
fn cron_delivery_accepts_a_saved_or_replacement_webhook() {
    let mut draft = CronJobDraft {
        delivery_enabled: true,
        ..Default::default()
    };
    assert!(crate::delivery::validate(&draft).unwrap_err().contains("当前任务"));
    draft.delivery_webhook_configured = true;
    assert!(crate::delivery::validate(&draft).is_ok());
    draft.delivery_webhook_configured = false;
    draft.delivery_webhook = "fixture-webhook".to_owned().into();
    assert!(crate::delivery::validate(&draft).is_ok());
    draft.delivery_enabled = false;
    draft.delivery_webhook = Default::default();
    assert!(crate::delivery::validate(&draft).is_ok());
}

fn select_tab(app: &mut Fixture, tab: CronSettingsTab) {
    drop(update(app, SettingsMessage::CronTabSelected(tab)));
    if app.cron_settings.history.sync_context(tab == CronSettingsTab::History, None) {
        drop(update(app, SettingsMessage::CronHistory(crate::message::HistoryMessage::Refresh)));
    }
}

#[test]
fn acp_native_20_reopen_copy_schedule_delivery_and_shell_are_isolated() {
    use crate::message::ListMessage;
    use gateway_cron::AcpModelSource;
    let mut app = app();
    for id in ["first", "second"] {
        let mut item = job(id);
        item.job_type = "agent".into();
        item.expression = "0 8 * * *".into();
        item.prompt = Some("run".into());
        item.model = None;
        item.acp_model_source = Some(AcpModelSource::CliLocal);
        item.acp_native_selection = Some(serde_json::from_value(serde_json::json!({
            "backend":"codex","values":[{"address":"model","value":id}]
        })).unwrap());
        app.cron_settings.jobs.push(item);
    }
    let saved = app.cron_settings.jobs[0].acp_native_selection.clone();
    drop(update(&mut app, SettingsMessage::CronJobEditStarted("first".into())));
    drop(update(&mut app, SettingsMessage::CronJobEditScheduleChanged("0 8 * * *".into())));
    drop(update(&mut app, SettingsMessage::CronJobEditDeliveryEnabledToggled(false)));
    assert_eq!(app.cron_settings.edit_draft.acp_native_selection, saved);
    drop(update(&mut app, SettingsMessage::CronJobEditCanceled));
    drop(update(&mut app, SettingsMessage::CronList(ListMessage::Duplicate("first".into()))));
    assert!(app.cron_settings.show_add_modal);
    assert!(app.cron_settings.editing_job_id.is_none());
    assert_eq!(app.cron_settings.add_draft.acp_native_selection, saved);
    drop(update(&mut app, SettingsMessage::CronAddJobTypeChanged(CronAddJobType::Shell)));
    assert!(app.cron_settings.add_draft.acp_native_selection.is_none());
    assert!(app.cron_settings.add_draft.acp_model_source.is_none());
    drop(update(&mut app, SettingsMessage::CronJobEditStarted("second".into())));
    assert_ne!(app.cron_settings.edit_draft.acp_native_selection, saved);
    drop(update(&mut app, SettingsMessage::CronJobEditStarted("first".into())));
    assert_eq!(app.cron_settings.edit_draft.acp_native_selection, saved);
    assert_ne!(model_picker_id(true), model_picker_id(false));
}

#[test]
fn acp_native_20_preview_retry_and_source_switch_share_the_form_picker() {
    use desktop_chat_input::input_panel::execution_model_picker::{Action, NativeAction};
    use vw_api_acp_model::acp_model_source::{AcpModelSource, AcpModelSourceCapability};
    use vw_api_acp_model::native_options::*;
    let mut app = app();
    app.cron_settings.show_add_modal = true;
    app.cron_settings.add_draft.acp_agent = "codex".into();
    app.cron_settings.execution_catalog = Some(Ok(CronExecutionCatalog {
        acp_backend: Some("codex".into()),
        acp_sources: Some(vec![
            AcpModelSourceCapability::Supported { source: AcpModelSource::CliLocal },
            AcpModelSourceCapability::Supported { source: AcpModelSource::SessionModel },
        ]),
        ..Default::default()
    }));
    let send = |app: &mut Fixture, action| {
        drop(update(app, SettingsMessage::CronEditorPickerChanged {
            editing: false, action: CronEditorPickerAction::Model(action),
        }));
    };
    send(&mut app, Action::Open);
    send(&mut app, Action::Source(AcpModelSource::CliLocal));
    let picker = &mut app.cron_settings.add_draft.model_picker;
    let load = picker.take_native_request().unwrap();
    let catalog = |value| AcpNativeResponse::Catalog(AcpNativeCatalog {
        backend: "codex".into(),
        options: vec![AcpNativeOption {
            address: AcpNativeAddress::Config("thinking".into()),
            name: "Thinking".into(),
            category: Some("model_config".into()),
            description: None,
            kind: AcpNativeKind::Boolean,
            current: Some(AcpNativeValue::Boolean(value)),
            state: AcpNativeState::Confirmed,
            read_only: None,
        }],
    });
    assert!(picker.apply_native_response(load.generation, catalog(false)));
    send(&mut app, Action::Native(NativeAction::Select(AcpNativeEntry {
        address: AcpNativeAddress::Config("thinking".into()),
        value: AcpNativeValue::Boolean(true),
    })));
    let draft = &mut app.cron_settings.add_draft;
    let request = draft.model_picker.take_native_request().unwrap();
    assert!(request.acp_native_selection.is_some());
    assert_eq!(request.acp_native_selection, draft.acp_native_selection);
    assert!(draft.model_picker.apply_native_response(
        request.generation, AcpNativeResponse::Failed(AcpNativeError::Stale),
    ));
    send(&mut app, Action::Native(NativeAction::Retry));
    let draft = &mut app.cron_settings.add_draft;
    let retry = draft.model_picker.take_native_request().unwrap();
    assert_eq!(request.acp_native_selection, retry.acp_native_selection);
    assert!(!draft.model_picker.apply_native_response(request.generation, catalog(false)));
    assert!(draft.model_picker.apply_native_response(retry.generation, catalog(true)));
    send(&mut app, Action::Source(AcpModelSource::SessionModel));
    assert!(app.cron_settings.add_draft.acp_native_selection.is_none());
    assert!(app.cron_settings.add_draft.model_picker.native_catalog().is_none());
}
