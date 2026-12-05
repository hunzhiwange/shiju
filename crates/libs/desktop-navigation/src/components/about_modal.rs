//! 关于对话框与应用信息复制。

use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button, settings_group_card,
    settings_modal_header, settings_modal_layout, settings_modal_overlay,
    settings_muted_text_style,
};
#[derive(Debug, Clone)]
pub enum Message { Close, CopyCode(String) }
pub struct Input { pub desktop_locale: config_ui::DesktopLocale, pub last_copied_code_hash: Option<u64> }
use iced::widget::{button, column, container, row, text, text::Wrapping};
use iced::{Alignment, Element, Length};
use std::hash::{Hash, Hasher};

const APP_NAME: &str = "ShiJu";
const APP_VERSION: &str = product_version::VERSION;
const ABOUT_TITLE: &str = "关于识矩";
const ABOUT_SUBTITLE: &str =
    "自主代理运行时，连接桌面端、CLI、网关服务和长驻守护进程。";
const ABOUT_DESCRIPTION: &str = "项目包含桌面应用、命令行入口、HTTP/WebSocket 网关、任务与记忆管理、通信通道、模型/提供商解析、ACP 桥接和跨平台 WebView helper。";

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

/// 复制反馈由当前文案的哈希匹配决定。
pub fn view<'a>(app: &Input) -> Element<'a, Message> {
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
    let card = settings_modal_layout(header, body, Some(actions.into())).width(560).height(300);

    settings_modal_overlay(None, close_message, container(card).padding(12))
}

#[cfg(test)]
#[path="about_modal_tests.rs"] mod tests;
