//! 模型悬浮提示组件。
//!
//! 本模块将模型或文本触发区与悬浮提示内容绑定，供模型选择控件展示补充说明。

use iced::widget::{MouseArea, Space, column, container, text};
use iced::{Color, Element, Length, Point, Theme};

/// 重新导出模型提示使用的指针左侧浮层。
use desktop_ui_controls::overlays::PointLeftOverlay;
#[derive(Debug, Clone)]
pub enum ModelPopoverHover {
 Model { provider_id: String, model_id: String, anchor: Option<HoverAnchor> },
 Text { text: String, anchor: Option<HoverAnchor> },
}
#[derive(Clone, Copy)]
pub struct Input<'a> {
 pub model_popover_hover: &'a Option<ModelPopoverHover>,
 pub providers: &'a [desktop_settings_providers::state::ProviderModelsSummary],
 pub desktop_locale: config_ui::DesktopLocale,
}

const MODEL_HOVER_TOOLTIP_WIDTH: f32 = 240.0;

#[derive(Debug, Clone, Copy)]
pub struct HoverAnchor {
    pub x: f32,
    pub y: f32,
}

pub fn hover_text_trigger<'a, Message: Clone + 'a>(
    trigger: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    on_enter: impl Fn(Option<ModelPopoverHover>) -> Message + 'a,
    on_exit: Message,
) -> Element<'a, Message> {
    let label = label.into();

    MouseArea::new(trigger)
        .on_enter(on_enter(Some(ModelPopoverHover::Text { text: label.clone(), anchor: None })))
        .on_move(move |position| {
            on_enter(Some(ModelPopoverHover::Text {
                text: label.clone(),
                anchor: Some(HoverAnchor { x: position.x, y: position.y }),
            }))
        })
        .on_exit(on_exit)
        .into()
}

pub fn hover_model_trigger<'a, Message: Clone + 'a>(
    trigger: impl Into<Element<'a, Message>>,
    provider_id: &str,
    model_id: &str,
    on_enter: impl Fn(Option<ModelPopoverHover>) -> Message + 'a,
    on_exit: Message,
) -> Element<'a, Message> {
    let provider_id = provider_id.to_string();
    let model_id = model_id.to_string();
    let hover = ModelPopoverHover::Model {
        provider_id: provider_id.clone(),
        model_id: model_id.clone(),
        anchor: None,
    };

    MouseArea::new(trigger)
        .on_enter(on_enter(Some(hover)))
        .on_move(move |position| {
            on_enter(Some(ModelPopoverHover::Model {
                provider_id: provider_id.to_string(),
                model_id: model_id.to_string(),
                anchor: Some(HoverAnchor { x: position.x, y: position.y }),
            }))
        })
        .on_exit(on_exit)
        .into()
}

pub fn hover_tooltip_overlay<'a, Message: Clone + 'a>(
    app: Input<'a>,
    content: impl Into<Element<'a, Message>>,
    tooltip_style: fn(&Theme) -> iced::widget::container::Style,
) -> Element<'a, Message> {
    let content = content.into();
    let anchor = hover_anchor(app.model_popover_hover);
    let tooltip = build_hover_tip(app, tooltip_style);
    let show = tooltip.is_some() && anchor.is_some();
    let tooltip = tooltip.unwrap_or_else(|| Space::new().into());
    let anchor = anchor.unwrap_or(HoverAnchor { x: 0.0, y: 0.0 });

    // 始终保留同一种根组件，只切换浮层可见性。若根据 hover 状态替换根组件，
    // Iced 会重建其下的模型列表，导致滚动状态在 tooltip 更新时回到顶部。
    PointLeftOverlay::new(content, tooltip)
        .show(show)
        .anchor(Point::new(anchor.x, anchor.y))
        .gap(12.0)
        .snap_within_viewport(true)
        .capture_events(false)
        .into()
}

pub(crate) fn hover_anchor(hover: &Option<ModelPopoverHover>) -> Option<HoverAnchor> {
    match hover {
        Some(ModelPopoverHover::Model { anchor, .. }) => *anchor,
        Some(ModelPopoverHover::Text { anchor, .. }) => *anchor,
        None => None,
    }
}

pub(crate) fn build_hover_tip<'a, Message: 'a>(
    app: Input<'a>,
    tooltip_style: fn(&Theme) -> iced::widget::container::Style,
) -> Option<Element<'a, Message>> {
    match app.model_popover_hover {
        Some(ModelPopoverHover::Text { text: label, .. }) => {
            Some(tooltip_text(label, tooltip_style))
        }
        Some(ModelPopoverHover::Model { provider_id, model_id, .. }) => {
            let provider = app.providers.iter().find(|p| &p.id == provider_id);

            if let Some(provider) = provider
                && let Some(model) = provider.models.iter().find(|m| &m.id == model_id)
            {
                let meta = desktop_i18n::__!(
                    desktop_i18n::I18n::new(app.desktop_locale),
                    "工具 %s · 图片输入 %s · 上下文限制 %u",
                    if model.toolcall { "✓" } else { "✕" },
                    if model.attachment { "✓" } else { "✕" },
                    model.context_limit
                )
                .expect("valid model metadata template");

                Some(
                    container(
                        column![
                            text(model.name.clone()).size(12).style(|_t: &Theme| {
                                iced::widget::text::Style { color: Some(Color::WHITE) }
                            }),
                            text(format!("{} / {}", provider.name, provider.id))
                                .size(11)
                                .wrapping(iced::widget::text::Wrapping::Word)
                                .style(|_t: &Theme| iced::widget::text::Style {
                                    color: Some(Color::WHITE.scale_alpha(0.72)),
                                }),
                            text(meta).size(11).wrapping(iced::widget::text::Wrapping::Word).style(
                                |_t: &Theme| iced::widget::text::Style {
                                    color: Some(Color::from_rgb8(255, 225, 80)),
                                }
                            ),
                        ]
                        .spacing(2)
                        .max_width(MODEL_HOVER_TOOLTIP_WIDTH),
                    )
                    .style(tooltip_style)
                    .padding([6, 8])
                    .width(Length::Fixed(MODEL_HOVER_TOOLTIP_WIDTH))
                    .into(),
                )
            } else {
                None
            }
        }
        None => None,
    }
}

fn tooltip_text<'a, Message: 'a>(
    label: &'a str,
    tooltip_style: fn(&Theme) -> iced::widget::container::Style,
) -> Element<'a, Message> {
    container(
        text(label)
            .size(12)
            .wrapping(iced::widget::text::Wrapping::Word)
            .style(|_t: &Theme| iced::widget::text::Style { color: Some(Color::WHITE) }),
    )
    .style(tooltip_style)
    .padding([6, 8])
    .width(Length::Fixed(MODEL_HOVER_TOOLTIP_WIDTH))
    .into()
}
