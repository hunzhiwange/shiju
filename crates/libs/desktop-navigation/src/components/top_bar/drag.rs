//! 桌面应用顶部栏的按钮、菜单与窗口交互控件。

use super::Message;
use iced::widget::{Space, container, mouse_area};
use iced::{Element, Length};

#[cfg(target_os = "macos")]
pub fn traffic_light_spacer() -> Element<'static, Message> {
    let content: Element<'static, Message> =
        container(Space::new()).width(Length::Fixed(75.0)).height(Length::Fill).into();
    mouse_area(content).on_press(Message::WindowDragPressed).into()
}

#[cfg(not(target_os = "macos"))]
pub fn traffic_light_spacer() -> Element<'static, Message> {
    Space::new().width(Length::Fixed(0.0)).into()
}

pub fn drag_spacer() -> Element<'static, Message> {
    let content: Element<'static, Message> =
        container(Space::new()).width(Length::Fill).height(Length::Fill).into();
    mouse_area(content).on_press(Message::WindowDragPressed).into()
}
