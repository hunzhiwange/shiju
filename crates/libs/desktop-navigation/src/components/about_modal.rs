use desktop_ui_controls::glass::{
    GlassElevation, ResolvedGlassTokens, glass_container_style, specular_rim_overlay,
};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_group_card,
    settings_modal_header, settings_modal_layout, settings_modal_overlay,
    settings_muted_text_style,
};
#[derive(Debug, Clone)]
pub enum Message {
    Close,
    CopyCode(String),
}
pub struct Input {
    pub desktop_locale: config_ui::DesktopLocale,
    pub last_copied_code_hash: Option<u64>,
}
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Space, Stack, button, column, container, mouse_area, opaque, row, scrollable, stack, text,
    text::Wrapping,
};
use iced::{Alignment, Background, Element, Length};
use std::hash::{Hash, Hasher};

const APP_NAME: &str = "ShiJu";
const APP_VERSION: &str = product_version::VERSION;
const ABOUT_TITLE: &str = "关于识矩";
const ABOUT_SUBTITLE: &str = "自主代理运行时，连接桌面端、CLI、网关服务和长驻守护进程。";
const ABOUT_DESCRIPTION: &str = "项目包含桌面应用、命令行入口、HTTP/WebSocket 网关、任务管理、通信通道、模型/提供商解析、ACP 桥接和跨平台 WebView helper。";

fn about_copy_text(i18n: desktop_i18n::I18n) -> String {
    format!(
        "{APP_NAME} v{APP_VERSION}\n{}\n\n{}",
        i18n.__(ABOUT_SUBTITLE),
        i18n.__(ABOUT_DESCRIPTION)
    )
}

fn hash_copy_text(content: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut hasher);
    hasher.finish()
}

pub fn about_modal_card_glass_style(
    tokens: &ResolvedGlassTokens,
) -> iced::widget::container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, 24.0)
}

pub fn view<'a>(app: &Input) -> Element<'a, Message> {
    view_with_glass(app, None)
}

pub fn view_with_glass<'a>(
    app: &Input,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, Message> {
    let close_message = Message::Close;
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let copy_text = about_copy_text(i18n);
    let copy_label = if app.last_copied_code_hash == Some(hash_copy_text(&copy_text)) {
        "✓"
    } else {
        "复制应用信息"
    };
    let header = settings_modal_header(
        text(i18n.__(ABOUT_TITLE)).size(20),
        settings_close_button(close_message.clone()),
    );
    let body = column![
        text(format!("{APP_NAME} v{APP_VERSION}")).size(15),
        text(i18n.__(ABOUT_SUBTITLE))
            .size(13)
            .width(Length::Fill)
            .wrapping(Wrapping::WordOrGlyph)
            .style(settings_muted_text_style),
        settings_group_card(
            container(
                text(i18n.__(ABOUT_DESCRIPTION))
                    .size(13)
                    .width(Length::Fill)
                    .wrapping(Wrapping::WordOrGlyph),
            )
            .padding([12, 0]),
        ),
    ]
    .spacing(12);
    let actions = container(
        row![
            button(text(i18n.__(copy_label)).size(13))
                .on_press(Message::CopyCode(copy_text))
                .padding([8, 14])
                .style(rounded_action_btn_style),
            button(text(i18n.__("关闭")).size(13))
                .on_press(close_message.clone())
                .padding([8, 14])
                .style(primary_action_btn_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap(),
    )
    .align_right(Length::Fill);

    if let Some(tokens) = tokens {
        let gutter = [0, 7];
        let header_el = container(header).padding(gutter).width(Length::Fill);
        let body_el = scrollable(container(body).padding(gutter).width(Length::Fill))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .width(Length::Fill)
            .height(Length::Fill);
        let footer_el = container(actions).padding(gutter).width(Length::Fill);
        let content = column![header_el, body_el, footer_el]
            .spacing(16)
            .width(Length::Fill)
            .height(Length::Fill);

        let card_style = about_modal_card_glass_style(tokens);
        let card_base =
            container(content).padding([22, 24]).width(560).height(300).style(move |_| card_style);
        let card: Element<'a, Message> = if tokens.specular_top.a > 0.001 {
            Stack::new()
                .push(card_base)
                .push(specular_rim_overlay(tokens, GlassElevation::Elevated, 24.0))
                .into()
        } else {
            card_base.into()
        };

        let backdrop_color = tokens.modal_backdrop;
        let backdrop = opaque(
            mouse_area(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(backdrop_color)),
                        ..Default::default()
                    }),
            )
            .on_press(close_message),
        );
        let centered = opaque(
            container(container(card).padding(12))
                .padding(12)
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        );
        return stack![backdrop, centered].into();
    }

    let card = settings_modal_layout(header, body, Some(actions.into())).width(560).height(300);

    settings_modal_overlay(None, close_message, container(card).padding(12))
}

#[cfg(test)]
#[path = "about_modal_tests.rs"]
mod tests;
