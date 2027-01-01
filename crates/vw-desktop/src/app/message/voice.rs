use super::voice_draft::{Composer, Scope};
#[cfg(test)]
use super::voice_draft::Phase;
use crate::app::{App, Message};
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
use iced::widget::text_editor;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;

#[path = "voice_screen.rs"]
mod screen;

#[path = "voice_dictation.rs"]
pub(super) mod dictation;

#[path = "voice_local_chat.rs"]
pub(crate) mod local_chat;

pub use desktop_voice_ui::message::voice::State;

pub use desktop_voice_ui::components::voice_onboarding::OnboardingEvent;
pub use desktop_voice_ui::message::voice::Event;
pub(super) fn scope(app: &App) -> Option<Scope> {
    scope_for_endpoint(app, &crate::app::gateway_client_endpoint())
}

pub(super) fn scope_for_endpoint(app: &App, endpoint: &GatewayEndpoint) -> Option<Scope> {
    Some(Scope {
        endpoint: endpoint.base_url(),
        tenant: serde_json::to_string(endpoint.tenant_scope()).ok()?,
        project: app.navigation_tabs.project_path.clone(),
        composer: match &app.session_state.active_session_id {
            Some(id) => Composer::Session(id.clone()),
            None => Composer::Draft(app.session_state.session_view_cache.navigation_generation),
        },
    })
}

fn panel_editor<'a>(
    app: &'a App,
    target: &Composer,
) -> Option<(&'a text_editor::Content, Option<&'a str>)> {
    crate::app::cli_workbench::voice::editor(app, target)
        .map(|(editor, directory)| (editor, Some(directory)))
        .or_else(|| {
            crate::app::subagents::dictation_editor(app, target)
                .map(|editor| (editor, app.navigation_tabs.project_path.as_deref()))
        })
}

fn dictation_scope(app: &App, current: Option<Scope>) -> Option<Scope> {
    let mut current = current?;
    if let Some(target @ Composer::Panel { .. }) = app.voice.draft.scope.as_ref().map(|scope| &scope.composer) {
        let (_, directory) = panel_editor(app, target)?;
        current.project = directory.map(str::to_owned);
        current.composer = target.clone();
    }
    Some(current)
}

fn dictation_text(app: &App, current: Option<&Scope>) -> String {
    match current.map(|scope| &scope.composer) {
        Some(target @ Composer::Panel { .. }) => panel_editor(app, target)
            .map(|(editor, _)| editor.text()).unwrap_or_default(),
        _ => app.current_session_runtime_ref().map(|runtime| runtime.input_editor.text()).unwrap_or_default(),
    }
}
pub(crate) fn end_conversation(app: &mut App) {
    local_chat::end(app);
    desktop_voice_ui::message::voice::end_cloud(&mut app.voice);
}
pub(crate) fn cancel(app: &mut App) {
    desktop_voice_ui::message::voice::clear_pending(&mut app.voice);
    end_conversation(app);
    desktop_voice_ui::message::voice::cancel_dictation(&mut app.voice);
}
pub(crate) fn invalidate(app: &mut App) {
    invalidate_with(app, crate::app::gateway_client_endpoint);
}

fn invalidate_with(app: &mut App, read_endpoint: impl FnOnce() -> GatewayEndpoint) {
    desktop_voice_ui::message::voice::invalidate_screen(&mut app.voice);
    // Once recordings are loaded, only a scoped retry depends on gateway identity.
    let check_recordings =
        !app.voice.recordings.initialized || app.voice.recordings.scope.is_some();
    if !check_recordings && !super::settings::voice::visible(app) {
        app.voice.recordings.stop();
    }
    if !check_recordings
        && !app.voice.settings.has_endpoint()
        && !app.voice.chat_active()
        && app.voice.draft.scope.is_none()
    {
        return;
    }

    let endpoint = read_endpoint();
    super::settings::voice::invalidate(app, &endpoint);
    let current = scope_for_endpoint(app, &endpoint);
    if check_recordings {
        super::voice_recordings::invalidate(app, &endpoint, current.clone());
    }
    if desktop_voice_ui::message::voice::conversation_changed(&app.voice, &current, &endpoint) {
        end_conversation(app);
    }
    if app.voice.draft.scope.is_none() {
        return;
    }
    let current = dictation_scope(app, current);
    if desktop_voice_ui::message::voice::draft_changed(&app.voice, &current, &endpoint) {
        cancel(app);
    } else if app.voice.draft.scope.is_some() {
        let text = dictation_text(app, current.as_ref());
        app.voice.draft.observe(&text);
    }
}
pub(super) fn feedback(app: &mut App, kind: crate::app::state::ToastKind, raw: impl Into<String>) -> Task<Message> {
    let raw = raw.into();
    let task = if let Some(message) = desktop_voice_ui::feedback::message(&raw) {
        app.show_message_toast(kind, message)
    } else {
        app.show_toast(kind, raw)
    };
    if app.pet_state.controls.voice_owned {
        app.pet_state.controls.feedback_id = app.toast_state.active_toast.as_ref().map(|toast| toast.id);
    }
    task
}
fn fail(app: &mut App, message: String) -> Task<Message> {
    desktop_voice_ui::message::voice::fail(&mut app.voice);
    super::voice::feedback(app, crate::app::state::ToastKind::Error, message)
}
fn capture_message(event: desktop_voice_ui::message::voice::CaptureEvent) -> Message {
    use desktop_voice_ui::message::voice::CaptureEvent;
    Message::Voice(Box::new(match event {
        CaptureEvent::Started(g, r) => Event::Started(g, r),
        CaptureEvent::Tick(g) => Event::Tick(g),
        CaptureEvent::Transcribed(g, r) => Event::Transcribed(g, r),
    }))
}
fn capture_step(
    app: &mut App,
    step: desktop_voice_ui::message::voice::CaptureStep,
) -> Task<Message> {
    use desktop_voice_ui::message::voice::CaptureStep;
    match step {
        CaptureStep::Idle => Task::none(),
        CaptureStep::Task(task) => task.map(capture_message),
        CaptureStep::Finish => update(app, Event::Finish),
        CaptureStep::Error(error) => fail(app, error),
        CaptureStep::Completed(g, r) => update(app, Event::Completed(g, r)),
    }
}
pub(super) fn paste(app: &mut App, text: String, restore_cursor: bool) {
    let cursor = app.voice.cursor;
    let runtime = app.current_session_runtime_mut();
    runtime.sync_collaboration();
    if let Some(cursor) = cursor.filter(|_| restore_cursor) {
        runtime.input_editor.move_to(cursor);
    }
    use iced::widget::text_editor::{Action, Edit};
    let action = Action::Edit(Edit::Paste(std::sync::Arc::new(text)));
    let _ = desktop_chat_input::input_panel::input_editor::AgentEdit::Action(action)
        .apply(&mut runtime.collaboration, &mut runtime.input_editor);
    runtime.sync_collaboration();
    app.input_suggestions.clear_files();
    if app.session_state.active_session_id.is_none() {
        app.session_state.input_editor = app.current_session_runtime_mut().input_editor.clone();
    }
}
fn check_start(app: &mut App, chat: bool) -> Option<Task<Message>> {
    use desktop_voice_ui::message::voice::StartCheck;
    match desktop_voice_ui::message::voice::check_start(&mut app.voice, chat) {
        StartCheck::Ready => None,
        StartCheck::Idle => Some(Task::none()),
        StartCheck::Error(error) => Some(super::voice::feedback(app, crate::app::state::ToastKind::Error, error)),
        StartCheck::Info(info) => Some(feedback(app, crate::app::state::ToastKind::Info, info)),
    }
}

pub(crate) fn start_panel_dictation(app: &mut App, session: &str) -> Task<Message> {
    let Some(target) = crate::app::subagents::dictation_target(app, session) else { return Task::none() };
    start_dictation(app, Some(target))
}

pub(in crate::app) fn start_dictation(app: &mut App, panel: Option<Composer>) -> Task<Message> {
    if let Some(task) = check_start(app, false) {
        return task;
    }
    let preferences = match crate::app::voice::preferences::load() {
        Ok(preferences) => preferences,
        Err(error) => return fail(app, error),
    };
    let endpoint = crate::app::gateway_client_endpoint();
    let Some(mut scope) = scope_for_endpoint(app, &endpoint) else {
        return fail(app, "无法确定当前听写草稿。".into());
    };
    let (cursor, text) = if let Some(target) = panel {
        let Some((editor, directory)) = panel_editor(app, &target) else {
            return Task::none();
        };
        scope.project = directory.map(str::to_owned);
        scope.composer = target;
        (editor.cursor(), editor.text())
    } else {
        if preferences.engine == crate::app::voice::preferences::VoiceEngine::Cloud && scope.session_id().is_none() {
            return fail(app, "云端听写需要已建立的聊天会话；本机听写可用于新草稿。".into());
        }
        let runtime = app.current_session_runtime_mut();
        (runtime.input_editor.cursor(), runtime.input_editor.text())
    };
    desktop_voice_ui::message::voice::start_capture(
        &mut app.voice,
        preferences,
        scope,
        endpoint,
        cursor,
        text,
    )
    .map(capture_message)
}

fn paste_dictation(app: &mut App, scope: Option<&Scope>, text: String, restore_cursor: bool) {
    match scope.map(|scope| &scope.composer) {
        Some(target @ Composer::Panel { .. }) => {
            let cursor = if restore_cursor { app.voice.cursor } else { None };
            if let Some(editor) = crate::app::cli_workbench::voice::editor_mut(app, target) {
                desktop_voice_ui::message::voice::paste(editor, cursor, text);
            } else {
                crate::app::subagents::paste_dictation(app, target, cursor, text);
            }
        }
        Some(_) => paste(app, text, restore_cursor),
        None => {}
    }
}
pub(crate) fn start_chat(app: &mut App, start_muted: bool) -> Task<Message> {
    if let Some(task) = check_start(app, true) {
        return task;
    }
    let preferences = match crate::app::voice::preferences::load() {
        Ok(p) => p,
        Err(error) => return super::voice::feedback(app, crate::app::state::ToastKind::Error, error),
    };
    if preferences.engine == crate::app::voice::preferences::VoiceEngine::Local {
        return local_chat::start(app, preferences, start_muted);
    }
    let endpoint = crate::app::gateway_client_endpoint();
    let Some(scope) = scope_for_endpoint(app, &endpoint) else {
        return fail(app, "请先选择聊天会话。".into());
    };
    if scope.session_id().is_none() {
        return fail(app, "云端语音聊天需要已建立的聊天会话。".into());
    }
    match desktop_voice_ui::message::voice::start_cloud(
        &mut app.voice,
        scope,
        endpoint,
        start_muted,
        || crate::app::voice::preferences::load().map(|p| p.microphone),
    ) {
        Ok(()) => Task::none(),
        Err(error) => super::voice::feedback(app, crate::app::state::ToastKind::Error, error),
    }
}
pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    invalidate(app);
    match event {
        Event::Local(event) => local_chat::update(app, event),
        Event::Screen(event) => screen::update(app, event),
        Event::Onboarding(event) => {
            match desktop_voice_ui::message::voice::onboarding(&mut app.voice, event) {
                Ok(Some(text)) => iced::clipboard::write(text),
                Ok(None) => Task::none(),
                Err(error) => super::voice::feedback(app, crate::app::state::ToastKind::Error, error),
            }
        }
        Event::HotkeyTick => super::voice_hotkeys::tick(app),
        Event::Recordings(event) => super::voice_recordings::update(app, event),
        Event::Transcribed(generation, result) => {
            let step = desktop_voice_ui::message::voice::capture_event(
                &mut app.voice,
                desktop_voice_ui::message::voice::CaptureEvent::Transcribed(generation, result),
            );
            capture_step(app, step)
        }
        Event::ChatStart => start_chat(app, false),
        Event::ChatMute => {
            if app.voice.local_conversation.is_some() {
                return local_chat::mute(app);
            }
            if let Some(chat) = &app.voice.conversation {
                chat.mute();
            }
            Task::none()
        }
        Event::ChatInterrupt => {
            if app.voice.local_conversation.is_some() {
                return local_chat::interrupt(app);
            }
            if let Some(chat) = &app.voice.conversation {
                chat.interrupt();
            }
            Task::none()
        }
        Event::ChatEnd => {
            end_conversation(app);
            local_chat::tick(app)
        }
        Event::ChatTick => {
            if app.voice.local_conversation.is_some() || app.voice.local_stop.is_some() {
                return local_chat::tick(app);
            }
            if let Some(error) = desktop_voice_ui::message::voice::cloud_error(&mut app.voice) {
                return super::voice::feedback(app, crate::app::state::ToastKind::Error, error);
            }
            Task::none()
        }
        Event::Cancel => {
            cancel(app);
            Task::none()
        }
        Event::Start => start_dictation(app, None),
        Event::Started(generation, result) => {
            let step = desktop_voice_ui::message::voice::capture_event(
                &mut app.voice,
                desktop_voice_ui::message::voice::CaptureEvent::Started(generation, result),
            );
            capture_step(app, step)
        }
        Event::Tick(generation) => {
            let step = desktop_voice_ui::message::voice::capture_event(
                &mut app.voice,
                desktop_voice_ui::message::voice::CaptureEvent::Tick(generation),
            );
            capture_step(app, step)
        }
        Event::Finish => {
            let step = desktop_voice_ui::message::voice::finish_capture(&mut app.voice);
            capture_step(app, step)
        }
        Event::Completed(generation, result) => {
            let current_scope = dictation_scope(app, scope(app));
            let current = dictation_text(app, current_scope.as_ref());
            let result = desktop_voice_ui::message::voice::complete(
                &mut app.voice,
                generation,
                result,
                current_scope.clone(),
                &current,
                crate::app::voice::preferences::path(),
                crate::app::voice::recordings::path(),
            );
            if let Some(text) = result.paste {
                paste_dictation(app, current_scope.as_ref(), text, true);
            }
            if let Some(error) = result.error {
                return super::voice::feedback(app, crate::app::state::ToastKind::Error, error);
            }
            if result.edited {
                return feedback(app,
                    crate::app::state::ToastKind::Info,
                    "草稿已编辑，听写结果已保留；点击应用听写插入。",
                );
            }
            Task::none()
        }
        Event::Apply => {
            if let Some(text) = app.voice.draft.pending.take() {
                let current = dictation_scope(app, scope(app));
                paste_dictation(app, current.as_ref(), text, false);
            }
            cancel(app);
            Task::none()
        }
    }
}
#[cfg(test)]
#[path = "voice_composer_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "voice_hotkey_lifecycle_tests.rs"]
mod hotkey_lifecycle_tests;

#[cfg(test)]
#[path = "voice_new_draft_tests.rs"]
mod new_draft_tests;

#[cfg(test)]
#[path = "voice_ui_tests.rs"]
mod ui_tests;

#[cfg(test)]
pub use screen::ScreenEvent;
