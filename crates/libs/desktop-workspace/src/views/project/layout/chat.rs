//! 聊天区域布局模块
//!
//! 本模块负责构建项目视图中的聊天界面区域，包括聊天面板、待办事项和输入面板的布局。
//! 该模块是项目视图布局系统的核心组成部分，为用户提供交互式聊天体验。

use iced::border::Border;
use iced::widget::{Space, column, container};
use iced::{Background, Element, Length, Padding, Theme};

use desktop_theme::theme_catalog::ChromeStyleOverrides;

use super::styles::work_surface_style;

pub fn conversation_layout<'a, Message: 'a>(
    transcript: Element<'a, Message>,
    composer: Option<Element<'a, Message>>,
    transcript_padding: f32,
    composer_bottom_padding: f32,
    center_empty_conversation: bool,
) -> Element<'a, Message> {
    let transcript = container(transcript)
        .width(Length::Fill)
        .height(Length::FillPortion(2))
        .padding(transcript_padding);
    let mut content = column![transcript].width(Length::Fill).height(Length::Fill);
    if let Some(composer) = composer {
        content = content.push(
            container(composer).width(Length::Fill)
                .padding(Padding { bottom: composer_bottom_padding, ..Padding::ZERO }),
        );
    }
    if center_empty_conversation {
        content = content.push(Space::new().height(Length::FillPortion(1)));
    }
    content.into()
}

/// 构建聊天区域的完整布局
///
/// 该函数创建聊天界面区域的完整视图，包含聊天消息面板、待办事项浮动栏、
/// 待办面板和输入面板。布局采用垂直排列，聊天区域占据主要空间，
/// 输入面板根据内容自适应高度。
///
/// # 返回值
///
/// 返回一个 `Element<Message>`，代表完整的聊天区域视图，可直接嵌入到更大的布局中
///
/// # 布局结构
///
/// ```text
/// ┌─────────────────────────────────┐
/// │  聊天视图区域 (chat_view)        │
/// │  包含聊天消息面板                │
/// │  待办浮动栏 (底部对齐)           │
/// ├─────────────────────────────────┤
/// │  待办面板 (todo_panel)           │
/// ├─────────────────────────────────┤
/// │  输入面板 (input_panel)          │
/// └─────────────────────────────────┘
/// ```
///
/// # 样式特性
///
/// - 背景色使用主题的背景色
/// - 四角使用统一的圆角，避免聊天区左上角出现直角接缝
pub fn chat_area<'a, Message: 'a>(
    chat: Element<'a, Message>, input: Element<'a, Message>, work_mode: bool, chrome: ChromeStyleOverrides,
    empty: bool,
    corner_radius: f32,
    chat_content_pad: f32,
) -> Element<'a, Message> {
    let radius = corner_radius + 4.0;
    let use_work_surface = work_mode && chrome.panel_bg.is_none();

    let chat_area = conversation_layout(chat, Some(input), chat_content_pad, 16.0, empty);

    // 应用样式并返回最终布局
    container(chat_area)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |theme: &Theme| {
            let mut style = chat_area_style(theme, radius, Some(&chrome));
            if use_work_surface {
                style.background = work_surface_style(theme).background;
            }
            style
        })
        .into()
}

fn chat_area_style(
    theme: &Theme,
    radius: f32,
    chrome: Option<&ChromeStyleOverrides>,
) -> container::Style {
    let default_bg = desktop_theme::theme_catalog::panel_surface_color(theme, 0.985);
    let background = chrome.and_then(|c| c.panel_bg).unwrap_or(default_bg);
    let border = chrome.and_then(|c| c.panel_border);
    container::Style {
        background: Some(Background::Color(background)),
        border: Border {
            width: if border.is_some() { 1.0 } else { 0.0 },
            color: border.unwrap_or(iced::Color::TRANSPARENT),
            radius: radius.into(),
        },
        ..Default::default()
    }
}

#[cfg(test)]
#[path="chat_tests.rs"] mod chat_tests;
