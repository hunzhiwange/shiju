use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};


use crate::view_types::{ViewInput, Message};

use super::data::UsageData;
use super::styles::card_style;
use super::utils::{fmt_ms, icon_btn, kv};
use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::rounded_action_btn_style;

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub enum BarSeg {
    User,
    Assistant,
    Tool,
    Other,
    Prompt,
    Answer,
}

fn seg_color(theme: &Theme, seg: BarSeg) -> Color {
    let p = theme.extended_palette();
    match seg {
        BarSeg::User => theme.palette().primary.scale_alpha(0.90),
        BarSeg::Assistant => p.success.base.color.scale_alpha(0.90),
        BarSeg::Tool => p.danger.base.color.scale_alpha(0.90),
        BarSeg::Other => p.background.strong.color.scale_alpha(0.90),
        BarSeg::Prompt => theme.palette().primary.scale_alpha(0.90),
        BarSeg::Answer => p.success.base.color.scale_alpha(0.90),
    }
}

pub fn stacked_bar(values: &[(usize, BarSeg)]) -> Element<'static, Message> {
    let total = values.iter().map(|(n, _)| *n).sum::<usize>();

    if total == 0 {
        return container(Space::new())
            .height(Length::Fixed(10.0))
            .width(Length::Fill)
            .style(|theme: &Theme| {
                let p = theme.extended_palette();
                iced::widget::container::Style {
                    background: Some(Background::Color(p.background.weak.color)),
                    border: Border {
                        width: 1.0,
                        color: p.background.strong.color,
                        radius: 6.0.into(),
                    },
                    ..Default::default()
                }
            })
            .into();
    }

    let mut portions = values
        .iter()
        .map(|(n, _)| ((*n as f32) * 1000.0 / (total as f32)).round() as i32)
        .collect::<Vec<_>>();

    for (i, (n, _)) in values.iter().enumerate() {
        if *n > 0 && portions[i] == 0 {
            portions[i] = 1;
        }
    }

    let sum = portions.iter().sum::<i32>();

    if let Some(last) = portions.last_mut() {
        *last += 1000 - sum;
        if *last < 0 {
            *last = 0;
        }
    }

    let mut segs: iced::widget::Row<'static, Message> =
        row![].spacing(0).height(Length::Fill).width(Length::Fill);

    for (i, (_n, color)) in values.iter().enumerate() {
        let portion = portions.get(i).copied().unwrap_or(0).max(0) as u16;
        if portion == 0 {
            continue;
        }
        let seg = *color;
        segs = segs.push(
            container(Space::new()).width(Length::FillPortion(portion)).height(Length::Fill).style(
                move |theme: &Theme| iced::widget::container::Style {
                    background: Some(Background::Color(seg_color(theme, seg))),
                    ..Default::default()
                },
            ),
        );
    }

    container(segs)
        .height(Length::Fixed(10.0))
        .width(Length::Fill)
        .style(|theme: &Theme| {
            let p = theme.extended_palette();
            iced::widget::container::Style {
                background: Some(Background::Color(p.background.weak.color)),
                border: Border { width: 1.0, color: p.background.strong.color, radius: 6.0.into() },
                ..Default::default()
            }
        })
        .into()
}

pub fn legend_item<'a>(
    label: &'a str,
    value: usize,
    total: usize,
    seg: BarSeg,
) -> Element<'a, Message> {
    let pct = if total == 0 {
        "0.0%".to_string()
    } else {
        format!("{:.1}%", (value as f64) * 100.0 / (total as f64))
    };

    row![
        container(Space::new()).width(Length::Fixed(10.0)).height(Length::Fixed(10.0)).style(
            move |theme: &Theme| iced::widget::container::Style {
                background: Some(Background::Color(seg_color(theme, seg))),
                border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 2.0.into() },
                ..Default::default()
            }
        ),
        text(label).size(12),
        Space::new().width(Length::Fill),
        text(format!("{} · {}", value, pct)).size(12).style(|theme: &Theme| {
            iced::widget::text::Style { color: Some(theme.palette().text) }
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn raw_payload_summary(i18n: desktop_i18n::I18n, value: &serde_json::Value) -> String {
    let message_count =
        value.get("messages").and_then(serde_json::Value::as_array).map_or(0, Vec::len);
    let tool_call_count = value
        .get("output")
        .and_then(|output| output.get("tool_calls"))
        .and_then(serde_json::Value::as_array)
        .map_or(0, Vec::len);
    i18n.format("历史消息 %u 条 · 工具调用 %u 条", &[message_count.into(), tool_call_count.into()])
        .expect("valid raw summary")
}

fn vertical_scrollbar() -> iced::widget::scrollable::Direction {
    iced::widget::scrollable::Direction::Vertical(
        iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
    )
}

fn raw_payload_status_for_turn(
    app: &ViewInput<'_>,
    session_id: &str,
    turn_id: &str,
    step_index: u32,
) -> String {
    let key = (session_id.to_string(), turn_id.to_string(), step_index);
    if app.usage_step_raw_loading.contains(&key) {
        return desktop_i18n::I18n::new(app.desktop_locale)
            .__("原始记录：加载中...")
            .to_string();
    }
    if let Some(value) = app.step_llm_raw.get(&key) {
        return desktop_i18n::I18n::new(app.desktop_locale)
            .format(
                "原始记录：%s",
                &[(raw_payload_summary(desktop_i18n::I18n::new(app.desktop_locale), value))
                    .to_string()
                    .into()],
            )
            .expect("valid display template");
    }
    match app.usage_step_raw_payloads.get(&key) {
        Some(Ok(Some(value))) => desktop_i18n::I18n::new(app.desktop_locale)
            .format(
                "原始记录：%s",
                &[(raw_payload_summary(desktop_i18n::I18n::new(app.desktop_locale), value))
                    .to_string()
                    .into()],
            )
            .expect("valid display template"),
        Some(Ok(None)) => {
            desktop_i18n::I18n::new(app.desktop_locale).__("原始记录：暂无记录").to_string()
        }
        Some(Err(err)) => desktop_i18n::I18n::new(app.desktop_locale)
            .format("原始记录：加载失败（%s）", &[(err).to_string().into()])
            .expect("valid display template"),
        None => desktop_i18n::I18n::new(app.desktop_locale)
            .__("原始记录：点击后按需加载")
            .to_string(),
    }
}

fn raw_payload_panel_for_turn(
    app: &ViewInput<'_>,
    session_id: &str,
    turn_id: &str,
    step_index: u32,
) -> Element<'static, Message> {
    let key = (session_id.to_string(), turn_id.to_string(), step_index);
    let status = text(raw_payload_status_for_turn(app, session_id, turn_id, step_index)).size(12);
    let unavailable = matches!(app.usage_step_raw_payloads.get(&key), Some(Ok(None)));
    let loading = app.usage_step_raw_loading.contains(&key);
    let label = if loading {
        desktop_i18n::I18n::new(app.desktop_locale).__("加载中...")
    } else if unavailable {
        desktop_i18n::I18n::new(app.desktop_locale).__("暂无原始记录")
    } else if matches!(app.usage_step_raw_payloads.get(&key), Some(Err(_))) {
        desktop_i18n::I18n::new(app.desktop_locale).__("重试加载")
    } else {
        desktop_i18n::I18n::new(app.desktop_locale).__("查看原始记录")
    };
    let mut open_btn =
        button(text(label).size(12)).padding([6, 12]).style(rounded_action_btn_style);
    if !loading && !unavailable {
        open_btn = open_btn.on_press(Message::UsageTurnStepRawOpen(
            turn_id.to_string(),
            step_index,
        ));
    }

    container(row![status.width(Length::Fill), open_btn].spacing(10).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding(10)
        .style(|theme: &Theme| {
            let p = theme.extended_palette();
            iced::widget::container::Style {
                background: Some(Background::Color(p.background.weak.color)),
                border: Border { width: 1.0, color: p.background.strong.color, radius: 8.0.into() },
                ..Default::default()
            }
        })
        .into()
}

pub fn build_steps_panel(app: &ViewInput<'_>, usage_data: &UsageData) -> Element<'static, Message> {
    const SCROLL_SIDE_PAD: u16 = 10;

    let steps = usage_data.session.as_ref().map(|s| s.steps.clone()).unwrap_or_default();

    let steps_body: Element<'_, Message> = if steps.is_empty() {
        container(text(desktop_i18n::I18n::new(app.desktop_locale).__("暂无步骤记录")).size(12))
            .padding(10)
            .into()
    } else {
        let mut col = column![].spacing(12);

        for s in steps.iter().rev() {
            let turn_id = s.turn_id.clone().unwrap_or_default();
            let total = s.usage.input_tokens
                + s.usage.output_tokens
                + s.usage.cached_tokens
                + s.usage.reasoning_tokens;

            let expanded = app.usage_step_expanded.contains(&s.index);

            let time_range = match s.finished_ms {
                Some(end) => format!(
                    "{} → {}",
                    fmt_ms(desktop_i18n::I18n::new(app.desktop_locale), s.started_ms),
                    fmt_ms(desktop_i18n::I18n::new(app.desktop_locale), end)
                ),
                None => format!(
                    "{} → …",
                    fmt_ms(desktop_i18n::I18n::new(app.desktop_locale), s.started_ms)
                ),
            };

            let cost = s.cost_usd.map(|c| format!("US${:.4}", c)).unwrap_or_else(|| {
                desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
            });

            let toggle_icon = if expanded { Icon::ChevronUp } else { Icon::ChevronDown };

            let header = row![
                text(
                    desktop_i18n::I18n::new(app.desktop_locale)
                        .format("步骤 %u", &[s.index.into()])
                        .expect("valid step index")
                )
                .size(12),
                Space::new().width(Length::Fill),
                text(time_range).size(12).style(|theme: &Theme| iced::widget::text::Style {
                    color: Some(theme.extended_palette().background.weak.text.scale_alpha(0.9)),
                }),
                icon_btn(
                    toggle_icon,
                    if expanded {
                        desktop_i18n::I18n::new(app.desktop_locale).__("折叠")
                    } else {
                        desktop_i18n::I18n::new(app.desktop_locale).__("展开")
                    },
                    Message::UsageTurnStepToggled(turn_id.clone(), s.index),
                ),
            ]
            .align_y(Alignment::Center);

            let info: Element<'_, Message> = if expanded {
                let session_id = usage_data.session_id.clone();
                column![
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("模型"),
                        s.model.clone().unwrap_or_else(|| desktop_i18n::I18n::new(
                            app.desktop_locale
                        )
                        .__("暂无")
                        .to_string())
                    ),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("输入 token"),
                        s.usage.input_tokens.to_string()
                    ),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("输出 token"),
                        s.usage.output_tokens.to_string()
                    ),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("缓存 token"),
                        s.usage.cached_tokens.to_string()
                    ),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("推理 token"),
                        s.usage.reasoning_tokens.to_string()
                    ),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("总 token"),
                        total.to_string()
                    ),
                    kv(desktop_i18n::I18n::new(app.desktop_locale).__("成本(估算)"), cost),
                    kv(
                        desktop_i18n::I18n::new(app.desktop_locale).__("完成原因"),
                        s.finish_reason.clone().unwrap_or_else(|| desktop_i18n::I18n::new(
                            app.desktop_locale
                        )
                        .__("暂无")
                        .to_string())
                    ),
                    raw_payload_panel_for_turn(app, &session_id, &turn_id, s.index),
                ]
                .spacing(8)
                .into()
            } else {
                Space::new().height(Length::Fixed(0.0)).into()
            };

            let actions: Element<'_, Message> = if expanded {
                let mut actions = row![].spacing(8).align_y(Alignment::Center);

                if let Some(p) = s.start_snapshot_path.as_ref() {
                    actions = actions.push(icon_btn(
                        Icon::ArrowRepeat,
                        desktop_i18n::I18n::new(app.desktop_locale).__("回放(开始)"),
                        Message::ReplaySessionFromSnapshot(p.clone()),
                    ));
                    actions = actions.push(icon_btn(
                        Icon::FolderOpen,
                        desktop_i18n::I18n::new(app.desktop_locale).__("打开(开始)"),
                        Message::OpenPathInFinder(p.clone()),
                    ));
                }

                if let Some(p) = s.finish_snapshot_path.as_ref() {
                    actions = actions.push(icon_btn(
                        Icon::ArrowRepeat,
                        desktop_i18n::I18n::new(app.desktop_locale).__("回放(结束)"),
                        Message::ReplaySessionFromSnapshot(p.clone()),
                    ));
                    actions = actions.push(icon_btn(
                        Icon::FolderOpen,
                        desktop_i18n::I18n::new(app.desktop_locale).__("打开(结束)"),
                        Message::OpenPathInFinder(p.clone()),
                    ));
                }
                actions.into()
            } else {
                Space::new().height(Length::Fixed(0.0)).into()
            };

            col = col.push(
                container(column![
                    header,
                    if expanded {
                        Space::new().height(Length::Fixed(8.0))
                    } else {
                        Space::new().height(Length::Fixed(0.0))
                    },
                    info,
                    if expanded {
                        Space::new().height(Length::Fixed(8.0))
                    } else {
                        Space::new().height(Length::Fixed(0.0))
                    },
                    actions,
                ])
                .padding(12)
                .style(|theme: &Theme| {
                    let p = theme.extended_palette();
                    iced::widget::container::Style {
                        background: Some(Background::Color(p.background.base.color)),
                        border: Border {
                            width: 1.0,
                            color: p.background.strong.color,
                            radius: 10.0.into(),
                        },
                        ..Default::default()
                    }
                }),
            );
        }

        scrollable(container(col).width(Length::Fill).padding([0u16, SCROLL_SIDE_PAD]))
            .direction(vertical_scrollbar())
            .height(Length::Fixed(320.0))
            .into()
    };

    container(
        column![
            super::utils::section_title(desktop_i18n::I18n::new(app.desktop_locale).__("步骤")),
            Space::new().height(Length::Fixed(8.0)),
            steps_body
        ]
        .spacing(0),
    )
    .style(card_style)
    .padding(16)
    .width(Length::Fill)
    .into()
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod steps_tests;
