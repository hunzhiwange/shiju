use super::agent_models::Agents;
use super::execution_model_picker as picker;
use desktop_chat_tools::tool_selector::{AgentChoice, AgentPresentation};
use desktop_session::message::chat::input::task_mode::TaskPicker;
pub use desktop_session::message::chat::native::{NativeReply, NativeScope};
use desktop_settings_providers::state::ProviderModelsSummary;
use iced::widget::{Space, column, row, text_input};
use iced::{Alignment, Element, Length, Theme};
use vw_api_acp_model::acp_model_source::AcpModelSourceCapability;
pub const PICKER_ID: &str = "chat-task-model";
#[derive(Debug, Clone)]
pub enum PickerEvent {
    Action(picker::Action),
    SearchAgents(String),
    Sources(NativeScope, u64, Result<Vec<AcpModelSourceCapability>, ()>),
    Loaded(NativeReply),
}

pub fn picker_context<'a>(providers: &'a [ProviderModelsSummary], default_model: Option<&'a str>,
    executor: Option<&'a str>, sources: Option<&'a [AcpModelSourceCapability]>) -> picker::Context<'a> {
    picker::Context {
        agent: match executor {
            Some(backend) => picker::Agent::Acp { backend, sources },
            None => picker::Agent::ShiJu { default_model },
        },
        catalog: picker::Catalog::Ready(providers),
    }
}

#[cfg(test)]
#[path = "task_mode_native_tests.rs"]
mod native_tests;

#[derive(Debug, Clone)]
pub enum Message {
    PriorityChanged(String),
    Picker(picker::Action),
    ExecutorChanged(Option<String>),
    SearchAgents(String),
    None,
    Copy(String),
    Append(String),
    OpenUrl(String),
    Selection { session_id: String, message_idx: usize, text_idx: usize, text: Option<String> },
}
impl desktop_chat_view::message_view::markdown_selection::SelectionMessage for Message {
 fn none() -> Self { Self::None }
 fn copy(text: String) -> Self { Self::Copy(text) }
 fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
 use desktop_ui_controls::text_editor_context_menu::TextContextEffect as Effect;
 match effect { Effect::Copy(text) => Self::Copy(text), Effect::Append(text) => Self::Append(text), Effect::OpenUrl(url) => Self::OpenUrl(url) }
 }
 fn selection(session_id: String, message_idx: usize, text_idx: usize, text: Option<String>) -> Self { Self::Selection { session_id, message_idx, text_idx, text } }
}
pub struct Input<'a> {
 pub i18n: desktop_i18n::I18n,
 pub theme: &'a Theme,
 pub default_model: Option<&'a str>,
 pub providers: &'a [ProviderModelsSummary],
 pub agents: &'a [String],
 pub picker: Option<&'a TaskPicker>,
}
use vw_api_chat_identity::ReasoningEffortDto;

use desktop_ui_controls::system_settings_common::help::settings_hover_help_label;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE,
    settings_field_label, settings_section_content,
    settings_text_input_style,
};

pub fn task_mode_form<'a>(
    input: Input<'a>,
    task_mode_enabled: bool,
    task_mode_priority: &str,
    task_mode_model: &str,
    task_mode_executor: Option<String>,
    task_mode_reasoning_effort: Option<ReasoningEffortDto>,
) -> Element<'a, Message> {
    if !task_mode_enabled {
        return Space::new().into();
    }

    let i18n = input.i18n;
    let priority_label = i18n.__("优先级");
    let priority_input = text_input("", task_mode_priority)
        .on_input(Message::PriorityChanged)
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fixed(180.0));

    let priority_row = row![
        settings_hover_help_label(settings_field_label(priority_label), desktop_chat_view::message_view::markdown_selection::selectable_titled_text(priority_label, i18n.__("数字越小越优先"), Some(input.theme.palette().text), i18n)),
        Space::new().width(Length::Fill),
        priority_input
    ]
    .align_y(Alignment::Center)
    .spacing(10);

    let fallback = TaskPicker::default();
    let state = input.picker.unwrap_or(&fallback);
    let sources = state.sources.as_deref().or_else(|| {
        (state.open && state.loading.is_none()).then_some(&[] as &[AcpModelSourceCapability])
    });
    let context = picker_context(
        input.providers,
        input.default_model,
        task_mode_executor.as_deref(),
        sources,
    );
    let picker = picker::Picker::for_task(state, task_mode_model, task_mode_reasoning_effort);
    let missing = task_mode_executor.as_ref().filter(|current| !input.agents.contains(current));
    let choices =
        std::iter::once(None).chain(input.agents.iter().chain(missing).map(Some)).map(|backend| {
            AgentChoice {
                key: backend.cloned().unwrap_or_else(|| "main".into()),
                label: backend.cloned().unwrap_or_else(|| i18n.__("识矩原生").into()),
                presentation: AgentPresentation { backend: backend.cloned(), ..Default::default() },
                selected: task_mode_executor.as_ref() == backend,
                on_pick: Some(Message::ExecutorChanged(backend.cloned())),
            }
        });
    let model_control = picker.view_with_agents(
        context,
        i18n,
        PICKER_ID,
        Some(Agents::new(choices).search(&state.agent_query, Message::SearchAgents)),
        Message::Picker,
    );

    let model_row = row![
        settings_field_label(input.i18n.__("大模型")),
        Space::new().width(Length::Fill),
        model_control
    ]
    .align_y(Alignment::Center)
    .spacing(10);

    let form = column![priority_row, model_row].spacing(6).width(Length::Fill);

    settings_section_content(form).padding([12, 0]).into()
}
