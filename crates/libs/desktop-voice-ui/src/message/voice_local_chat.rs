//! Local media ownership; the host coordinates ordinary chat requests.
use super::voice_dictation as dictation;
use audio_capture::LiveCapture;
use desktop_voice::{local::{Cancellation, LocalSpeechError}, preferences::Preferences};
use gateway_endpoint::GatewayEndpoint;
use std::sync::{Arc, Mutex};

#[path = "voice_local_listen.rs"]
mod listen;
use listen::Listener;
pub use crate::components::voice_chat::Stage;
pub struct State {
    pub stage: Stage,
    pub show: bool,
    pub muted: bool,
    pub captions: Vec<(bool, String)>,
    pub notice: Option<String>,
    pub call: u128,
    pub round: u64,
    pub session: Option<String>,
    pub preferences: Preferences,
    pub native: Cancellation,
    listener: Option<Listener>,
    pub request: Option<u64>,
    pub watermark: usize,
}
impl State {
    pub fn cancel_media(&mut self) {
        self.native.cancel();
        self.listener = None;
        self.round = self.round.wrapping_add(1);
        self.stage = Stage::Ready;
    }
    pub fn caption(&mut self, assistant: bool, text: String) {
        self.captions.push((assistant, text));
        while self.captions.len() > 40
            || self.captions.iter().map(|(_, s)| s.len()).sum::<usize>() > 65_536
        {
            self.captions.remove(0);
        }
    }
}
impl Drop for State {
    fn drop(&mut self) {
        self.cancel_media();
    }
}
#[derive(Clone)]
pub enum Event {
    Begin,
    Resume,
    Poll,
    Finish,
    ViewChat,
    Prepared(u128, u64, Result<Prepared, String>),
    Recognized(u128, u64, Result<String, String>),
    Spoken(u128, u64, Result<(), String>),
    Stopped(u128, Result<(), String>),
    DraftProjectResolved(u128, u64, u64, String, Result<String, String>),
}
pub type Prepared = Arc<Mutex<Option<LiveCapture>>>;

pub struct Stop {
    pub call: u128,
    pub endpoint: GatewayEndpoint,
    pub request: String,
    pub sent: bool,
}

/// Synchronous effects let the host preserve ordinary chat dispatch ordering.
pub enum Effect { Send(String), Error(String), Resume }
fn failed(state: &mut State, error: String) -> (iced::Task<Event>, Option<Effect>) {
    state.cancel_media();
    state.notice = Some(error.clone());
    (iced::Task::none(), Some(Effect::Error(error)))
}
pub fn update_media(state: &mut State, event: Event) -> (iced::Task<Event>, Option<Effect>) {
    use iced::Task;
    let task = match event {
        Event::ViewChat => { state.show = false; Task::none() }
        Event::Begin | Event::Resume => {
            if state.stage != Stage::Ready || state.muted {
                return (Task::none(), None);
            }
            state.round = state.round.wrapping_add(1);
            state.notice = None;
            state.stage = Stage::Preparing;
            state.native = Cancellation::default();
            let (call, round) = (state.call, state.round);
            let future = dictation::listen_locally(
                state.preferences.clone(),
                state.native.clone(),
                matches!(event, Event::Begin),
            );
            Task::perform(async move {
                tokio::time::timeout(std::time::Duration::from_secs(20), future).await
                    .unwrap_or_else(|_| Err("准备本机录音超时，请重试。".into()))
            }, move |result| Event::Prepared(call, round, result))
        }
        Event::Prepared(call, round, result) => {
            if state.call != call || state.round != round || state.stage != Stage::Preparing {
                return (Task::none(), None);
            }
            match result {
                Ok(prepared) => {
                    let Some(capture) = prepared.lock().ok().and_then(|mut capture| capture.take()) else {
                        return failed(state, "录音已失效，请重新开始。".into());
                    };
                    state.listener = Some(Listener::new(capture));
                    state.stage = Stage::Listening;
                    Task::none()
                }
                Err(error) => return failed(state, error),
            }
        }
        Event::Poll | Event::Finish => {
            if !matches!(state.stage, Stage::Listening | Stage::Recording) {
                return (Task::none(), None);
            }
            let Some(listener) = state.listener.as_mut() else {
                return failed(state, "录音已失效，请重新开始。".into());
            };
            let pcm = match listener.poll(matches!(event, Event::Finish)) {
                Ok(Some(pcm)) => pcm,
                Ok(None) => {
                    state.stage = if listener.in_speech() { Stage::Recording } else { Stage::Listening };
                    return (Task::none(), None);
                }
                Err(error) => return failed(state, error),
            };
            state.listener = None;
            state.stage = Stage::Recognizing;
            let (call, round, cancel) = (state.call, state.round, state.native.clone());
            let language = state.preferences.local_language.clone();
            Task::perform(
                dictation::recognize_local(pcm, language, cancel),
                move |result| Event::Recognized(call, round, result),
            )
        }
        Event::Recognized(call, round, result) => {
            if state.call != call || state.round != round || state.stage != Stage::Recognizing { return (Task::none(), None); }
            let input = match result {
                Ok(text) if !text.trim().is_empty() && !text.trim_start().starts_with('/') => text.trim().to_owned(),
                Ok(_) => return failed(state, "未识别到普通聊天文字；斜杠命令请在聊天输入框中发送。".into()),
                Err(error) if error == dictation::local_error(LocalSpeechError::EmptyResult) => {
                    state.cancel_media();
                    return (Task::none(), Some(Effect::Resume));
                }
                Err(error) => return failed(state, error),
            };
            return (Task::none(), Some(Effect::Send(input)));
        }
        Event::Spoken(call, round, result) => {
            if state.call != call || state.round != round || state.stage != Stage::Speaking { return (Task::none(), None); }
            state.cancel_media();
            if let Err(error) = result { return failed(state, error); }
            return (Task::none(), Some(Effect::Resume));
        }
        Event::Stopped(..) | Event::DraftProjectResolved(..) => Task::none(),
    };
    (task, None)
}

pub fn model_completed<'a>(chat: &mut State, id: u64, session: &str, messages: impl Iterator<Item = (bool, &'a str)>) -> Result<iced::Task<Event>, String> {
    if chat.request != Some(id) || chat.session.as_deref() != Some(session) || chat.stage != Stage::WaitingModel { return Ok(iced::Task::none()); }
    chat.request = None;
    let prose = messages.skip(chat.watermark).filter(|(assistant, _)| *assistant).last()
        .map(|(_, content)| if content.len() > 65_536 { String::new() } else { desktop_chat_view::message_view::parse::assistant_speech_text(content) }).unwrap_or_default();
    if prose.is_empty() { return Err("回复没有可朗读的正文，请查看聊天。".into()); }
    let spoken = desktop_voice::local_conversation::spoken_prefix(&prose);
    chat.notice = (spoken != prose).then(|| "长回复仅朗读开头，完整内容请查看聊天。".into());
    chat.caption(true, prose); chat.stage = Stage::Speaking; chat.native = Cancellation::default();
    let (call, round) = (chat.call, chat.round);
    Ok(iced::Task::perform(desktop_voice::local_conversation::speak(spoken, chat.preferences.local_voice.clone(), chat.native.clone()), move |result| Event::Spoken(call, round, result)))
}
#[path = "voice_local_screen.rs"]
mod screen;
pub use screen::{screen_call, screen_input};

/// The host projects only the chat readiness conditions used by local voice.
pub struct Readiness {
    pub has_runtime: bool,
    pub requesting: bool,
    pub has_draft: bool,
    pub special_mode: bool,
    pub permissions_loading: bool,
    pub approval_pending: bool,
}
pub fn ready(state: Readiness) -> Result<(), &'static str> {
    if !state.has_runtime { return Err("请先选择聊天会话。"); }
    if state.requesting { return Err("请先完成或停止当前聊天请求及排队消息。"); }
    if state.has_draft { return Err("请先发送或清空聊天输入框中的草稿。"); }
    if state.special_mode { return Err("本机逐轮语音请使用普通聊天模型，并关闭任务与工作流模式。"); }
    if state.permissions_loading { return Err("会话正在加载或保存权限，请处理聊天提示后重试。"); }
    if state.approval_pending { return Err("请先处理当前聊天的审批或问题。"); }
    Ok(())
}

pub fn new(session: Option<String>, preferences: Preferences) -> State {
State {
        stage: Stage::Ready,
        show: true,
        muted: false,
        captions: Vec::new(),
        notice: None,
        call: rand::random(),
        round: 0,
        session,
        preferences,
        native: Cancellation::default(),
        listener: None,
        request: None,
        watermark: 0,
    }
}

pub fn observe(chat: &mut State, request_active: bool) {
    if chat.stage == Stage::WaitingModel && chat.request.is_some() && !request_active {
        chat.cancel_media();
        chat.request = None;
        chat.notice = Some("聊天请求已结束或失败，请查看聊天后重试。".into());
    }
}

pub fn mute(chat: &mut State) {
        chat.muted = !chat.muted;
        if chat.muted
            && matches!(chat.stage, Stage::Preparing | Stage::Listening | Stage::Recording | Stage::Recognizing)
        {
            chat.cancel_media();
        }
}
