use super::*;
use crate::app::message::chat::{self, ChatMessage};
pub(super) fn app() -> App {
    let (mut app, _) = App::new();
    app.navigation_tabs.project_path = Some("/repo".into());
    app.session_state.active_session_id = Some("local-turn".into());
    app.chat_view.active_session_view_state.base_ready = true;
    app.chat_view.active_session_view_state.ui_preparing = false;
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = None;
    runtime.task_mode_enabled = false;
    runtime.workflow_mode_enabled = false;
    runtime.input_editor = iced::widget::text_editor::Content::new();
    let _ = start(
        &mut app,
        Preferences {
            engine: crate::app::voice::preferences::VoiceEngine::Local,
            ..Default::default()
        },
        false,
    );
    // Tests explicitly feed media events and do not poll hardware-start tasks.
    app.voice.local_conversation.as_mut().unwrap().cancel_media();
    app
}
fn recognized(app: &mut App, input: &str) {
    let state = app.voice.local_conversation.as_mut().unwrap();
    state.stage = Stage::Recognizing;
    let (call, round) = (state.call, state.round);
    let _ = update(app, Event::Recognized(call, round, Ok(input.into())));
}
#[test]
fn local_voice_first_turn_creates_session_from_blank_task() {
    let mut app = app();
    super::super::end_conversation(&mut app);
    app.session_state.active_session_id = None;
    app.workspace_state.project_id = Some("voice-project".into());
    let runtime = app.current_session_runtime_mut();
    runtime.acp_agent = None;
    runtime.task_mode_enabled = false;
    runtime.workflow_mode_enabled = false;
    runtime.input_editor = iced::widget::text_editor::Content::new();

    let _ = start(
        &mut app,
        Preferences {
            engine: crate::app::voice::preferences::VoiceEngine::Local,
            ..Default::default()
        },
        false,
    );
    assert!(app.voice.local_conversation.is_some());
    assert!(app.session_state.active_session_id.is_none());

    let voice = app.voice.local_conversation.as_mut().unwrap();
    voice.stage = Stage::Recognizing;
    let (call, round) = (voice.call, voice.round);
    let _ = app.update(Message::Voice(VoiceEvent::Local(Event::Recognized(
        call, round, Ok("空白任务的首条语音".into()),
    ))));
    let session = app.session_state.active_session_id.as_deref().unwrap();
    let voice = app.voice.local_conversation.as_ref().unwrap();
    let runtime = app.current_session_runtime_ref().unwrap();
    let request = runtime.request_lifecycle.active_agent_request.as_ref().unwrap();
    assert_eq!(voice.session.as_deref(), Some(session));
    assert_eq!(voice.request, Some(request.id));
    assert_eq!(voice.stage, Stage::WaitingModel);
    assert_eq!(request.query, "空白任务的首条语音");
    assert!(runtime.input_editor.text().is_empty());
}

#[test]
fn local_voice_chat_opens_mic_and_resumes_after_reply_unless_muted() {
    let mut app = app();
    super::super::end_conversation(&mut app);
    let _ = start(&mut app, Preferences::default(), false);
    let state = app.voice.local_conversation.as_mut().unwrap();
    assert_eq!(state.stage, Stage::Preparing);
    state.stage = Stage::Speaking;
    let (call, round) = (state.call, state.round);
    let _ = update(&mut app, Event::Spoken(call, round, Ok(())));
    let state = app.voice.local_conversation.as_mut().unwrap();
    assert_eq!(state.stage, Stage::Preparing);
    state.stage = Stage::Speaking;
    let (call, round) = (state.call, state.round);
    let _ = mute(&mut app);
    let _ = update(&mut app, Event::Spoken(call, round, Ok(())));
    let state = app.voice.local_conversation.as_ref().unwrap();
    assert!(state.muted);
    assert_eq!(state.stage, Stage::Ready);
}

#[test]
fn voice_task_11_local_uses_ordinary_request_and_final_completion_once() {
    let mut app = app();
    recognized(&mut app, "请回答一个普通问题");
    app.current_session_runtime_mut().draft = None;
    let request = app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.clone().unwrap();
    assert_eq!(request.query, "请回答一个普通问题");
    assert_eq!(app.voice.local_conversation.as_ref().unwrap().stage, Stage::WaitingModel);
    assert!(app.voice.conversation.is_none());
    let _ = chat::update(
        &mut app,
        ChatMessage::AgentStreamDelta(
            request.id,
            "<think>秘密</think>你好。\n```rust\nsecret();\n```".into(),
        ),
    );
    assert_eq!(app.voice.local_conversation.as_ref().unwrap().captions.len(), 1);
    let _ = chat::update(
        &mut app,
        ChatMessage::AgentStreamDone(request.id, Default::default(), None, None),
    );
    let state = app.voice.local_conversation.as_ref().unwrap();
    assert_eq!(state.stage, Stage::Speaking);
    assert_eq!(state.captions.last().unwrap().1, "你好。");
    let _ = chat::update(
        &mut app,
        ChatMessage::AgentStreamDone(request.id, Default::default(), None, None),
    );
    assert_eq!(app.voice.local_conversation.as_ref().unwrap().captions.len(), 2);
}
#[test]
fn voice_task_11_local_rejects_commands_and_preserves_draft() {
    let mut app = app();
    recognized(&mut app, "/task 不执行");
    assert!(app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.is_none());
    app.current_session_runtime_mut().input_editor =
        iced::widget::text_editor::Content::with_text("保留草稿");
    recognized(&mut app, "不要覆盖");
    assert_eq!(app.current_session_runtime_ref().unwrap().input_editor.text(), "保留草稿");
    assert!(app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.is_none());
}
#[test]
fn voice_task_11_local_mute_end_and_switch_discard_late_results() {
    let mut app = app();
    let chat = app.voice.local_conversation.as_mut().unwrap();
    chat.stage = Stage::Recognizing;
    let (call, round, native) = (chat.call, chat.round, chat.native.clone());
    let _ = mute(&mut app);
    assert!(native.is_cancelled());
    let _ = update(&mut app, Event::Recognized(call, round, Ok("迟到的文字".into())));
    assert!(app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.is_none());
    app.session_state.active_session_id = Some("different".into());
    super::super::invalidate(&mut app);
    assert!(app.voice.local_conversation.is_none());
    let _ = update(&mut app, Event::Recognized(call, round, Ok("更迟的文字".into())));
    assert!(app.current_session_runtime_ref().is_none_or(|r| r.request_lifecycle.active_agent_request.is_none()));
}
#[test]
fn voice_task_11_local_interrupt_stops_only_owned_model_request() {
    let mut app = app();
    recognized(&mut app, "等待回答");
    let native = app.voice.local_conversation.as_ref().unwrap().native.clone();
    let _ = interrupt(&mut app);
    assert!(native.is_cancelled());
    assert!(app.voice.local_stop.is_some());
    let chat = app.voice.local_conversation.as_ref().unwrap();
    assert_eq!(chat.stage, Stage::Ready);
    assert!(chat.request.is_none());
    assert!(chat.captions.iter().all(|(assistant, _)| !assistant));
}

#[test]
fn voice_task_11_local_preserves_model_history_and_permission_policy() {
    let mut ordinary_app = app();
    let mut app = app();
    app.chat_view.chat = vec![
        StoredMessage {
            role: ChatRole::User,
            content: "已有问题".into(),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        },
        StoredMessage {
            role: ChatRole::Assistant,
            content: "已有回答".into(),
            model: None,
            think_timing: vec![],
            processing_timing: None,
        },
    ];
    let history = app.chat_view.chat.clone();
    ordinary_app.chat_view.chat = history.clone();
    for current in [&mut ordinary_app, &mut app] {
        let runtime = current.current_session_runtime_mut();
        runtime.model = "voice-test-selected-model".into();
        runtime.auto_model = false;
        runtime.full_access_initialized = true;
        runtime.full_access_overridden = true;
        runtime.full_access_enabled = false;
    }
    let _ = chat::update(
        &mut ordinary_app,
        ChatMessage::SendToSession {
            session_id: "local-turn".into(), input: "保持原会话".into()
        },
    );
    let ordinary =
        ordinary_app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.as_ref().unwrap();
    recognized(&mut app, "  保持原会话  ");
    let request = app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.as_ref().unwrap();
    assert_eq!(request.query, "保持原会话");
    assert_eq!(request.history, history);
    assert_eq!(request.model.as_deref(), Some("voice-test-selected-model"));
    // Existing sessions defer to the saved gateway policy, just like typed chat.
    assert_eq!(request.full_access_enabled, ordinary.full_access_enabled);
    assert_ne!(request.full_access_enabled, Some(true));
    assert_eq!(request.allowed_tools, ordinary.allowed_tools);
    assert_eq!(request.require_agent_tool, ordinary.require_agent_tool);
    assert!(!app.current_session_runtime_ref().unwrap().full_access_enabled);
    assert_eq!(app.session_state.active_session_id.as_deref(), Some("local-turn"));
}
#[test]
fn voice_task_11_local_disabled_screen_ignores_stale_permission_or_capture() {
    let mut app = app();
    let _ =
        super::super::update(&mut app, VoiceEvent::Screen(super::super::ScreenEvent::Permission));
    let _ = super::super::update(&mut app, VoiceEvent::Screen(super::super::ScreenEvent::Offer));
    let _ =
        super::super::update(&mut app, VoiceEvent::Screen(super::super::ScreenEvent::Inspect(0)));
    assert!(app.voice.screen.offered.is_none());
    assert!(!app.voice.screen.enabled);
    assert!(!app.voice.screen.busy());
    assert!(app.voice.local_conversation.is_some());
    assert!(app.voice.conversation.is_none());
}

#[test]
fn voice_task_19_full_app_routes_local_turn_and_discards_completion_after_end() {
    let mut app = app();
    let state = app.voice.local_conversation.as_mut().unwrap();
    state.stage = Stage::Recognizing;
    let (call, round) = (state.call, state.round);
    let _ = app.update(Message::Voice(VoiceEvent::Local(Event::Recognized(
        call,
        round,
        Ok("使用当前普通聊天模型".into()),
    ))));
    let request = app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.clone().unwrap();
    assert_eq!(request.query, "使用当前普通聊天模型");
    assert!(app.voice.conversation.is_none());
    app.current_session_runtime_mut().draft = None;
    let _ = app.update(Message::Chat(ChatMessage::AgentStreamDelta(
        request.id,
        "<think>不朗读</think>本机回答。\n```rust\nnot_spoken();\n```".into(),
    )));
    assert_eq!(app.voice.local_conversation.as_ref().unwrap().captions.len(), 1);
    let _ = app.update(Message::Chat(ChatMessage::AgentStreamDone(
        request.id,
        Default::default(),
        None,
        None,
    )));
    let state = app.voice.local_conversation.as_ref().unwrap();
    assert_eq!(state.stage, Stage::Speaking);
    assert_eq!(state.captions.last().unwrap().1, "本机回答。");
    let native = state.native.clone();
    let _ = app.update(Message::Voice(VoiceEvent::ChatEnd));
    assert!(native.is_cancelled());
    let _ = app.update(Message::Voice(VoiceEvent::Local(Event::Spoken(call, round, Ok(())))));
    assert!(app.voice.local_conversation.is_none());
    assert!(app.voice.conversation.is_none());
}

#[test]
fn voice_moon_ui_end_cancels_media_and_rejects_late_recognition() {
    let mut app = app();
    let chat = app.voice.local_conversation.as_mut().unwrap();
    chat.stage = Stage::Recognizing;
    let (call, round, native) = (chat.call, chat.round, chat.native.clone());
    let _ = super::super::update(&mut app, VoiceEvent::ChatEnd);
    assert!(native.is_cancelled());
    assert!(app.voice.local_conversation.is_none());
    let _ = update(&mut app, Event::Recognized(call, round, Ok("迟到的文字".into())));
    assert!(app.current_session_runtime_ref().unwrap().request_lifecycle.active_agent_request.is_none());
}
