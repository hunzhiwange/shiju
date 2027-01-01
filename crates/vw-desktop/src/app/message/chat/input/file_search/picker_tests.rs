use super::*;
use desktop_chat_input::input_panel::suggestions::MentionPage;
use desktop_session::message::chat::input::popovers::{
    MentionChoice, MentionModelEvent as Model, WorkbenchCandidate, WorkbenchNativeEvent as Native,
    WorkbenchTaskSchedulerPage as Page,
};
use session_ui_types::{WorkbenchRuntime as Runtime, WorkbenchTarget};

fn workbench(app: &mut App, runtimes: Vec<Runtime>) -> MentionRequest {
    let request = pending(app);
    let candidates = runtimes
        .into_iter()
        .map(|runtime| WorkbenchCandidate {
            key: if matches!(runtime, Runtime::Tui) { "claude" } else { "acp-claude" }.into(),
            label: "Claude Code".into(),
            target: WorkbenchTarget {
                project: "project".into(),
                directory: request.directory.clone(),
                runtime,
            },
        })
        .collect();
    handle_mention(app, MentionEvent::WorkbenchLoaded(request.clone(), Ok(candidates)));
    request
}

fn client() -> Runtime {
    Runtime::ClientAcp { backend: "claude".into(), model: None }
}

fn generation(app: &App) -> u64 {
    app.input_suggestions.mention_picker.as_ref().unwrap().generation
}

#[test]
fn workbench_client_selection_inserts_only_the_pinned_tag_at_the_original_caret() {
    use desktop_settings_providers::state::{ModelSummary, ProviderModelsSummary};

    let mut app = collab_app();
    app.model_settings.providers = vec![ProviderModelsSummary {
        id: "vendor".into(),
        name: "Vendor".into(),
        models: vec![ModelSummary {
            id: "writer".into(),
            name: "Writer".into(),
            enabled: true,
            toolcall: true,
            attachment: false,
            context_limit: 8192,
            detail: serde_json::Value::Null,
        }],
    }];
    set_input_text(&mut app, "请检查这里");
    let position = text_editor::Position { line: 0, column: "请".len() };
    let runtime = app.current_session_runtime_mut();
    runtime.model = "other/model".into();
    runtime.input_editor.move_to(text_editor::Cursor { position, selection: None });
    paste(&mut app, "@cla".into());
    let request = workbench(&mut app, vec![client()]);
    // A standalone target need not support controlled child turns.
    let unsupported = vw_api_session::CollaborationAgent {
        key: "acp-claude".into(),
        runtime: "acp".into(),
        unavailable_reason: Some(vw_api_session::CollaborationError::InsufficientCapability),
        ..reviewer()
    };
    handle_mention(
        &mut app,
        MentionEvent::Loaded(request.clone(), MentionCatalog::Ready(vec![unsupported])),
    );
    press(&mut app, Named::Enter);
    pick(&mut app, Model::Mode(0));
    let event = |generation, action| MentionEvent::Model(request.clone(), generation, action);
    let id = generation(&app);
    handle_mention(&mut app, event(id, Model::Search("writer".into())));
    handle_mention(&mut app, event(id, Model::Client(Some("vendor/missing".into()))));
    assert_eq!(app.current_session_runtime().input_editor.text(), "请@cla检查这里");
    handle_mention(&mut app, event(id, Model::Client(Some("vendor/writer".into()))));
    assert_eq!(app.current_session_runtime().input_editor.text(), "请@cla检查这里");
    pick(&mut app, Model::Confirm);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.input_editor.text(), "请@Claude Code检查这里");
    assert_eq!(runtime.input_editor.cursor().position.column, "请@Claude Code".len());
    assert_eq!(runtime.model, "other/model");
    assert!(!runtime.tool_selector.is_manual_skill_selected("shiju-cli-workbench"));
    assert!(!runtime.request_lifecycle.is_requesting);
    assert_eq!(runtime.collaboration.mentions()[0].key, "acp-claude");
    let target = &runtime.collaboration.workbench()[&"请".len()];
    assert_eq!(target.directory, "/workspace/tree");
    assert_eq!(
        target.runtime,
        Runtime::ClientAcp { backend: "claude".into(), model: Some("vendor/writer".into()) }
    );
    assert!(app.input_suggestions.mention_picker.is_none());
    assert!(current_menu(&app).is_none());
    handle_mention(&mut app, MentionEvent::Undo);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.input_editor.text(), "请@cla检查这里");
    assert!(runtime.collaboration.workbench().is_empty());
}

#[test]
fn backing_out_or_switching_sessions_invalidates_the_model_choice() {
    let mut app = collab_app();
    paste(&mut app, "@cla".into());
    app.current_session_runtime_mut().model = "project/current".into();
    let request = workbench(&mut app, vec![client()]);
    let choose = MentionEvent::Choose(request.clone(), MentionChoice::Workbench(0));
    handle_mention(&mut app, choose.clone());
    pick(&mut app, Model::Mode(0));
    let old = generation(&app);
    handle_mention(&mut app, MentionEvent::Model(request.clone(), old, Model::Back));
    assert!(matches!(
        app.input_suggestions.mention_picker.as_ref().unwrap().page,
        MentionPage::Modes
    ));
    pick(&mut app, Model::Back);
    assert!(app.input_suggestions.mention_picker.is_none());
    handle_mention(&mut app, choose);
    pick(&mut app, Model::Mode(0));
    let id = generation(&app);
    assert_ne!(old, id);
    handle_mention(&mut app, MentionEvent::Model(request.clone(), old, Model::Client(None)));
    assert_eq!(app.current_session_runtime().input_editor.text(), "@cla");
    app.session_state.active_session_id = Some("other".into());
    handle_mention(&mut app, MentionEvent::Model(request, id, Model::Client(None)));
    assert!(app.current_session_runtime().collaboration.mentions().is_empty());
    app.session_state.active_session_id = None;
    assert_eq!(app.current_session_runtime().input_editor.text(), "@cla");
}

#[test]
fn current_model_and_terminal_bind_to_separate_mentions() {
    let mut app = collab_app();
    paste(&mut app, "@cla".into());
    app.current_session_runtime_mut().model = "vendor/first".into();
    let request = workbench(&mut app, vec![client()]);
    press(&mut app, Named::Enter);
    pick(&mut app, Model::Mode(0));
    let id = generation(&app);
    handle_mention(&mut app, MentionEvent::Model(request, id, Model::Client(None)));
    app.current_session_runtime_mut().model = "vendor/second".into();
    pick(&mut app, Model::Confirm);
    paste(&mut app, " 再让@cla".into());
    workbench(&mut app, vec![Runtime::Tui]);
    press(&mut app, Named::Enter);
    pick(&mut app, Model::Mode(0));
    pick(&mut app, Model::Confirm);
    pick(&mut app, Model::FixedModel);
    assert_eq!(app.current_session_runtime().input_editor.text(), "@Claude Code 再让@cla");
    pick(&mut app, Model::Confirm);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.input_editor.text(), "@Claude Code 再让@Claude Code");
    let targets = runtime.collaboration.workbench();
    assert_eq!(targets.len(), 2);
    assert_eq!(runtime.collaboration.mentions()[1].key, "claude");
    assert_eq!(
        targets[&0].runtime,
        Runtime::ClientAcp { backend: "claude".into(), model: Some("vendor/first".into()) }
    );
    assert_eq!(targets[&"@Claude Code 再让".len()].runtime, Runtime::Tui);
}

#[test]
fn native_defaults_can_be_confirmed_when_options_require_a_session() {
    use desktop_session::message::chat::native::{NativeAction, NativeReply};
    use vw_api_acp_model::native_options::{AcpNativeError, AcpNativeResponse};

    let mut app = collab_app();
    paste(&mut app, "@cla".into());
    let native = Runtime::NativeAcp { backend: "claude".into(), selection: None };
    let request = workbench(&mut app, vec![native.clone()]);
    press(&mut app, Named::Enter);
    pick(&mut app, Model::Mode(0));
    let id = generation(&app);
    let event = |event| MentionEvent::Model(request.clone(), id, Model::Native(event));
    let fail = |app: &mut App, error| {
        let MentionPage::Models { picker: Page::Native { agent, state, .. }, .. } =
            &app.input_suggestions.mention_picker.as_ref().unwrap().page
        else {
            panic!("native model picker")
        };
        let reply = NativeReply {
            scope: agent.native_scope.clone().unwrap(),
            generation: state.generation(),
            response: AcpNativeResponse::Failed(error),
        };
        handle_mention(app, event(Native::Loaded(reply)));
    };

    fail(&mut app, AcpNativeError::LoginRequired);
    handle_mention(&mut app, event(Native::Confirm));
    assert!(app.current_session_runtime().collaboration.mentions().is_empty());

    handle_mention(&mut app, event(Native::Change(NativeAction::Retry)));
    fail(&mut app, AcpNativeError::ConnectionRequired);
    handle_mention(&mut app, event(Native::Confirm));
    assert_eq!(app.current_session_runtime().collaboration.workbench()[&0].runtime, native);
    assert!(app.input_suggestions.mention_picker.is_none());
}

#[test]
fn native_agent_requires_gateway_confirmation_and_does_not_run_the_skill() {
    use desktop_session::message::chat::native::{NativeAction, NativeReply};
    use vw_api_acp_model::native_options::*;
    let mut app = collab_app();
    paste(&mut app, "@cla".into());
    let native = Runtime::NativeAcp { backend: "claude".into(), selection: None };
    let request = workbench(&mut app, vec![client(), native.clone(), Runtime::Tui]);
    press(&mut app, Named::Tab);
    pick(&mut app, Model::Mode(1));
    let id = generation(&app);
    let event = |event| MentionEvent::Model(request.clone(), id, Model::Native(event));
    let entry = AcpNativeEntry {
        address: AcpNativeAddress::Model,
        value: AcpNativeValue::Select("native-mid".into()),
    };
    let respond = |app: &mut App| {
        let MentionPage::Models { picker: Page::Native { agent, state, .. }, .. } =
            &app.input_suggestions.mention_picker.as_ref().unwrap().page
        else {
            panic!("native model picker")
        };
        let reply = NativeReply {
            scope: agent.native_scope.clone().unwrap(),
            generation: state.generation(),
            response: AcpNativeResponse::Catalog(AcpNativeCatalog {
                backend: "claude".into(),
                options: vec![AcpNativeOption {
                    address: entry.address.clone(),
                    category: Some("model".into()),
                    name: "Model".into(),
                    description: None,
                    read_only: None,
                    current: Some(entry.value.clone()),
                    state: AcpNativeState::Confirmed,
                    kind: AcpNativeKind::Select(vec![AcpNativeChoice {
                        id: "native-mid".into(),
                        name: "Native".into(),
                        group: None,
                        unavailable: false,
                        description: None,
                    }]),
                }],
            }),
        };
        handle_mention(app, event(Native::Loaded(reply)));
    };
    respond(&mut app);
    handle_mention(&mut app, event(Native::Change(NativeAction::Select(entry.clone()))));
    handle_mention(&mut app, event(Native::Confirm));
    assert!(app.current_session_runtime().collaboration.mentions().is_empty());
    respond(&mut app);
    handle_mention(&mut app, event(Native::Confirm));
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.input_editor.text(), "@Claude Code");
    assert_eq!(
        runtime.collaboration.workbench()[&0].runtime,
        Runtime::NativeAcp {
            backend: "claude".into(),
            selection: Some(AcpNativeSelection { backend: "claude".into(), values: vec![entry] }),
        }
    );
    assert!(!runtime.tool_selector.is_manual_skill_selected("shiju-cli-workbench"));
}

#[test]
fn one_agent_row_groups_all_modes_and_back_discards_unconfirmed_choices() {
    let mut app = collab_app();
    paste(&mut app, "@cla".into());
    let native = Runtime::NativeAcp { backend: "claude".into(), selection: None };
    let request = workbench(&mut app, vec![client(), native, Runtime::Tui]);
    let agent = vw_api_session::CollaborationAgent {
        key: "acp-claude".into(),
        display_name: "Claude Code".into(),
        runtime: "acp".into(),
        ..reviewer()
    };
    handle_mention(
        &mut app,
        MentionEvent::Loaded(request.clone(), MentionCatalog::Ready(vec![agent])),
    );
    let rows = super::super::file_search::rows(&app, current_menu(&app).unwrap().1);
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    assert_eq!(rows[0].label, i18n.__("智能体"));
    assert!(!rows.iter().any(|row| row.label == i18n.__("工作台")));
    assert_eq!(rows.iter().filter(|row| row.label.starts_with("@Claude Code")).count(), 1);
    press(&mut app, Named::Enter);
    assert_eq!(app.input_suggestions.mention_picker.as_ref().unwrap().targets.len(), 3);
    pick(&mut app, Model::Mode(2));
    pick(&mut app, Model::FixedModel);
    let old = generation(&app);
    pick(&mut app, Model::Back);
    pick(&mut app, Model::Mode(0));
    handle_mention(&mut app, MentionEvent::Model(request, old, Model::Confirm));
    pick(&mut app, Model::Confirm);
    assert_eq!(app.current_session_runtime().input_editor.text(), "@cla");
    pick(&mut app, Model::Back);
    pick(&mut app, Model::Mode(2));
    pick(&mut app, Model::FixedModel);
    pick(&mut app, Model::Confirm);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.collaboration.mentions()[0].key, "claude");
    assert_eq!(runtime.collaboration.workbench()[&0].runtime, Runtime::Tui);
}

#[test]
fn confirmed_workbench_mentions_send_with_or_without_additional_text() {
    use crate::app::message::{ChatMessage, chat::session};

    for body in ["", "检查这段代码"] {
        let mut app = collab_app();
        app.workspace_state.project_id = Some("project".into());
        app.current_session_runtime_mut().model = "vendor/parent".into();
        paste(&mut app, "@cla".into());
        workbench(&mut app, vec![client()]);
        press(&mut app, Named::Enter);
        pick(&mut app, Model::Mode(0));
        pick(&mut app, Model::Client(None));
        pick(&mut app, Model::Confirm);
        assert!(!app.input_suggestions.show_file_search);
        if !body.is_empty() {
            paste(&mut app, body.into());
        }
        // Drive the actual send handler, substituting only the gateway response.
        let mut expected = app.current_session_runtime().collaboration;
        let sequence = expected.begin_send_check();
        let draft = expected.snapshot();
        let scope = super::super::file_search::scope(&app, sequence);
        let _ = session::update(&mut app, ChatMessage::SendPressed);
        handle_input_editor_action(
            &mut app,
            text_editor::Action::Move(text_editor::Motion::DocumentStart),
        );
        session::update(
            &mut app,
            ChatMessage::CollaborationChecked { scope, draft, files: vec![], result: Ok(()) },
        );
        let state = app.current_session_runtime_ref().unwrap();
        let request = state.request_lifecycle.active_agent_request.as_ref().unwrap();
        assert!(request.query.starts_with(&format!("@Claude Code{body}")));
        assert!(request.query.contains("acp-claude"));
        assert_eq!(request.query.contains("shiju-cli-workbench"), !body.is_empty());
        assert!(state.input_editor.text().is_empty());
    }
}
