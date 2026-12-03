use super::style::{muted_icon, toolbar_icon_button};
use crate::app::Message;
use crate::app::components::system_settings_common::icon_svg;
use desktop_assets::assets::Icon;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::Element;
use iced::widget::{button, container, text, tooltip};

pub(super) use crate::app::components::system_settings::task_settings::catalog::{
    DEFAULT_COLOR, color_picker_panel, color_picker_panel_on_select, palette_color,
};

pub(super) fn palette_button<'a>(
    label: &'a str,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let trigger = button(container(icon_svg(Icon::Palette, 14.0).style(muted_icon)).center(16.0))
        .padding(7)
        .style(move |theme, status| toolbar_icon_button(theme, status, open))
        .on_press_maybe(on_press);
    if open {
        trigger.into()
    } else {
        tooltip(trigger, text(label).size(12), tooltip::Position::Bottom)
            .gap(5)
            .padding(6)
            .style(tooltip_dark_style)
            .into()
    }
}
