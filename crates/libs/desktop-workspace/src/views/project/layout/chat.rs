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

pub fn chat_area<'a, Message: 'a>(
    chat: Element<'a, Message>, input: Element<'a, Message>, work_mode: bool, chrome: ChromeStyleOverrides,
    empty: bool,
    corner_radius: f32,
    chat_content_pad: f32,
) -> Element<'a, Message> {
    let radius = corner_radius + 4.0;
    let use_work_surface = work_mode && chrome.panel_bg.is_none();

    let chat_area = conversation_layout(chat, Some(input), chat_content_pad, 16.0, empty);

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
