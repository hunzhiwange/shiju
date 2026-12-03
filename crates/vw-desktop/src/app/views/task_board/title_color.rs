use super::color_menu::{DEFAULT_COLOR, color_picker_panel_on_select};
use crate::app::Message;
use crate::app::components::system_settings_common::{
    rounded_action_btn_style, settings_close_button, settings_modal_card, settings_modal_header,
};
use crate::app::i18n::I18n;
use desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape_and_backdrop_dismiss;
use iced::widget::{button, column, container, text};
use iced::{Element, Font, Length};

pub(in crate::app) fn draft_value(color: Option<[u8; 3]>) -> String {
    color.map_or_else(
        || DEFAULT_COLOR.to_owned(),
        |[red, green, blue]| format!("#{red:02X}{green:02X}{blue:02X}"),
    )
}

pub(super) fn modal<'a>(
    i18n: I18n,
    base: Element<'a, Message>,
    value: &'a str,
    close: Message,
    change: impl Fn(String) -> Message + Clone + 'a,
    save: impl Fn(Option<[u8; 3]>) -> Message + Clone + 'a,
    pending: bool,
) -> Element<'a, Message> {
    let reset = button(text(i18n.__("恢复默认颜色")).size(13))
        .style(rounded_action_btn_style)
        .padding([7, 10])
        .on_press_maybe((!pending).then(|| save(None)));
    let select = move |color: iced::Color| {
        (!pending).then(|| {
            let [red, green, blue, _] = color.into_rgba8();
            save(Some([red, green, blue]))
        })
    };
    let header = settings_modal_header(
        text(i18n.__("标题颜色"))
            .size(15)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
        settings_close_button(close.clone()),
    );
    let picker = color_picker_panel_on_select(i18n, value, change, select, Some(reset.into()))
        .width(Length::Fill)
        .padding(0)
        .style(|_| container::Style::default());
    let card = settings_modal_card(column![header, picker].spacing(12))
        .padding(14)
        .width(Length::Fill)
        .max_width(302);
    settings_modal_overlay_with_escape_and_backdrop_dismiss(base, close, card)
}
