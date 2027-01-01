use crate::state::CustomProviderModelTab;
use crate::view_message as message;
use crate::view_message::{Message, SettingsMessage};
use crate::view_style::ViewStyle;
use desktop_assets::assets::Icon;
use desktop_i18n::settings_models::connection_text::text as connection_text;
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{button, checkbox, column, container, responsive, row, text, tooltip};
use iced::{Alignment, Background, Element, Length, Theme};
use std::borrow::Cow;
const MODALITIES: [&str; 5] = ["text", "image", "audio", "video", "pdf"];
const REASONING_EFFORTS: [(&str, &str); 7] = [
    ("none", "无推理"),
    ("minimal", "最低"),
    ("low", "低"),
    ("medium", "中"),
    ("high", "高"),
    ("xhigh", "极高"),
    ("max", "最大"),
];

pub fn custom_modal_card_style(theme: &Theme) -> container::Style {
    let mut style = settings_modal_card_style(theme);
    if let Some(Background::Color(color)) = &mut style.background {
        color.a = 1.0;
    }
    style
}

pub fn custom_segment_style(
    theme: &Theme,
    status: button::Status,
    is_active: bool,
) -> button::Style {
    let mut style = settings_segment_button_style(theme, status, is_active);
    if is_active {
        style.text_color = theme.palette().text;
    }
    style
}

pub fn stacked_field_row<'a, M: 'a>(
    label: impl Into<Element<'a, M>>,
    control: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    container(column![label.into(), control.into()].spacing(6))
        .padding([14, 0])
        .width(Length::Fill)
        .into()
}

fn control_icon_button<'a>(
    icon: Icon,
    tip: &'a str,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let enabled = on_press.is_some();
    let svg_icon = icon_svg(icon, 16.0).style(move |theme: &Theme, _| iced::widget::svg::Style {
        color: Some(if enabled {
            theme.palette().text
        } else {
            theme.palette().text.scale_alpha(0.48)
        }),
    });
    let btn = button(container(svg_icon).center_x(Length::Fill).center_y(Length::Fill))
        .width(Length::Fixed(SETTINGS_CONTROL_HEIGHT))
        .height(Length::Fixed(SETTINGS_CONTROL_HEIGHT))
        .padding(0)
        .style(rounded_action_btn_style)
        .on_press_maybe(on_press);

    tooltip(btn, container(text(tip).size(12)).padding([6, 10]), tooltip::Position::Bottom)
        .gap(6)
        .padding(0)
        .style(tooltip_dark_style)
        .snap_within_viewport(true)
        .into()
}

fn model_context_scale_row<'a>(
    style: ViewStyle<'a>,
    mm: &'a crate::state::CustomProviderModelModalState,
) -> Element<'a, Message> {
    let locale = style.locale;
    let can_scale = mm.scaled_limits().is_some();
    let can_reset = mm.can_reset_limits();
    let controls = row![
        settings_text_input(connection_text(locale, "目标上下文（token）"), &mm.context_target)
            .width(Length::Fixed(210.0))
            .on_input(|value| {
                Message::Settings(SettingsMessage::CustomProviderModelContextTargetChanged(value))
            })
            .on_submit_maybe(
                can_scale.then_some(Message::Settings(
                    SettingsMessage::CustomProviderModelShrinkContext
                )),
            ),
        control_icon_button(
            Icon::Sliders,
            connection_text(locale, "同步调整"),
            can_scale
                .then_some(Message::Settings(SettingsMessage::CustomProviderModelShrinkContext)),
        ),
        control_icon_button(
            Icon::ArrowCounterClockwise,
            connection_text(locale, "重置"),
            can_reset.then_some(Message::Settings(SettingsMessage::CustomProviderModelResetLimits)),
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();
    stacked_field_row(
        text(connection_text(
            locale,
            "输入目标上下文值（至少 2 token），按比例同步调整最大输入和输出。",
        ))
        .size(12)
        .style(settings_muted_text_style),
        controls,
    )
}

pub(crate) fn batch_shrink_context_row<'a>(
    style: ViewStyle<'a>,
    target: &str,
    affected: usize,
) -> Element<'a, Message> {
    let locale = style.locale;
    let mut caption = connection_text(locale, "批量缩小上下文").to_owned();
    if !target.is_empty() {
        caption.push_str(&format!(
            " ({})",
            desktop_i18n::settings_models::model_count(locale, affected)
        ));
    }
    let controls = row![
        settings_text_input(connection_text(locale, "目标上下文（token）"), target)
            .width(Length::Fixed(210.0))
            .on_input(|value| {
                Message::Settings(SettingsMessage::CustomProviderModelsContextTargetChanged(value))
            }),
        button(container(text(caption).size(14)).center_y(Length::Fill))
            .height(Length::Fixed(SETTINGS_CONTROL_HEIGHT))
            .on_press_maybe(
                (affected > 0).then_some(Message::Settings(
                    SettingsMessage::CustomProviderModelsShrinkContext
                )),
            )
            .padding([0, 12])
            .style(rounded_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();
    stacked_field_row(
        text(connection_text(
            locale,
            "对当前提供商的所有模型生效，含已禁用模型。仅缩小超过目标的已知窗口，按比例调整输入和输出。",
        ))
        .size(12)
        .style(settings_muted_text_style),
        controls,
    )
}

fn text_row_with_help<'a>(
    style: ViewStyle<'a>,
    label: &'a str,
    description: impl Into<Cow<'a, str>>,
    placeholder: &'a str,
    value: &'a str,
    on_input: fn(String) -> SettingsMessage,
) -> Element<'a, Message> {
    responsive_field_with_help(style, label, description, move || {
        settings_text_input(placeholder, value)
            .on_input(move |value| Message::Settings(on_input(value)))
            .width(Length::Fill)
    })
}

pub(crate) fn responsive_field_with_help<'a, Control>(
    style: ViewStyle<'a>,
    label: &'a str,
    description: impl Into<Cow<'a, str>>,
    control: impl Fn() -> Control + 'a,
) -> Element<'a, Message>
where
    Control: Into<Element<'a, Message>>,
{
    responsive_field(description, control, move |description, wide| {
        let label = style.field_label(label, description);
        if wide { label.width(Length::Fill).wrap().into() } else { label.wrap().into() }
    })
}
pub fn responsive_field<'a, M: Clone + 'a, Control>(
    description: impl Into<Cow<'a, str>>,
    control: impl Fn() -> Control + 'a,
    help_label: impl Fn(Cow<'a, str>, bool) -> Element<'a, M> + 'a,
) -> Element<'a, M>
where
    Control: Into<Element<'a, M>>,
{
    let description = description.into();
    responsive(move |size| {
        let control = control().into();
        if size.width >= 600.0 {
            settings_flexible_row_with_label(help_label(description.clone(), true), 460.0, control)
                .padding([6, 0])
                .into()
        } else {
            column![help_label(description.clone(), false), control]
                .spacing(6)
                .width(Length::Fill)
                .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

fn modality_checked(values: Option<&Vec<String>>, modality: &str) -> bool {
    values.map(|values| values.iter().any(|value| value == modality)).unwrap_or(modality == "text")
}

fn effective_capability(
    override_value: Option<bool>,
    inherited: Option<&crate::state::ModelCapabilityDefaults>,
    inherited_value: impl FnOnce(&crate::state::ModelCapabilityDefaults) -> bool,
    default: bool,
) -> bool {
    override_value.or_else(|| inherited.map(inherited_value)).unwrap_or(default)
}

fn capability_checkbox(
    checked: bool,
    label: &'static str,
    on_toggle: impl Fn(bool) -> Message + 'static,
) -> Element<'static, Message> {
    checkbox(checked).label(label).on_toggle(on_toggle).style(settings_checkbox_style).into()
}

fn model_tab_button(
    label: &'static str,
    tab: CustomProviderModelTab,
    active_tab: CustomProviderModelTab,
) -> Element<'static, Message> {
    settings_tab_button(
        label,
        tab == active_tab,
        Some(Message::Settings(message::SettingsMessage::CustomProviderModelTabSelected(tab))),
    )
    .into()
}

pub fn modal_card<'a>(
    mm: &'a crate::state::CustomProviderModelModalState,
    error: Option<&'a desktop_i18n::settings_models::messages::Feedback>,
    style: ViewStyle<'a>,
) -> (Message, Element<'a, Message>) {
    let close_message = Message::Settings(message::SettingsMessage::CustomProviderModelClose);
    let close_btn = settings_close_button(close_message.clone());

    let title = if mm.edit_index.is_some() {
        connection_text(style.locale, "编辑模型")
    } else {
        connection_text(style.locale, "添加模型")
    };

    let id_row = text_row_with_help(
        style,
        connection_text(style.locale, "模型 ID"),
        connection_text(style.locale, "用于请求 provider 的真实 model_id。"),
        connection_text(style.locale, "例如 gpt-4o-mini"),
        &mm.model_id,
        SettingsMessage::CustomProviderModelModalIdChanged,
    );

    let name_row = text_row_with_help(
        style,
        connection_text(style.locale, "显示名称"),
        connection_text(style.locale, "仅影响 UI 展示，可留空回退为 model_id。"),
        connection_text(style.locale, "可选"),
        &mm.display_name,
        SettingsMessage::CustomProviderModelModalNameChanged,
    );

    let family_row = text_row_with_help(
        style,
        connection_text(style.locale, "模型家族"),
        connection_text(style.locale, "可选 family 元数据，用于区分同一厂商的模型系列。"),
        connection_text(style.locale, "例如 qwen、gpt、claude"),
        &mm.family,
        SettingsMessage::CustomProviderModelModalFamilyChanged,
    );

    let empty_limit = connection_text(style.locale, "留空使用默认值");
    let input_example = connection_text(style.locale, "例如 200000。");
    let output_example = connection_text(style.locale, "例如 4096。");
    let context_description =
        connection_text(style.locale, "总上下文窗口；留空时沿用内置基线或安全默认值。");
    let input_description =
        connection_text(style.locale, "最大输入窗口；留空时沿用内置基线或安全默认值。");
    let output_description =
        connection_text(style.locale, "最大输出窗口；0 可表示该模型不产生文本输出。");
    let context_limit_row = text_row_with_help(
        style,
        connection_text(style.locale, "上下文限制（token）"),
        format!("{context_description} {input_example}"),
        empty_limit,
        &mm.context_limit,
        SettingsMessage::CustomProviderModelModalContextLimitChanged,
    );
    let input_limit_row = text_row_with_help(
        style,
        connection_text(style.locale, "最大输入（token）"),
        format!("{input_description} {input_example}"),
        empty_limit,
        &mm.input_limit,
        SettingsMessage::CustomProviderModelModalInputLimitChanged,
    );
    let output_limit_row = text_row_with_help(
        style,
        connection_text(style.locale, "最大输出（token）"),
        format!("{output_description} {output_example}"),
        empty_limit,
        &mm.output_limit,
        SettingsMessage::CustomProviderModelModalOutputLimitChanged,
    );

    let reasoning_enabled = effective_capability(
        mm.reasoning,
        mm.inherited_capabilities.as_ref(),
        |capabilities| capabilities.reasoning,
        false,
    );
    let reasoning =
        capability_checkbox(reasoning_enabled, connection_text(style.locale, "推理"), |value| {
            Message::Settings(message::SettingsMessage::CustomProviderModelModalReasoningChanged(
                value,
            ))
        });
    let tool_call = capability_checkbox(
        effective_capability(
            mm.tool_call,
            mm.inherited_capabilities.as_ref(),
            |capabilities| capabilities.tool_call,
            true,
        ),
        connection_text(style.locale, "工具调用"),
        |value| {
            Message::Settings(message::SettingsMessage::CustomProviderModelModalToolCallChanged(
                value,
            ))
        },
    );
    let temperature = capability_checkbox(
        effective_capability(
            mm.temperature,
            mm.inherited_capabilities.as_ref(),
            |capabilities| capabilities.temperature,
            false,
        ),
        connection_text(style.locale, "温度"),
        |value| {
            Message::Settings(message::SettingsMessage::CustomProviderModelModalTemperatureChanged(
                value,
            ))
        },
    );
    let attachment = capability_checkbox(
        effective_capability(
            mm.attachment,
            mm.inherited_capabilities.as_ref(),
            |capabilities| capabilities.attachment,
            false,
        ),
        connection_text(style.locale, "附件"),
        |value| {
            Message::Settings(message::SettingsMessage::CustomProviderModelModalAttachmentChanged(
                value,
            ))
        },
    );
    let interleaved = capability_checkbox(
        effective_capability(
            mm.interleaved,
            mm.inherited_capabilities.as_ref(),
            |capabilities| capabilities.interleaved,
            false,
        ),
        connection_text(style.locale, "交错输入输出"),
        |value| {
            Message::Settings(message::SettingsMessage::CustomProviderModelModalInterleavedChanged(
                value,
            ))
        },
    );
    let field_help = |label, description| {
        let label = connection_text(style.locale, label);
        style.field_label(label, connection_text(style.locale, description)).wrap()
    };
    let capabilities_row = stacked_field_row(
        field_help("能力", "未显式设置时沿用基线；新模型默认支持文本和工具调用。"),
        row![reasoning, tool_call, temperature, attachment, interleaved]
            .spacing(14)
            .align_y(Alignment::Center)
            .wrap(),
    );

    let input_modality_checks = MODALITIES.into_iter().map(|modality| {
        let inherited =
            mm.inherited_capabilities.as_ref().map(|capabilities| &capabilities.input_modalities);
        let checked = modality_checked(mm.input_modalities.as_ref().or(inherited), modality);
        let modality = modality.to_string();
        checkbox(checked)
            .label(
                desktop_i18n::settings_models::modality_label(style.locale, &modality).to_string(),
            )
            .on_toggle(move |value| {
                Message::Settings(
                    message::SettingsMessage::CustomProviderModelModalInputModalityToggled(
                        modality.clone(),
                        value,
                    ),
                )
            })
            .style(settings_checkbox_style)
            .into()
    });
    let output_modality_checks = MODALITIES.into_iter().map(|modality| {
        let inherited =
            mm.inherited_capabilities.as_ref().map(|capabilities| &capabilities.output_modalities);
        let checked = modality_checked(mm.output_modalities.as_ref().or(inherited), modality);
        let modality = modality.to_string();
        checkbox(checked)
            .label(
                desktop_i18n::settings_models::modality_label(style.locale, &modality).to_string(),
            )
            .on_toggle(move |value| {
                Message::Settings(
                    message::SettingsMessage::CustomProviderModelModalOutputModalityToggled(
                        modality.clone(),
                        value,
                    ),
                )
            })
            .style(settings_checkbox_style)
            .into()
    });
    let modalities_row = column![
        stacked_field_row(
            field_help("输入模态", "选择 provider 接受的输入类型；留空时按文本模型默认值处理。"),
            row(input_modality_checks).spacing(12).align_y(Alignment::Center).wrap(),
        ),
        settings_divider(),
        stacked_field_row(
            field_help("输出模态", "选择 provider 返回的输出类型；留空时按文本模型默认值处理。"),
            row(output_modality_checks).spacing(12).align_y(Alignment::Center).wrap(),
        ),
    ]
    .spacing(0);

    let info_tab = column![
        style.group_heading(
            connection_text(style.locale, "模型信息"),
            connection_text(style.locale, "模型 ID 会直接用于请求；显示名称和家族仅用于元数据。")
        ),
        settings_group_card(
            column![id_row, settings_divider(), name_row, settings_divider(), family_row]
                .spacing(0),
        ),
    ]
    .spacing(16);
    let limits_tab = column![
        style.group_heading(
            connection_text(style.locale, "限制"),
            connection_text(
                style.locale,
                "空值明确表示沿用内置基线或安全默认值，数值单位为 token。"
            )
        ),
        settings_group_card(
            column![
                context_limit_row,
                settings_divider(),
                input_limit_row,
                settings_divider(),
                output_limit_row,
                settings_divider(),
                model_context_scale_row(style, mm),
            ]
            .spacing(0),
        ),
    ]
    .spacing(16);
    let effort_checks = REASONING_EFFORTS.into_iter().map(|(effort, label)| {
        let inherited =
            mm.inherited_capabilities.as_ref().map(|capabilities| &capabilities.reasoning_efforts);
        let checked = mm
            .reasoning_efforts
            .as_ref()
            .or(inherited)
            .is_some_and(|values| values.iter().any(|value| value == effort));
        let effort = effort.to_string();
        checkbox(checked)
            .label(connection_text(style.locale, label).to_string())
            .on_toggle(move |value| {
                Message::Settings(
                    message::SettingsMessage::CustomProviderModelModalReasoningEffortToggled(
                        effort.clone(),
                        value,
                    ),
                )
            })
            .style(settings_checkbox_style)
            .into()
    });
    let mut capabilities_items: Vec<Element<'_, Message>> = vec![capabilities_row];
    if reasoning_enabled {
        let reasoning_efforts_row = stacked_field_row(
            field_help(
                "推理档位",
                "选择模型支持的推理强度档位；留空时按内置规则识别。未指定强度时使用最低档。",
            ),
            row(effort_checks).spacing(12).align_y(Alignment::Center).wrap(),
        );
        capabilities_items.push(settings_divider().into());
        capabilities_items.push(reasoning_efforts_row);
    }
    capabilities_items.push(settings_divider().into());
    capabilities_items.push(modalities_row.into());
    let capabilities_tab = column![
        style.group_heading(
            connection_text(style.locale, "能力与模态"),
            connection_text(style.locale, "只保存用户显式设置的覆盖，保持自动发现模型的其它配置。")
        ),
        settings_group_card(column(capabilities_items).spacing(0)),
    ]
    .spacing(16);

    let tabs = settings_tab_row([
        model_tab_button(
            connection_text(style.locale, "模型信息"),
            CustomProviderModelTab::Info,
            mm.active_tab,
        ),
        model_tab_button(
            connection_text(style.locale, "限制"),
            CustomProviderModelTab::Limits,
            mm.active_tab,
        ),
        model_tab_button(
            connection_text(style.locale, "能力与模态"),
            CustomProviderModelTab::Capabilities,
            mm.active_tab,
        ),
    ])
    .wrap();

    let body: Element<'_, Message> = match mm.active_tab {
        CustomProviderModelTab::Info => info_tab.into(),
        CustomProviderModelTab::Limits => limits_tab.into(),
        CustomProviderModelTab::Capabilities => capabilities_tab.into(),
    };

    let mut header = column![
        settings_modal_header(
            style
                .help_label(
                    title,
                    text(title).size(20),
                    connection_text(style.locale, "填写模型 ID 和展示名称。"),
                )
                .wrap(),
            close_btn,
        ),
        tabs,
    ]
    .spacing(12);
    if let Some(error) = error {
        header = header.push(settings_error_banner(error.display(style.locale)));
    }

    let actions = row![
        button(text(connection_text(style.locale, "取消")))
            .on_press(close_message.clone())
            .padding([8, 14])
            .style(rounded_action_btn_style),
        button(text(connection_text(style.locale, "保存")))
            .on_press(Message::Settings(message::SettingsMessage::CustomProviderModelModalSave))
            .padding([8, 14])
            .style(primary_action_btn_style),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .wrap()
    .align_x(iced::alignment::Horizontal::Right);

    let card = settings_modal_layout(header, body, Some(actions.into()))
        .style(custom_modal_card_style)
        .width(840)
        .height(680);
    (close_message, card.into())
}

pub fn view_overlays<'a, M: Clone + 'a>(
    modal: Option<&'a crate::state::CustomProviderModelModalState>,
    error: Option<&'a desktop_i18n::settings_models::messages::Feedback>,
    style: ViewStyle<'a>,
    dialog: Element<'a, M>,
    map_message: impl Fn(Message) -> M + Clone + 'a,
) -> Element<'a, M> {
    let Some(modal) = modal else {
        return dialog;
    };
    let (close, card) = modal_card(modal, error, style);
    settings_modal_overlay(Some(dialog), map_message(close), card.map(map_message))
}

#[cfg(test)]
#[path = "custom_model_modal_tests.rs"]
mod tests;
