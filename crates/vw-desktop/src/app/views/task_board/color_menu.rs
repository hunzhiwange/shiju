use super::style::toolbar_icon_action;
use crate::app::Message;
use desktop_assets::assets::Icon;
use iced::Element;

pub(super) use crate::app::components::system_settings::task_settings::catalog::{
    DEFAULT_COLOR, color_picker_panel, color_picker_panel_on_select, palette_color,
};

pub(super) fn palette_button<'a>(
    label: &'a str,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    toolbar_icon_action(Icon::Palette, label, open, on_press)
}
