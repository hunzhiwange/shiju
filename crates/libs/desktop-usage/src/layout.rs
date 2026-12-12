use iced::widget::{Space, column, container, row, scrollable, text};
use iced::{Element, Length};

use crate::view_types::UsageModelInfo;
use crate::view_types::{ViewInput, Message};

use super::data::UsageData;
use super::session_menu::kv_with_menu;
use super::steps::build_steps_panel;
use super::styles::card_style;
use super::utils::{fmt_ms, fmt_usd, kv, section_title};

pub fn build_usage_view(app: &ViewInput<'_>, usage_data: &UsageData) -> Element<'static, Message> {
    let stats_left = column![
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("会话"),
            usage_data.session_title.clone()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("消息数"),
            usage_data.message_count.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("原始记录"),
            usage_data.call_count.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总 token"),
            usage_data.total_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近总 token"),
            usage_data.last_step_total_tokens.to_string()
        ),
    ]
    .spacing(10);

    let stats_right = column![
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总输入 token"),
            app.usage.input_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总输出 token"),
            app.usage.output_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总缓存 token"),
            app.usage.cached_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总推理 token"),
            app.usage.reasoning_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近输入 token"),
            usage_data.last_step_input_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近输出 token"),
            usage_data.last_step_output_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近缓存 token"),
            usage_data.last_step_cached_tokens.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近推理 token"),
            usage_data.last_step_reasoning_tokens.to_string()
        ),
    ]
    .spacing(10);

    let stats = container(
        column![
            section_title(desktop_i18n::I18n::new(app.desktop_locale).__("概览")),
            Space::new().height(Length::Fixed(8.0)),
            row![stats_left.width(Length::Fill), stats_right.width(Length::Fill)].spacing(24)
        ]
        .spacing(0),
    )
    .style(card_style)
    .padding(16)
    .width(Length::Fill);

    let runtime = app;

    let model_line = if let Some(info) = app.usage_model_info.as_ref() {
        format!("{} · {}", info.provider_name, info.model_name)
    } else {
        runtime.model.to_string()
    };

    let model_ref = if let Some(info) = app.usage_model_info.as_ref() {
        format!("{}/{}", info.provider_id, info.model_id)
    } else {
        runtime.model.to_string()
    };

    let usage_rate = app
        .usage_model_info
        .as_ref()
        .filter(|info| info.input_limit > 0)
        .map(|info| format!(
            "{:.1}%",
            (usage_data.last_step_input_tokens as f64) * 100.0 / (info.input_limit as f64)
        ))
        .unwrap_or_else(|| desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string());

    let cost_price = app.usage_model_info.as_ref().map(|info| {
        desktop_i18n::I18n::new(app.desktop_locale)
            .format(
                "输入 %s/M · 输出 %s/M · 缓存读 %s/M · 缓存写 %s/M",
                &[
                    (fmt_usd(info.cost_input_per_million)).to_string().into(),
                    (fmt_usd(info.cost_output_per_million)).to_string().into(),
                    (fmt_usd(info.cost_cache_read_per_million)).to_string().into(),
                    (fmt_usd(info.cost_cache_write_per_million)).to_string().into(),
                ],
            )
            .expect("valid display template")
    });

    let estimate_cost =
        |input_tokens: i64, output_tokens: i64, cached_tokens: i64, info: &UsageModelInfo| {
            let input = (input_tokens.max(0) as f64) / 1_000_000.0;
            let output = (output_tokens.max(0) as f64) / 1_000_000.0;
            let cached = (cached_tokens.max(0) as f64) / 1_000_000.0;

            input * info.cost_input_per_million
                + output * info.cost_output_per_million
                + cached * info.cost_cache_read_per_million
        };

    let total_cost = app.usage_model_info.as_ref().map(|info| {
        estimate_cost(
            app.usage.input_tokens,
            app.usage.output_tokens,
            app.usage.cached_tokens,
            info,
        )
    });

    let last_cost = app.usage_model_info.as_ref().map(|info| {
        estimate_cost(
            usage_data.last_step_input_tokens,
            usage_data.last_step_output_tokens,
            usage_data.last_step_cached_tokens,
            info,
        )
    });

    let session_detail_left = column![
        kv_with_menu(
            app,
            desktop_i18n::I18n::new(app.desktop_locale).__("标题"),
            usage_data.session_title.clone(),
            app.active_session_id.cloned(),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("创建时间"),
            usage_data
                .session
                .as_ref()
                .map(|s| fmt_ms(desktop_i18n::I18n::new(app.desktop_locale), s.created_ms))
                .unwrap_or_else(|| {
                    desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
                }),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最后活动"),
            usage_data
                .session
                .as_ref()
                .map(|s| fmt_ms(desktop_i18n::I18n::new(app.desktop_locale), s.updated_ms))
                .unwrap_or_else(|| {
                    desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
                }),
        ),
        kv(desktop_i18n::I18n::new(app.desktop_locale).__("模型"), model_line),
    ]
    .spacing(10);

    let session_detail_right = column![
        kv(desktop_i18n::I18n::new(app.desktop_locale).__("模型引用"), model_ref),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("上下文限制"),
            app.usage_model_info.as_ref().map(|i| i.context_limit.to_string()).unwrap_or_else(
                || desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
            ),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("输出上限"),
            app.usage_model_info.as_ref().map(|i| i.output_limit.to_string()).unwrap_or_else(
                || desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
            ),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("输入窗口"),
            app.usage_model_info.as_ref().map(|i| i.input_limit.to_string()).unwrap_or_else(|| {
                desktop_i18n::I18n::new(app.desktop_locale).__("暂无").to_string()
            }),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("限制说明"),
            app.usage_model_info
                .as_ref()
                .filter(|i| i.limit_is_default)
                .map(|_| desktop_i18n::I18n::new(app.desktop_locale)
                    .__("使用保守默认值")
                    .to_string())
                .unwrap_or_else(|| desktop_i18n::I18n::new(app.desktop_locale)
                    .__("模型配置")
                    .to_string()),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("输入 token"),
            usage_data.last_step_input_tokens.to_string()
        ),
        kv(desktop_i18n::I18n::new(app.desktop_locale).__("使用率"), usage_rate),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("成本价"),
            cost_price.unwrap_or_else(|| desktop_i18n::I18n::new(app.desktop_locale)
                .__("暂无")
                .to_string())
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("最近成本(估算)"),
            last_cost.map(fmt_usd).unwrap_or_else(|| desktop_i18n::I18n::new(
                app.desktop_locale
            )
            .__("暂无")
            .to_string()),
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("总成本(估算)"),
            total_cost.map(fmt_usd).unwrap_or_else(|| desktop_i18n::I18n::new(
                app.desktop_locale
            )
            .__("暂无")
            .to_string()),
        ),
    ]
    .spacing(10);

    let session_details = container(
        column![
            section_title(desktop_i18n::I18n::new(app.desktop_locale).__("会话细节")),
            Space::new().height(Length::Fixed(8.0)),
            row![session_detail_left.width(Length::Fill), session_detail_right.width(Length::Fill)]
                .spacing(24)
        ]
        .spacing(0),
    )
    .style(card_style)
    .padding(16)
    .width(Length::Fill);

    let breakdown_left = column![
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("用户消息"),
            usage_data.user_msgs.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("助手消息"),
            usage_data.assistant_msgs.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("系统消息"),
            usage_data.system_msgs.to_string()
        ),
        kv(
            desktop_i18n::I18n::new(app.desktop_locale).__("工具消息"),
            usage_data.tool_msgs.to_string()
        ),
    ]
    .spacing(10);

    let breakdown_right = {
        let token_total = usage_data.last_step_input_tokens
            + usage_data.last_step_output_tokens
            + usage_data.last_step_cached_tokens
            + usage_data.last_step_reasoning_tokens;

        column![
            text(
                desktop_i18n::I18n::new(app.desktop_locale)
                    .format("Token 占比 · %s", &[token_total.to_string().into()])
                    .expect("valid token distribution")
            )
            .size(12)
            .style(|theme: &iced::Theme| {
                iced::widget::text::Style {
                    color: Some(theme.extended_palette().background.weak.text.scale_alpha(0.9)),
                }
            }),
            super::steps::stacked_bar(&[
                (usage_data.last_step_input_tokens as usize, super::steps::BarSeg::Prompt),
                (usage_data.last_step_output_tokens as usize, super::steps::BarSeg::Answer),
                (usage_data.last_step_cached_tokens as usize, super::steps::BarSeg::Tool),
                (usage_data.last_step_reasoning_tokens as usize, super::steps::BarSeg::Other),
            ]),
            column![
                super::steps::legend_item(
                    desktop_i18n::I18n::new(app.desktop_locale).__("输入"),
                    usage_data.last_step_input_tokens as usize,
                    token_total as usize,
                    super::steps::BarSeg::Prompt
                ),
                super::steps::legend_item(
                    desktop_i18n::I18n::new(app.desktop_locale).__("输出"),
                    usage_data.last_step_output_tokens as usize,
                    token_total as usize,
                    super::steps::BarSeg::Answer
                ),
                super::steps::legend_item(
                    desktop_i18n::I18n::new(app.desktop_locale).__("缓存"),
                    usage_data.last_step_cached_tokens as usize,
                    token_total as usize,
                    super::steps::BarSeg::Tool
                ),
                super::steps::legend_item(
                    desktop_i18n::I18n::new(app.desktop_locale).__("推理"),
                    usage_data.last_step_reasoning_tokens as usize,
                    token_total as usize,
                    super::steps::BarSeg::Other
                ),
            ]
            .spacing(6),
        ]
        .spacing(10)
    };

    let breakdown = container(
        column![
            section_title(desktop_i18n::I18n::new(app.desktop_locale).__("占比")),
            Space::new().height(Length::Fixed(8.0)),
            row![breakdown_left.width(Length::Fill), breakdown_right.width(Length::Fill)]
                .spacing(24)
        ]
        .spacing(0),
    )
    .style(card_style)
    .padding(16)
    .width(Length::Fill);

    let steps_card = build_steps_panel(app, usage_data);

    let root = column![
        container(text(desktop_i18n::I18n::new(app.desktop_locale).__("用量")).size(18))
            .padding([4, 2]),
        Space::new().height(Length::Fixed(6.0)),
        stats,
        Space::new().height(Length::Fixed(12.0)),
        session_details,
        Space::new().height(Length::Fixed(12.0)),
        breakdown,
        Space::new().height(Length::Fixed(12.0)),
        steps_card,
    ]
    .spacing(0)
    .max_width(920);

    scrollable(container(root).padding([6, 7]).width(Length::Fill))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .into()
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod layout_tests;
