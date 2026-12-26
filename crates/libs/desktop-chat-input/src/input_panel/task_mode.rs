
use iced::widget::scrollable;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg;
use iced::widget::{Space, button, column, container, row, text, text_input};
use iced::{Alignment, Element, Length, Theme};

use desktop_assets::assets::Icon;
use super::icons::{acp_agent_icon, icon_svg};
use super::styles::{
    popover_style, selectable_list_button_style, selector_chevron_color, selector_label_font,
    selector_pill_button_style, selector_text_color,
};
use desktop_ui_controls::overlays::AboveOverlay;
use desktop_settings_providers::state::ProviderModelsSummary;
use desktop_session::message::chat::input::task_mode::TaskPicker;
pub use desktop_session::message::chat::native::{NativeReply, NativeScope};
use super::execution_model_picker as picker;
use vw_api_acp_model::acp_model_source::AcpModelSourceCapability;
pub const PICKER_ID: &str = "chat-task-model";
#[derive(Debug, Clone)]
pub enum PickerEvent {
    Action(picker::Action),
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
 PriorityChanged(String), Picker(picker::Action),
 ExecutorChanged(Option<String>),
 ToggleExecutorPopover, CloseExecutorPopover,
 None, Copy(String), Append(String), OpenUrl(String),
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
 pub expanded: bool,
 pub picker: Option<&'a TaskPicker>,
}
use vw_api_chat_identity::ReasoningEffortDto;

use desktop_ui_controls::system_settings_common::help::settings_hover_help_label;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE,
    settings_field_label, settings_section_content,
    settings_text_input_style,
};

const ACP_SELECTOR_MAX_HEIGHT: f32 = 240.0;
const ACP_SELECTOR_SCROLLBAR_WIDTH: f32 = 4.0;
const ACP_SELECTOR_LIST_RIGHT_PADDING: f32 = 7.0;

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
    let context = picker_context(input.providers, input.default_model, task_mode_executor.as_deref(), state.sources.as_deref());
    let picker = picker::Picker::for_task(state, task_mode_model, task_mode_reasoning_effort);
    let model_control = picker.view(context, i18n, PICKER_ID).map(Message::Picker);

    let model_row = row![
        settings_field_label(input.i18n.__("大模型")),
        Space::new().width(Length::Fill),
        model_control
    ]
    .align_y(Alignment::Center)
    .spacing(10);


    let effective_acp_agent = task_mode_executor.clone();
    let selected_for_default = effective_acp_agent.is_none();
    let selected_for_popover = effective_acp_agent.clone();
    let label = effective_acp_agent
        .as_deref()
        .unwrap_or_else(|| input.i18n.__("ACP 智能体"))
        .to_string();
    let highlight_toggle = input.expanded || effective_acp_agent.is_some();

    let executor_toggle = button(
        row![
            acp_agent_icon(
                effective_acp_agent
                    .as_deref()
                    .unwrap_or_else(
                        || input.i18n.__("ACP 智能体")
                    ),
                14.0
            ),
            text(label).size(13).font(selector_label_font()).style(move |theme: &Theme| {
                iced::widget::text::Style {
                    color: Some(selector_text_color(theme, highlight_toggle)),
                }
            }),
            icon_svg(Icon::ChevronDown, 14.0).style(move |theme: &Theme, _| svg::Style {
                color: Some(selector_chevron_color(theme, highlight_toggle)),
            })
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .style(move |theme: &Theme, status| selector_pill_button_style(theme, status, highlight_toggle))
    .padding([6, 12])
    .height(38)
    .on_press(Message::ToggleExecutorPopover);

    let executor_pop_content: Element<'_, Message> = {
        let mut executor_list = column![].spacing(4);

        let default_check: Element<'_, Message> = if selected_for_default {
            icon_svg(Icon::Check, 14.0).into()
        } else {
            Space::new().width(Length::Fixed(14.0)).into()
        };

        let default_btn = button(
            row![
                acp_agent_icon("ACP 智能体", 14.0),
                text(input.i18n.__("ACP 智能体")).size(13),
                Space::new().width(Length::Fill),
                default_check
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .height(36)
        .width(Length::Fill)
        .style(move |theme: &Theme, status: iced::widget::button::Status| {
            selectable_list_button_style(theme, status, selected_for_default)
        })
        .on_press(Message::ExecutorChanged(None));

        executor_list = executor_list.push(default_btn);

        for agent in input.agents.iter().cloned() {
            let selected = selected_for_popover.as_ref() == Some(&agent);
            let check: Element<'_, Message> = if selected {
                icon_svg(Icon::Check, 14.0).into()
            } else {
                Space::new().width(Length::Fixed(14.0)).into()
            };

            let agent_for_press = agent.clone();

            let select_btn = button(
                row![
                    acp_agent_icon(&agent, 14.0),
                    text(agent).size(13),
                    Space::new().width(Length::Fill),
                    check
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .height(36)
            .width(Length::Fill)
            .style(move |theme: &Theme, status: iced::widget::button::Status| {
                selectable_list_button_style(theme, status, selected)
            })
            .on_press(Message::ExecutorChanged(Some(
                agent_for_press,
            )));

            executor_list = executor_list.push(select_btn);
        }

        container(
            scrollable(container(executor_list).padding(iced::Padding {
                top: 0.0,
                right: ACP_SELECTOR_LIST_RIGHT_PADDING,
                bottom: 0.0,
                left: 7.0,
            }))
            .id(iced::widget::Id::new("input_panel_task_mode_executor_scroll"))
            .direction(Direction::Vertical(
                Scrollbar::new()
                    .width(ACP_SELECTOR_SCROLLBAR_WIDTH)
                    .scroller_width(ACP_SELECTOR_SCROLLBAR_WIDTH),
            ))
            .height(Length::Shrink),
        )
        .style(popover_style)
        .max_height(ACP_SELECTOR_MAX_HEIGHT)
        .padding(8)
        .width(Length::Fixed(180.0))
        .into()
    };

    let executor_btn: Element<'_, Message> =
        AboveOverlay::new(executor_toggle, executor_pop_content)
            .show(input.expanded)
            .block_background_events(true)
            .gap(6.0)
            .on_close(Message::CloseExecutorPopover)
            .into();

    let executor_row = row![
        settings_field_label(input.i18n.__("ACP 智能体")),
        Space::new().width(Length::Fill),
        executor_btn
    ]
    .align_y(Alignment::Center);

    let form = column![priority_row, model_row, executor_row]
        .spacing(6)
        .width(Length::Fill);

    settings_section_content(form).padding([12, 0]).into()
}
