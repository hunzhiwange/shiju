use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::{
    composer_icons::ComposerIcon,
    icons::icon_svg,
    input_editor::{EditorState, build_input_editor},
    layout::{self, composer_surface, composer_toolbar},
    send_controls::composer_action_button,
    surface_styles::{BOTTOM_BAR_ICON_SIZE, chat_editor_style},
};
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{Space, container, row, text, text_editor};
use iced::{Element, Length};
use vw_api_session::session::MAX_SUBAGENT_FOLLOWUP_BYTES;
use vw_gateway_client::{GatewaySubagentStatus, GatewaySubagentSummary};

use super::{Detail, Event, composer_context, message};
use crate::app::{App, Message};

#[derive(Clone)]
pub enum Action {
    Input(desktop_chat_input::input_panel::slice_message::Message),
    Context(composer_context::Action),
    #[cfg(not(target_arch = "wasm32"))]
    Voice(desktop_chat_input::input_panel::voice_controls::Event),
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
    pub(super) accepted: Option<RequestKind>,
    pub(super) context: composer_context::State,
}

impl State {
    pub(super) fn is_sending(&self) -> bool {
        self.pending.is_some_and(|(_, kind)| matches!(kind, RequestKind::Followup))
    }

    pub(super) fn prompt(&self) -> Option<String> {
        let text = self.message_text();
        (!text.is_empty() && text.len() <= MAX_SUBAGENT_FOLLOWUP_BYTES).then_some(text)
    }

    fn message_text(&self) -> String {
        use desktop_session::message::chat::session::{
            compose_query_with_attachments, compose_query_with_session_context,
        };
        let query = compose_query_with_session_context(
            &self.editor.text(),
            &self.context.selector.selected_manual_tools(),
            &self.context.selector.selected_manual_skills(),
            &[],
        );
        compose_query_with_attachments(&query, &self.context.files)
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
            self.context.clear_draft();
        }
        Some(kind)
    }
}

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    detail: &Detail,
    state: &'a State,
    summary: Option<&GatewaySubagentSummary>,
) -> Element<'a, Message> {
    if state.pending.is_none() && summary.is_none() && !detail.summary.failed {
        return Space::new().into();
    }

    let can_followup = summary.is_some_and(|summary| summary.can_followup);
    let task_execution = super::execution::is_execution_detail(app, detail);
    let can_interrupt =
        summary.filter(|summary| summary.can_interrupt).and_then(|summary| summary.turn);
    let skin = app.appearance.active_theme_skin.as_ref();
    let chrome =
        crate::app::theme_catalog::resolve_chrome_style_from_skin(skin, &app.appearance.app_theme);
    let send_id = detail.scroll.clone();
    let ready = state.pending.is_none();
    let draft = state.message_text();
    let too_long = draft.len() > MAX_SUBAGENT_FOLLOWUP_BYTES;
    #[cfg(not(target_arch = "wasm32"))]
    let voice_recording = composer_context::recording_child(app, &detail.id);
    #[cfg(target_arch = "wasm32")]
    let voice_recording = false;
    let send = (ready && can_followup && !draft.is_empty() && !too_long && !voice_recording)
        .then(|| message(Event::Composer(send_id, Action::Send)));
    let input = if can_followup || !draft.is_empty() {
        let editor_id = detail.scroll.clone();
        let editor_chrome = chrome.clone();
        let sending = state.is_sending();
        build_input_editor(
            EditorState {
                show_slash_palette: state.context.suggestions.show_slash_palette,
                show_file_search: state.context.suggestions.show_file_search,
                input_editor_id: state.context.editor_id.clone(),
                i18n,
                placeholder: if task_execution { "继续回复…" } else { "给子智能体发消息…" },
                context_menu_position: state.context.input_menu.position,
                context_menu_open: state.context.input_menu.open,
            },
            &state.editor,
            move |theme, _| chat_editor_style(theme, sending, Some(&editor_chrome)),
            false,
        )
        .map(move |action| message(Event::Composer(editor_id.clone(), Action::Input(action))))
    } else {
        Space::new().into()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let (input, voice) =
        composer_context::voice_controls(app, i18n, detail, input, can_followup && ready);

    let hint = state
        .pending
        .map(|(_, kind)| kind.pending_label())
        .or_else(|| (!can_followup).then_some(if task_execution {
            "当前无法继续回复"
        } else {
            "此子会话当前无法继续对话"
        }))
        .or_else(|| too_long.then_some("子会话消息过长"))
        .or_else(|| (!task_execution).then(|| state.accepted.map(RequestKind::accepted_label)).flatten());
    let status: Element<'_, Message> = match hint {
        Some(hint) => {
            text(i18n.__(hint)).size(12).width(Length::Fill).style(settings_muted_text_style).into()
        }
        None => Space::new().width(Length::Fill).into(),
    };
    let mut actions = row![];
    if can_followup && ready {
        actions = actions.push(composer_context::toolbar(app, i18n, detail, &state.context));
    }
    actions = actions.push(status);
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(voice) = voice {
        actions = actions.push(voice);
    }
    if let Some(turn) = can_interrupt {
        actions = actions.push(composer_action_button(
            icon_svg(Icon::Square, BOTTOM_BAR_ICON_SIZE),
            i18n.__("中断当前回复"),
            ready.then(|| message(Event::Composer(detail.scroll.clone(), Action::Interrupt(turn)))),
        ));
    }
    if can_followup {
        let running = summary.is_some_and(|summary| {
            matches!(summary.status, GatewaySubagentStatus::Running | GatewaySubagentStatus::Queued)
        });
        let (icon, label) = if running {
            (icon_svg(Icon::ListUl, BOTTOM_BAR_ICON_SIZE), "排队发送")
        } else {
            (ComposerIcon::Send.svg(BOTTOM_BAR_ICON_SIZE), "发送消息")
        };
        actions = actions.push(composer_action_button(icon, i18n.__(label), send));
    }
    let content = layout::content(layout::Content {
        attachment_strip: composer_context::attachment_strip(i18n, detail, &state.context),
        file_refs: composer_context::file_references(i18n, detail, state),
        task_mode_form: None,
        input,
        bottom_bar: composer_toolbar(actions).width(Length::Fill).into(),
        context_card: composer_context::selected_context(
            app,
            i18n,
            detail,
            &state.context,
            &chrome,
        ),
        todo_panel: None,
        queue_panel: None,
    });
    let content = composer_context::with_suggestions(app, i18n, detail, &state.context, content);

    let background = skin.and_then(|skin| {
        let path = skin.chat_input_path.as_deref()?;
        let fit = crate::app::theme_catalog::PanelImageFit::parse(
            skin.chrome.chat_input_image_fit.as_deref(),
        )
        .unwrap_or_default();
        Some((path, fit))
    });
    container(composer_surface(content, None, false, chrome, background))
        .width(Length::Fill)
        .padding([7, 10])
        .into()
}
