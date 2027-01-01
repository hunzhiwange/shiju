use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg;
use iced::widget::{Space, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_session::message::chat::input::slash_palette::SlashPaletteKind;
use desktop_session::message::chat::input::slash_palette::SlashPaletteSection;
use desktop_ui_controls::glass::ResolvedGlassTokens;
#[derive(Debug, Clone)]
pub enum Message {
    Select { kind: SlashPaletteKind, id: String },
    Expand(SlashPaletteKind),
}

const SCROLLBAR_WIDTH: f32 = 4.0;
const LIST_GUTTER_PX: f32 = 7.0;
const OVERLAY_WIDTH: f32 = 520.0;
const LIST_HEIGHT: f32 = 320.0;

fn kind_icon(kind: SlashPaletteKind) -> Icon {
    match kind {
        SlashPaletteKind::Skill => Icon::Star,
        SlashPaletteKind::Tool => Icon::Terminal,
        SlashPaletteKind::Mcp => Icon::HddNetwork,
        SlashPaletteKind::Model => Icon::Speedometer2,
        SlashPaletteKind::Acp => Icon::Robot,
    }
}

fn section_header_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().text.scale_alpha(0.55)) }
}

fn empty_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.extended_palette().secondary.base.text) }
}

fn query_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().primary) }
}

fn description_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().text.scale_alpha(0.58)) }
}

fn icon_style(theme: &Theme, _status: svg::Status) -> svg::Style {
    svg::Style { color: Some(theme.palette().text.scale_alpha(0.70)) }
}

fn show_more_style(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = super::styles::selectable_list_button_style(theme, status, false);
    style.text_color = theme.palette().text.scale_alpha(0.72);
    style
}

fn highlighted_slash_query(query: &str) -> String {
    format!("/{}", query.trim())
}

pub fn slash_palette_overlay(
    i18n: desktop_i18n::I18n,
    sections: &[SlashPaletteSection],
    query: &str,
    selected_index: usize,
    scroll_id: iced::widget::Id,
) -> Element<'static, Message> {
    slash_palette_overlay_with_glass(i18n, sections, query, selected_index, scroll_id, None)
}

pub fn slash_palette_overlay_with_glass(
    i18n: desktop_i18n::I18n,
    sections: &[SlashPaletteSection],
    query: &str,
    selected_index: usize,
    scroll_id: iced::widget::Id,
    glass: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let highlighted_query = highlighted_slash_query(query);

    let mut list = column![].spacing(6);
    if sections.is_empty() {
        list = list.push(text(i18n.__("没有匹配的项目")).size(13).style(empty_text_style));
    } else {
        let mut flat_index = 0usize;
        for section in sections {
            list = list.push(
                container(
                    text(i18n.__(match section.kind.label() {
                        "Skills" => "技能",
                        "Tools" => "工具",
                        "MCP" => "MCP 服务",
                        "Models" => "模型",
                        _ => "ACP 智能体",
                    }))
                    .size(11)
                    .style(section_header_style),
                )
                .padding(Padding::from([4, 8])),
            );

            for entry in &section.entries {
                let selected = flat_index == selected_index;
                flat_index += 1;

                let icon = svg::Svg::<Theme>::new(assets::get_icon(kind_icon(entry.kind)))
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0))
                    .style(icon_style);

                let i18n = i18n;
                let built_in = match (entry.kind, entry.id.as_str()) {
                    (SlashPaletteKind::Acp, "") => Some(("默认智能体", "清除 ACP 选择")),
                    _ => None,
                };
                let label = built_in
                    .map(|(label, _)| i18n.__(label).to_owned())
                    .unwrap_or_else(|| entry.label.clone());
                let mut label_col = column![text(label).size(13)].spacing(2);
                if let Some(description) = entry.description.as_deref().filter(|d| !d.is_empty()) {
                    label_col = label_col.push(
                        text(
                            built_in
                                .map(|(_, source)| i18n.__(source))
                                .unwrap_or(description)
                                .to_string(),
                        )
                        .size(11)
                        .style(description_text_style),
                    );
                }

                let row_content =
                    row![icon, label_col].spacing(8).align_y(iced::alignment::Vertical::Center);

                let kind = entry.kind;
                let id = entry.id.clone();
                let btn = button(row_content)
                    .width(Length::Fill)
                    .padding([6, 10])
                    .style(move |theme, status| {
                        super::styles::selectable_list_button_style(theme, status, selected)
                    })
                    .on_press(Message::Select { kind, id });
                list = list.push(btn);
            }

            if section.hidden_count > 0 {
                let kind = section.kind;
                let label = desktop_i18n::__!(i18n, "再显示 %u 项", section.hidden_count)
                    .expect("valid slash count template");
                let more = button(text(label).size(12))
                    .width(Length::Fill)
                    .padding([4, 10])
                    .style(show_more_style)
                    .on_press(Message::Expand(kind));
                list = list.push(more);
            }

            list = list.push(Space::new().height(Length::Fixed(2.0)));
        }
    }

    let glass_style = glass.map(super::styles::popover_glass_style);
    container(
        column![
            container(text(highlighted_query).size(12).style(query_text_style)).padding([4, 8]),
            scrollable(container(list).padding([0.0, LIST_GUTTER_PX]))
                .id(scroll_id)
                .height(Length::Fixed(LIST_HEIGHT))
                .direction(Direction::Vertical(
                    Scrollbar::new().width(SCROLLBAR_WIDTH).scroller_width(SCROLLBAR_WIDTH),
                )),
        ]
        .spacing(6),
    )
    .padding([6, 8])
    .width(Length::Fixed(OVERLAY_WIDTH))
    .style(move |theme| glass_style.unwrap_or_else(|| super::styles::popover_style(theme)))
    .into()
}
