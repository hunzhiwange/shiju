use super::layout::{message_footer, message_layout};
use super::styles::{ChatSkinKind, MESSAGE_TEXT_SIZE, wechat_bubble_color};
use desktop_assets::assets::Icon;
use desktop_chat_tools::tool_text_support::chat_text_font;
use desktop_ui_controls::icons::icon_svg;
use iced::widget::{Space, column, container, row, text as iced_text};
use iced::{Alignment, Element, Length};

pub(super) struct MessageRow<'a, M> {
    pub bubble_inner: Element<'a, M>,
    pub meta: Option<Element<'a, M>>,
    pub badge: Option<Element<'a, M>>,
    pub actions: Vec<Element<'a, M>>,
    pub is_user: bool,
}

impl<'a, M: 'a> MessageRow<'a, M> {
    pub fn view(
        self,
        skin: Option<ChatSkinKind>,
        dark: bool,
        i18n: desktop_i18n::I18n,
    ) -> Element<'a, M> {
        let Self { bubble_inner, meta, badge, actions, is_user } = self;
        match skin {
            Some(ChatSkinKind::Qq2009) => {
                let label = if is_user { "你" } else { "助手" };
                let name = i18n.__(label).to_owned();
                let color = match (is_user, dark) {
                    (true, false) => iced::Color::from_rgb8(0, 119, 82),
                    (false, false) => iced::Color::from_rgb8(36, 55, 165),
                    (true, true) => iced::Color::from_rgb8(99, 230, 187),
                    (false, true) => iced::Color::from_rgb8(135, 196, 255),
                };
                let heading = row![iced_text(name).size(13).color(color)]
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .extend(meta)
                    .extend(badge)
                    .push(Space::new().width(Length::Fill))
                    .extend(actions);
                column![heading, bubble_inner].spacing(4).into()
            }
            Some(ChatSkinKind::Wechat) => {
                let bubble = wechat_message(bubble_inner, is_user, dark);
                let mut line = column![].width(Length::Fill).spacing(6);
                if let Some(meta) = meta {
                    line = line.push(container(meta).center_x(Length::Fill));
                }
                line = line.push(bubble);
                if let Some(footer) = message_footer(None, badge, actions, is_user) {
                    line = line.push(container(footer).width(Length::Fill).padding([0, 51]));
                }
                line.into()
            }
            _ => {
                message_layout(bubble_inner, message_footer(meta, badge, actions, is_user), is_user)
            }
        }
    }
}

// The selectable editor fills its parent. Measure short lines with the chat font
// so mixed scripts and emoji get the same advance widths as in the editor.
pub(super) fn wechat_width(
    content: &str,
    sent: bool,
    rich: bool,
    attachments: bool,
    limit: Option<f32>,
) -> Option<f32> {
    use iced::advanced::text::{Paragraph as _, Shaping, Wrapping};
    if rich {
        return None;
    }
    if attachments || content.len() >= 256 || content.contains('\n') {
        return limit;
    }
    let width = iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::text::Text {
        content,
        bounds: iced::Size::INFINITE,
        size: MESSAGE_TEXT_SIZE.into(),
        line_height: Default::default(),
        font: chat_text_font(),
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
    .min_width()
    .ceil();
    let minimum = if sent { 44.0 } else { 120.0 };
    Some((width + 30.0).max(minimum).min(limit.unwrap_or(f32::INFINITY)))
}

fn wechat_message<'a, M: 'a>(bubble: Element<'a, M>, sent: bool, dark: bool) -> Element<'a, M> {
    use iced::widget::svg;
    let fill = wechat_bubble_color(sent, dark);
    let path = if sent { "M0 0L7 6L0 12Z" } else { "M7 0L0 6L7 12Z" };
    let tail = svg(svg::Handle::from_memory(
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 7 12"><path d="{path}"/></svg>"#
        )
        .into_bytes(),
    ))
    .width(7)
    .height(12)
    .style(move |_, _| svg::Style { color: Some(fill) });
    let tail = container(tail).padding(iced::Padding::default().top(13));
    let icon = if sent { Icon::Person } else { Icon::Robot };
    let avatar = container(
        icon_svg(icon, 23.0).style(|_, _| svg::Style { color: Some(iced::Color::WHITE) }),
    )
    .center_x(38)
    .center_y(38)
    .style(move |_| {
        let bg = if sent { iced::color!(0x42786c) } else { iced::color!(0x526683) };
        container::background(bg).border(iced::border::rounded(4))
    });
    let gap = Space::new().width(6);
    // Reserve the avatar and tail first. The wrapper gives the bubble loose
    // limits so its measured maximum still applies on either side.
    let alignment = if sent { Alignment::End } else { Alignment::Start };
    let slot = container(bubble).width(Length::Fill).align_x(alignment);
    let line = if sent {
        row![slot, tail, gap, avatar]
    } else {
        row![avatar, gap, tail, slot]
    };
    line.width(Length::Fill).into()
}
