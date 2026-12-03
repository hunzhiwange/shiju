use desktop_chat_input::input_panel::input_editor::composer_editor;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_muted_text_style,
    settings_text_editor_style,
};
use iced::keyboard::{Key, key::Named};
use iced::widget::{Space, button, column, container, row, text, text_editor};
use iced::{Alignment, Element, Length};
use vw_api_session::session::MAX_SUBAGENT_FOLLOWUP_BYTES;
use vw_gateway_client::{GatewaySubagentStatus, GatewaySubagentSummary};

use super::{Detail, Event, message};
use crate::app::Message;

#[derive(Clone)]
pub enum Action {
    Edit(text_editor::Action),
    Send,
    Interrupt(u64),
}

#[derive(Clone, Copy)]
pub(super) enum RequestKind {
    Followup,
    Interrupt(u64),
}

pub(super) enum Request {
    Followup(String),
    Interrupt(u64),
}

impl Request {
    pub(super) fn kind(&self) -> RequestKind {
        match self {
            Self::Followup(_) => RequestKind::Followup,
            Self::Interrupt(turn) => RequestKind::Interrupt(*turn),
        }
    }
}

impl RequestKind {
    pub(super) fn error_label(self) -> &'static str {
        match self {
            Self::Followup => "无法发送给子智能体",
            Self::Interrupt(_) => "无法中断子智能体",
        }
    }

    fn pending_label(self) -> &'static str {
        match self {
            Self::Followup => "正在发送…",
            Self::Interrupt(_) => "正在中断…",
        }
    }

    fn accepted_label(self) -> &'static str {
        match self {
            Self::Followup => "消息已排入子会话",
            Self::Interrupt(_) => "已请求中断",
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub(super) editor: text_editor::Content,
    pub(super) pending: Option<(u64, RequestKind)>,
    accepted: Option<RequestKind>,
}

impl State {
    pub(super) fn edit(&mut self, action: text_editor::Action) {
        if !self.is_sending() {
            self.editor.perform(action);
            self.accepted = None;
        }
    }

    fn is_sending(&self) -> bool {
        self.pending.is_some_and(|(_, kind)| matches!(kind, RequestKind::Followup))
    }

    pub(super) fn prompt(&self) -> Option<String> {
        let text = self.editor.text();
        let text = text.trim();
        (!text.is_empty() && text.len() <= MAX_SUBAGENT_FOLLOWUP_BYTES).then(|| text.to_owned())
    }

    pub(super) fn finish(&mut self, request: u64, success: bool) -> Option<RequestKind> {
        let (pending, kind) = self.pending?;
        if pending != request {
            return None;
        }
        self.pending = None;
        self.accepted = success.then_some(kind);
        if success && matches!(kind, RequestKind::Followup) {
            self.editor = text_editor::Content::new();
        }
        Some(kind)
    }
}

pub(super) fn view<'a>(
    i18n: I18n,
    detail: &Detail,
    state: &'a State,
    summary: Option<&GatewaySubagentSummary>,
) -> Element<'a, Message> {
    if state.pending.is_none() && summary.is_none() && !detail.summary.failed {
        return Space::new().into();
    }

    let can_followup = summary.is_some_and(|summary| summary.can_followup);
    let can_interrupt =
        summary.filter(|summary| summary.can_interrupt).and_then(|summary| summary.turn);
    let mut content = column![].spacing(8).width(Length::Fill);

    let send_id = detail.scroll.clone();
    let ready = state.pending.is_none();
    let draft = state.editor.text();
    let draft = draft.trim();
    let too_long = draft.len() > MAX_SUBAGENT_FOLLOWUP_BYTES;
    let send = (ready && can_followup && !draft.is_empty() && !too_long)
        .then(|| message(Event::Composer(send_id, Action::Send)));
    if can_followup || !draft.is_empty() {
        let (editor, _) = composer_editor(&state.editor);
        let editor_id = detail.scroll.clone();
        let shortcut = send.clone();
        let editor = editor
            .placeholder(i18n.__("给子智能体发消息…"))
            .wrapping(text::Wrapping::WordOrGlyph)
            .style(settings_text_editor_style)
            .key_binding(move |press| {
                if matches!(press.key, Key::Named(Named::Enter))
                    && (press.modifiers.command() || press.modifiers.control())
                    && matches!(press.status, text_editor::Status::Focused { .. })
                {
                    return shortcut.clone().map(text_editor::Binding::Custom);
                }
                text_editor::Binding::from_key_press(press)
            });
        content = if state.is_sending() {
            content.push(editor)
        } else {
            content.push(editor.on_action(move |action| {
                message(Event::Composer(editor_id.clone(), Action::Edit(action)))
            }))
        };
    }

    let hint = state
        .pending
        .map(|(_, kind)| kind.pending_label())
        .or_else(|| (!can_followup).then_some("此子会话当前无法继续对话"))
        .or_else(|| too_long.then_some("子会话消息过长"))
        .or_else(|| state.accepted.map(RequestKind::accepted_label));
    if let Some(hint) = hint {
        content = content.push(text(i18n.__(hint)).size(12).style(settings_muted_text_style));
    }

    let mut actions = row![Space::new().width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    if let Some(turn) = can_interrupt {
        actions = actions.push(
            button(text(i18n.__("中断当前回复")).size(13))
                .padding([6, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(ready.then(|| {
                    message(Event::Composer(detail.scroll.clone(), Action::Interrupt(turn)))
                })),
        );
    }
    if can_followup {
        let running = summary.is_some_and(|summary| {
            matches!(summary.status, GatewaySubagentStatus::Running | GatewaySubagentStatus::Queued)
        });
        let label = if running { "排队发送" } else { "发送" };
        actions = actions.push(
            button(text(i18n.__(label)).size(13))
                .padding([6, 12])
                .style(primary_action_btn_style)
                .on_press_maybe(send),
        );
    }
    if can_followup || can_interrupt.is_some() {
        content = content.push(actions);
    }
    container(content).width(Length::Fill).padding([7, 12]).into()
}
