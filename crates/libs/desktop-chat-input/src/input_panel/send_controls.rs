use iced::widget::svg;
use iced::widget::tooltip::Position;
use iced::widget::{Space, button, container, row, text, tooltip};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use super::composer_icons::ComposerIcon;
use super::icons::icon_svg;
use super::send_message::Message;
use super::surface_styles::{
    BOTTOM_BAR_CHEVRON_ICON_SIZE, BOTTOM_BAR_ICON_BUTTON_SIZE, BOTTOM_BAR_ICON_SIZE, popover_style,
    round_icon_button_style, selectable_list_button_style, selector_chevron_color,
    selector_label_font, selector_pill_button_style, selector_text_color, square_icon_button_style,
    tooltip_dark_style,
};
use desktop_assets::assets::Icon;
use desktop_session::message::chat::request::ChatSendBehavior;
use desktop_ui_controls::overlays::AboveOverlay;
use desktop_ui_controls::system_settings_common::styles::settings_segment_button_style;
use vw_api_chat_identity::ReasoningEffortDto;

const MAIN_SEND_BUTTON_SIZE: f32 = BOTTOM_BAR_ICON_BUTTON_SIZE;
const MAIN_SEND_ICON_SIZE: f32 = BOTTOM_BAR_ICON_SIZE;
const SECONDARY_BUTTON_SIZE: f32 = BOTTOM_BAR_ICON_BUTTON_SIZE;
const SECONDARY_ICON_SIZE: f32 = BOTTOM_BAR_ICON_SIZE;
const SEND_MODE_ICON_SIZE: f32 = BOTTOM_BAR_CHEVRON_ICON_SIZE;

pub fn permission_access_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    enabled: bool,
    active: bool,
) -> iced::widget::button::Style {
    if !active {
        return square_icon_button_style(theme, status, enabled);
    }

    let is_dark = is_dark_theme(theme);
    let background = match status {
        iced::widget::button::Status::Pressed => {
            if is_dark {
                Color::from_rgba8(226, 230, 238, 1.0)
            } else {
                Color::from_rgba8(9, 11, 16, 1.0)
            }
        }
        iced::widget::button::Status::Hovered => {
            if is_dark {
                Color::WHITE
            } else {
                Color::from_rgba8(26, 30, 38, 1.0)
            }
        }
        _ => prominent_action_background(theme),
    };
    let border_color = if is_dark {
        Color::from_rgba8(255, 255, 255, 0.22)
    } else {
        Color::from_rgba8(15, 18, 24, 0.14)
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 10.0.into(), width: 1.0, color: border_color },
        text_color: prominent_action_foreground(theme),
        shadow: iced::Shadow {
            color: if is_dark {
                Color::BLACK.scale_alpha(0.22)
            } else {
                Color::from_rgb8(15, 23, 42).scale_alpha(0.10)
            },
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn is_dark_theme(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

use desktop_theme::chat_skin::{ChatSkinKind, chat_skin_kind};

pub fn prominent_action_background(theme: &Theme) -> Color {
    match chat_skin_kind(theme) {
        Some(ChatSkinKind::Wechat) => Color::from_rgb8(0x07, 0xc1, 0x60),
        Some(ChatSkinKind::Qq2009) => Color::from_rgb8(0x16, 0x8e, 0xe8),
        Some(ChatSkinKind::WindowsXpClassic) => {
            if is_dark_theme(theme) {
                Color::from_rgb8(0x3a, 0x3e, 0x48)
            } else {
                Color::from_rgb8(0xd4, 0xd0, 0xc8)
            }
        }
        None => {
            if is_dark_theme(theme) {
                Color::from_rgba8(248, 249, 252, 1.0)
            } else {
                Color::from_rgba8(15, 18, 24, 1.0)
            }
        }
    }
}

pub fn prominent_action_foreground(theme: &Theme) -> Color {
    match chat_skin_kind(theme) {
        Some(ChatSkinKind::Wechat | ChatSkinKind::Qq2009) => Color::WHITE,
        Some(ChatSkinKind::WindowsXpClassic) => {
            if is_dark_theme(theme) {
                Color::from_rgb8(0xec, 0xea, 0xe4)
            } else {
                Color::BLACK
            }
        }
        None => {
            if is_dark_theme(theme) { Color::from_rgba8(11, 13, 18, 1.0) } else { Color::WHITE }
        }
    }
}

pub fn prominent_action_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    enabled: bool,
) -> iced::widget::button::Style {
    let is_dark = is_dark_theme(theme);
    if let Some(skin) = chat_skin_kind(theme) {
        let (bg, hover, pressed, border, fg, radius) = match (skin, is_dark) {
            (ChatSkinKind::Wechat, _) => (
                Color::from_rgb8(0x07, 0xc1, 0x60),
                Color::from_rgb8(0x06, 0xad, 0x56),
                Color::from_rgb8(0x05, 0x9a, 0x4b),
                Color::from_rgb8(0x06, 0xa8, 0x52),
                Color::WHITE,
                6.0,
            ),
            (ChatSkinKind::Qq2009, _) => (
                Color::from_rgb8(0x16, 0x8e, 0xe8),
                Color::from_rgb8(0x2b, 0xa0, 0xf8),
                Color::from_rgb8(0x0e, 0x76, 0xcc),
                Color::from_rgb8(0x68, 0xd0, 0xff),
                Color::WHITE,
                6.0,
            ),
            (ChatSkinKind::WindowsXpClassic, false) => (
                Color::from_rgb8(0xd4, 0xd0, 0xc8),
                Color::from_rgb8(0xe4, 0xe0, 0xd8),
                Color::from_rgb8(0xc4, 0xc0, 0xb8),
                Color::from_rgb8(0x40, 0x40, 0x40),
                Color::BLACK,
                0.0,
            ),
            (ChatSkinKind::WindowsXpClassic, true) => (
                Color::from_rgb8(0x3a, 0x3e, 0x48),
                Color::from_rgb8(0x46, 0x4b, 0x57),
                Color::from_rgb8(0x2e, 0x32, 0x3a),
                Color::from_rgb8(0x5a, 0x62, 0x70),
                Color::from_rgb8(0xec, 0xea, 0xe4),
                3.0,
            ),
        };
        let background = if !enabled {
            bg.scale_alpha(0.32)
        } else {
            match status {
                iced::widget::button::Status::Pressed => pressed,
                iced::widget::button::Status::Hovered => hover,
                _ => bg,
            }
        };
        let classic = enabled && skin == ChatSkinKind::WindowsXpClassic && !is_dark;
        let pressed = status == iced::widget::button::Status::Pressed;
        return iced::widget::button::Style {
            background: Some(Background::Color(background)),
            border: Border {
                radius: radius.into(),
                width: 1.0,
                color: if classic && !pressed {
                    Color::WHITE
                } else if enabled {
                    border
                } else {
                    border.scale_alpha(0.35)
                },
            },
            text_color: if enabled { fg } else { fg.scale_alpha(0.55) },
            shadow: if classic {
                iced::Shadow {
                    color: if pressed { Color::WHITE } else { border },
                    offset: iced::Vector::new(1.0, 1.0),
                    blur_radius: 0.0,
                }
            } else if enabled {
                iced::Shadow {
                    color: bg.scale_alpha(0.20),
                    offset: iced::Vector::new(0.0, 2.0),
                    blur_radius: 6.0,
                }
            } else {
                iced::Shadow::default()
            },
            ..Default::default()
        };
    }

    let disabled_bg = if is_dark {
        Color::from_rgba8(248, 249, 252, 0.16)
    } else {
        Color::from_rgba8(15, 18, 24, 0.10)
    };
    let disabled_border = if is_dark {
        Color::from_rgba8(255, 255, 255, 0.08)
    } else {
        Color::from_rgba8(15, 18, 24, 0.08)
    };
    let disabled_fg = if is_dark {
        Color::from_rgba8(248, 249, 252, 0.42)
    } else {
        Color::from_rgba8(15, 18, 24, 0.40)
    };

    let (base_bg, base_border, base_fg) = if enabled {
        (
            prominent_action_background(theme),
            if is_dark {
                Color::from_rgba8(255, 255, 255, 0.22)
            } else {
                Color::from_rgba8(15, 18, 24, 0.14)
            },
            prominent_action_foreground(theme),
        )
    } else {
        (disabled_bg, disabled_border, disabled_fg)
    };

    let background = match status {
        iced::widget::button::Status::Pressed => {
            if enabled {
                if is_dark {
                    Color::from_rgba8(226, 230, 238, 1.0)
                } else {
                    Color::from_rgba8(9, 11, 16, 1.0)
                }
            } else if is_dark {
                Color::from_rgba8(248, 249, 252, 0.22)
            } else {
                Color::from_rgba8(15, 18, 24, 0.16)
            }
        }
        iced::widget::button::Status::Hovered => {
            if enabled {
                if is_dark { Color::WHITE } else { Color::from_rgba8(26, 30, 38, 1.0) }
            } else if is_dark {
                Color::from_rgba8(248, 249, 252, 0.20)
            } else {
                Color::from_rgba8(15, 18, 24, 0.14)
            }
        }
        _ => base_bg,
    };
    let border_color = match status {
        iced::widget::button::Status::Pressed | iced::widget::button::Status::Hovered => {
            if enabled {
                if is_dark {
                    Color::from_rgba8(255, 255, 255, 0.30)
                } else {
                    Color::from_rgba8(15, 18, 24, 0.22)
                }
            } else {
                base_border
            }
        }
        _ => base_border,
    };
    let shadow = if enabled {
        iced::Shadow {
            color: if is_dark {
                Color::BLACK.scale_alpha(0.28)
            } else {
                Color::from_rgb8(15, 23, 42).scale_alpha(0.14)
            },
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        }
    } else {
        iced::Shadow::default()
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 999.0.into(), width: 1.0, color: border_color },
        text_color: base_fg,
        shadow,
        ..Default::default()
    }
}

pub fn stop_action_foreground(theme: &Theme) -> Color {
    if is_dark_theme(theme) { Color::from_rgba8(255, 247, 247, 0.98) } else { Color::WHITE }
}

pub fn stop_action_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let is_dark = is_dark_theme(theme);
    let background = match status {
        iced::widget::button::Status::Pressed => {
            if is_dark {
                Color::from_rgba8(156, 33, 44, 0.98)
            } else {
                Color::from_rgba8(162, 26, 38, 1.0)
            }
        }
        iced::widget::button::Status::Hovered => {
            if is_dark {
                Color::from_rgba8(204, 52, 64, 0.96)
            } else {
                Color::from_rgba8(210, 42, 56, 0.98)
            }
        }
        _ => {
            if is_dark {
                Color::from_rgba8(185, 42, 54, 0.92)
            } else {
                Color::from_rgba8(190, 34, 48, 0.94)
            }
        }
    };
    let border_color = if is_dark {
        Color::from_rgba8(255, 148, 156, 0.24)
    } else {
        Color::from_rgba8(153, 27, 27, 0.18)
    };
    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        border: Border { radius: 999.0.into(), width: 1.0, color: border_color },
        text_color: stop_action_foreground(theme),
        shadow: iced::Shadow {
            color: if is_dark {
                Color::BLACK.scale_alpha(0.24)
            } else {
                Color::from_rgb8(153, 27, 27).scale_alpha(0.16)
            },
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: if is_dark { 16.0 } else { 14.0 },
        },
        ..Default::default()
    }
}

pub fn send_behavior_icon(behavior: ChatSendBehavior) -> Icon {
    match behavior {
        ChatSendBehavior::Queue => Icon::ListUl,
        ChatSendBehavior::StopAndSend => Icon::Square,
        ChatSendBehavior::Guide => Icon::ChatTextFill,
    }
}

pub fn send_behavior_popover<'a>(
    i18n: desktop_i18n::I18n,
    selected: ChatSendBehavior,
) -> Element<'a, Message> {
    let mut list = iced::widget::column![].spacing(4);
    for behavior in
        [ChatSendBehavior::Queue, ChatSendBehavior::StopAndSend, ChatSendBehavior::Guide]
    {
        let is_selected = behavior == selected;
        let check_icon: Element<'_, Message> = if is_selected {
            icon_svg(Icon::Check, 14.0).into()
        } else {
            Space::new().width(Length::Fixed(14.0)).into()
        };
        let button_content = iced::widget::row![
            icon_svg(send_behavior_icon(behavior), 14.0),
            iced::widget::column![
                text(i18n.__(behavior.label())).size(13).font(selector_label_font()),
                text(i18n.__(behavior.description())).size(11).style(|theme: &Theme| {
                    iced::widget::text::Style { color: Some(selector_text_color(theme, false)) }
                }),
            ]
            .spacing(2)
            .width(Length::Fill),
            check_icon,
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let button = button(button_content)
            .padding([10, 12])
            .style(move |theme: &Theme, status| {
                selectable_list_button_style(theme, status, is_selected)
            })
            .on_press(Message::SelectChatSendBehavior(behavior));
        list = list.push(button);
    }

    container(list).style(popover_style).padding(8).width(Length::Fixed(320.0)).into()
}

pub fn pool_button(
    i18n: desktop_i18n::I18n,
    enabled: bool,
    task_mode_enabled: bool,
    input_text: String,
    task_mode_priority: String,
    task_mode_model: String,
    task_mode_reasoning_effort: Option<ReasoningEffortDto>,
) -> Element<'static, Message> {
    let pool_icon: Element<'_, Message> = ComposerIcon::Queue
        .svg(SECONDARY_ICON_SIZE)
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(if enabled {
                theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.92 } else { 0.88 })
            } else {
                theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.36 } else { 0.42 })
            }),
        })
        .into();

    let pool_btn = button(
        container(pool_icon)
            .width(Length::Fixed(SECONDARY_BUTTON_SIZE))
            .height(Length::Fixed(SECONDARY_BUTTON_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |theme: &Theme, status| round_icon_button_style(theme, status, enabled));

    let pool_btn = if enabled {
        if task_mode_enabled {
            pool_btn.on_press(Message::AddTaskFromInputWithOptions {
                content: input_text,
                priority: task_mode_priority,
                model: task_mode_model,
                reasoning_effort: task_mode_reasoning_effort,
            })
        } else {
            pool_btn.on_press(Message::AddTaskFromInput(input_text))
        }
    } else {
        pool_btn
    };

    let pool_tip_label = if !task_mode_enabled {
        "请开启任务模式"
    } else if enabled {
        "加入任务池"
    } else {
        "请先输入任务"
    };

    let pool_tip = container(
        text(i18n.__(pool_tip_label))
            .size(12)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
    )
    .style(tooltip_dark_style)
    .padding([6, 8]);

    tooltip(pool_btn, pool_tip, Position::Top).into()
}

pub fn acp_permission_modes(
    i18n: desktop_i18n::I18n,
    full_access: bool,
    can_change: bool,
) -> Element<'static, Message> {
    let choice = |mode, label| {
        let selected = full_access == mode;
        button(
            text(if selected { format!("✓ {label}") } else { String::from(label) })
                .size(13)
                .width(Length::Fill)
                .align_x(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(move |theme, status| {
            let mut style = settings_segment_button_style(theme, status, selected);
            style.border.width = 0.0;
            style.text_color =
                theme.palette().text.scale_alpha(if selected || can_change { 1.0 } else { 0.55 });
            style
        })
        .on_press_maybe((can_change && !selected).then_some(Message::ToggleFullAccessPermission))
    };
    row![choice(false, i18n.__("审批模式")), choice(true, i18n.__("完全访问权限"))]
        .spacing(8)
        .into()
}

pub fn full_access_button(
    i18n: desktop_i18n::I18n,
    enabled: bool,
    active: bool,
) -> Element<'static, Message> {
    full_access_toggle(
        i18n,
        i18n.__(if active { "完全访问权限" } else { "审批模式" }),
        active,
        enabled.then_some(Message::ToggleFullAccessPermission),
    )
}

pub fn full_access_toggle<M: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    active: bool,
    action: Option<M>,
) -> Element<'static, M> {
    let enabled = action.is_some();
    let access_button = permission_trigger(label, enabled, active, None, action);
    let tooltip_label = if active {
        "关闭完全访问权限"
    } else if enabled {
        "获取完全访问权限"
    } else {
        "当前上下文不可获取完全访问权限"
    };

    tooltip(
        access_button,
        container(text(i18n.__(tooltip_label)).size(12)).style(tooltip_dark_style).padding([6, 8]),
        Position::Top,
    )
    .into()
}

fn permission_trigger<'a, M: Clone + 'a>(
    label: &'static str,
    enabled: bool,
    active: bool,
    expanded: Option<bool>,
    action: Option<M>,
) -> Element<'a, M> {
    let shield =
        ComposerIcon::Permission.svg(BOTTOM_BAR_ICON_SIZE).style(move |theme: &Theme, _| {
            svg::Style { color: Some(permission_label_color(theme, enabled, active)) }
        });
    let mut label = row![shield, text(label).size(12)].spacing(6).align_y(Alignment::Center);
    if let Some(expanded) = expanded {
        let icon = if expanded { Icon::ChevronUp } else { Icon::ChevronDown };
        label = label.push(icon_svg(icon, BOTTOM_BAR_CHEVRON_ICON_SIZE).style(
            move |theme: &Theme, _| svg::Style {
                color: Some(permission_label_color(theme, enabled, active).scale_alpha(0.82)),
            },
        ));
    }

    button(container(label).center_y(BOTTOM_BAR_ICON_BUTTON_SIZE))
        .padding([0, 9])
        .style(move |theme, status| {
            let mut style = selector_pill_button_style(theme, status, expanded == Some(true));
            style.text_color = permission_label_color(theme, enabled, active);
            style
        })
        .on_press_maybe(action)
        .into()
}

pub fn permission_mode<'a, M: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    enabled: bool,
    active: bool,
    expanded: bool,
    toggle: M,
    close: M,
    change: M,
) -> Element<'a, M> {
    use iced::widget::column;
    let label = i18n.__(if active { "完全访问权限" } else { "审批模式" });
    let trigger = permission_trigger(label, enabled, active, Some(expanded), Some(toggle));
    if !expanded {
        return trigger;
    }

    let mut choices = column![].spacing(3);
    for (full_access, title, description) in [
        (false, "审批模式", "需要审批的工具会先请求确认。"),
        (true, "完全访问权限", "允许工具免审批运行，仅用于你信任的任务。"),
    ] {
        let selected = full_access == active;
        let mut title = row![text(i18n.__(title)).size(13)].spacing(6).align_y(Alignment::Center);
        if full_access {
            title = title.push(container(text(i18n.__("推荐")).size(10)).padding([2, 5]).style(
                |theme| {
                    let green = full_access_color(theme);
                    container::Style {
                        text_color: Some(green),
                        background: Some(green.scale_alpha(0.12).into()),
                        border: Border::default().rounded(999.0),
                        ..Default::default()
                    }
                },
            ));
        }
        let mut label = row![
            column![
                title,
                text(i18n.__(description))
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .style(desktop_ui_controls::system_settings_common::settings_muted_text_style),
            ]
            .spacing(4)
            .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if selected {
            label = label.push(icon_svg(Icon::Check, 13.0));
        }
        let action = if selected { Some(close.clone()) } else { enabled.then(|| change.clone()) };
        choices =
            choices.push(
                button(label).on_press_maybe(action).width(Length::Fill).padding([8, 10]).style(
                    move |theme, status| selectable_list_button_style(theme, status, selected),
                ),
            );
    }
    if !enabled {
        choices = choices.push(
            container(
                text(i18n.__("当前无法更改会话权限。"))
                    .size(11)
                    .style(desktop_ui_controls::system_settings_common::settings_muted_text_style),
            )
            .padding([5, 10]),
        );
    }

    let menu = container(choices).width(Length::Fixed(336.0)).padding(8).style(popover_style);
    AboveOverlay::new(trigger, menu)
        .show(true)
        .block_background_events(true)
        .flip_if_clipped()
        .gap(7.0)
        .on_close(close)
        .into()
}

fn permission_label_color(theme: &Theme, enabled: bool, active: bool) -> Color {
    if active {
        full_access_color(theme)
    } else {
        theme.palette().text.scale_alpha(if enabled { 0.82 } else { 0.55 })
    }
}

fn full_access_color(theme: &Theme) -> Color {
    if is_dark_theme(theme) {
        Color::from_rgb8(134, 239, 172)
    } else {
        Color::from_rgb8(22, 101, 52)
    }
}

pub fn workflow_mode_button(i18n: desktop_i18n::I18n, active: bool) -> Element<'static, Message> {
    workflow_toggle(i18n, active, Message::WorkflowModeToggled(!active))
}

pub fn workflow_toggle<M: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    active: bool,
    on_press: M,
) -> Element<'static, M> {
    let workflow_icon: Element<'_, M> = ComposerIcon::Workflow
        .svg(SECONDARY_ICON_SIZE)
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(if active {
                prominent_action_foreground(theme)
            } else {
                theme.palette().text.scale_alpha(if is_dark_theme(theme) { 0.92 } else { 0.88 })
            }),
        })
        .into();

    let button_content = container(workflow_icon)
        .width(Length::Fixed(SECONDARY_BUTTON_SIZE))
        .height(Length::Fixed(SECONDARY_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);

    let button = button(button_content)
        .padding(0)
        .style(move |theme: &Theme, status| {
            if active {
                prominent_action_style(theme, status, true)
            } else {
                round_icon_button_style(theme, status, true)
            }
        })
        .on_press(on_press);

    let tooltip_label = if active { "关闭工作流执行" } else { "启用工作流执行" };
    tooltip(
        button,
        container(text(i18n.__(tooltip_label)).size(12)).style(tooltip_dark_style).padding([6, 8]),
        Position::Top,
    )
    .into()
}

pub fn send_button<'a>(
    i18n: desktop_i18n::I18n,
    behavior: ChatSendBehavior,
    show_send_mode_popover: bool,
    voice_available: bool,
    enabled: bool,
    can_send: bool,
    is_requesting: bool,
) -> Element<'a, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    let voice_primary = !enabled && !is_requesting;
    #[cfg(target_arch = "wasm32")]
    let voice_primary = false;
    let action_enabled = if voice_primary { voice_available } else { can_send };
    let main_tooltip = if voice_primary {
        if voice_available {
            "开始新的语音聊天"
        } else {
            "当前状态不可开始语音聊天"
        }
    } else if !can_send {
        "请先输入内容"
    } else if is_requesting {
        behavior.description()
    } else {
        "发送消息"
    };

    let icon = if voice_primary {
        svg(svg::Handle::from_memory(br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M4 10v4m4-8v12m4-15v18m4-15v12m4-8v4"/></svg>"#))
            .width(MAIN_SEND_ICON_SIZE).height(MAIN_SEND_ICON_SIZE)
    } else if is_requesting {
        icon_svg(send_behavior_icon(behavior), MAIN_SEND_ICON_SIZE)
    } else {
        ComposerIcon::Send.svg(MAIN_SEND_ICON_SIZE)
    };
    #[cfg(not(target_arch = "wasm32"))]
    let action = if voice_primary { Message::VoiceChatStart } else { Message::SendPressed };
    #[cfg(target_arch = "wasm32")]
    let action = Message::SendPressed;
    let main_send =
        composer_action_button(icon, i18n.__(main_tooltip), action_enabled.then_some(action));

    if !is_requesting {
        return main_send;
    }

    let toggle_btn = button(
        container(
            icon_svg(
                if show_send_mode_popover { Icon::ChevronUp } else { Icon::ChevronDown },
                SEND_MODE_ICON_SIZE,
            )
            .style(move |theme: &Theme, _| svg::Style {
                color: Some(selector_chevron_color(theme, show_send_mode_popover)),
            }),
        )
        .width(Length::Fixed(SECONDARY_BUTTON_SIZE))
        .height(Length::Fixed(SECONDARY_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(move |theme: &Theme, status| round_icon_button_style(theme, status, true))
    .on_press(Message::ToggleSendModePopover);

    let toggle_btn = tooltip(
        toggle_btn,
        container(
            text(if show_send_mode_popover {
                i18n.__("收起发送方式")
            } else {
                i18n.__("展开发送方式")
            })
            .size(12),
        )
        .style(tooltip_dark_style)
        .padding([6, 8]),
        Position::Top,
    );

    let split = row![main_send, toggle_btn].spacing(4).align_y(Alignment::Center);
    let popover = send_behavior_popover(i18n, behavior);

    AboveOverlay::new(split, popover)
        .show(show_send_mode_popover)
        .block_background_events(true)
        .gap(6.0)
        .on_close(Message::CloseSendModePopover)
        .into()
}

pub fn composer_action_button<'a, M: Clone + 'a>(
    icon: svg::Svg<'a>,
    label: &'a str,
    action: Option<M>,
) -> Element<'a, M> {
    let action_enabled = action.is_some();
    let icon: Element<'_, M> = icon
        .style(move |theme: &Theme, _| svg::Style {
            color: Some(if action_enabled {
                prominent_action_foreground(theme)
            } else {
                prominent_action_style(theme, button::Status::Disabled, false).text_color
            }),
        })
        .into();

    let content = container(icon)
        .width(Length::Fixed(MAIN_SEND_BUTTON_SIZE))
        .height(Length::Fixed(MAIN_SEND_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);

    let control = button(content)
        .padding(0)
        .style(move |theme: &Theme, status| prominent_action_style(theme, status, action_enabled))
        .on_press_maybe(action);

    tooltip(
        control,
        container(text(label).size(12)).style(tooltip_dark_style).padding([6, 8]),
        Position::Top,
    )
    .into()
}

pub fn cancel_button(i18n: desktop_i18n::I18n, submit_anim: u8) -> Element<'static, Message> {
    let stop_anim = submit_anim / 2;

    let stop_size = match stop_anim % 3 {
        0 => 8.0,
        1 => 9.0,
        _ => 10.0,
    };

    let stop_square =
        container(Space::new().width(Length::Fixed(stop_size)).height(Length::Fixed(stop_size)))
            .style(|theme: &Theme| iced::widget::container::Style {
                background: Some(Background::Color(stop_action_foreground(theme))),
                border: Border { radius: 2.0.into(), width: 0.0, color: Color::TRANSPARENT },
                ..Default::default()
            });

    let cancel_btn = button(
        container(stop_square)
            .width(Length::Fixed(MAIN_SEND_BUTTON_SIZE))
            .height(Length::Fixed(MAIN_SEND_BUTTON_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding(0)
    .style(stop_action_style)
    .on_press(Message::CancelPressed);

    let cancel_tip = container(
        text(i18n.__("停止任务"))
            .size(12)
            .style(|_theme: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
    )
    .style(tooltip_dark_style)
    .padding([6, 8]);

    tooltip(cancel_btn, cancel_tip, Position::Top).into()
}

pub(crate) fn bottom_bar<'a, Message: Clone + 'a>(
    agent_tab_btn: Option<Element<'a, Message>>,
    tools_tab_btn: Option<Element<'a, Message>>,
    skills_tab_btn: Option<Element<'a, Message>>,
    change_employee_btn: Option<Element<'a, Message>>,
    workflow_btn: Option<Element<'a, Message>>,
    model_btn: Element<'a, Message>,
    usage_btn: Element<'a, Message>,
    attach_btn: Element<'a, Message>,
    voice_btn: Option<Element<'a, Message>>,
    pool_btn: Option<Element<'a, Message>>,
    cancel_btn: Option<Element<'a, Message>>,
    send_btn: Option<Element<'a, Message>>,
    task_mode_enabled: bool,
) -> super::composer::Toolbar<'a, Message> {
    super::composer::Toolbar::desktop(
        Some(attach_btn),
        [workflow_btn, agent_tab_btn, tools_tab_btn, skills_tab_btn, change_employee_btn]
            .into_iter()
            .flatten(),
        [Some(usage_btn), Some(model_btn), voice_btn, pool_btn]
            .into_iter()
            .chain([cancel_btn, send_btn].into_iter().filter(|_| !task_mode_enabled))
            .flatten(),
    )
}

pub fn has_permission_context(
    session_directory: Option<&str>,
    project_directory: Option<&str>,
) -> bool {
    session_directory.is_some_and(|directory| !directory.trim().is_empty())
        || project_directory.is_some_and(|directory| !directory.trim().is_empty())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn voice_available(voice: &desktop_voice_ui::message::voice::State) -> bool {
    use desktop_voice_ui::message::voice_draft::Phase;
    !voice.chat_active() && !matches!(voice.draft.phase, Phase::Recording | Phase::Transcribing)
}
pub fn voice_session_available(task_mode: bool, workflow_mode: bool, acp: bool) -> bool {
    !task_mode && !workflow_mode && !acp
}

pub fn has_sendable_input(text: &str, has_attachments: bool) -> bool {
    !text.trim().is_empty() || has_attachments
}
pub fn permission_change_allowed(
    has_context: bool,
    saving: bool,
    draft: bool,
    requesting: bool,
) -> bool {
    has_context && !saving && (!draft || !requesting)
}
