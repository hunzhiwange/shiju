//! 代码模式的聊天区和工作区资源面板布局。

use iced::widget::{container, mouse_area, row};
use iced::{Element, Length};

use super::super::handles::HResizeHandle;

#[derive(Clone, Copy)]
pub struct MainLayout {
    pub chat_fullscreen: bool,
    pub resources_expanded: bool,
    pub resources_width: Option<f32>,
    pub split_ratio: f32,
}

pub fn main_area<'a, Message: Clone + 'static>(
    state: MainLayout,
    chat: Element<'a, Message>,
    resources: Option<Element<'a, Message>>,
    split_drag: Message,
    spacing: f32,
) -> Element<'a, Message> {
    let chat = container(chat).width(Length::Fill).height(Length::Fill);
    let Some(resources) = resources.filter(|_| !state.chat_fullscreen) else {
        return chat.into();
    };
    if state.resources_expanded {
        return resources;
    }

    let resources = container(resources).height(Length::Fill);
    let divider = mouse_area(HResizeHandle).on_press(split_drag);
    let panels = if let Some(width) = state.resources_width {
        row![chat, divider, resources.width(Length::Fixed(width))]
    } else {
        let left = (state.split_ratio * 1_000.0) as u16;
        let right = 1_000u16.saturating_sub(left).max(1);
        row![
            chat.width(Length::FillPortion(left.max(1))),
            divider,
            resources.width(Length::FillPortion(right)),
        ]
    };
    panels.spacing(spacing).width(Length::Fill).height(Length::Fill).into()
}
