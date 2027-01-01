use super::color_menu::{DEFAULT_COLOR, color_picker_panel_on_select, palette_button};
use crate::app::Message;
use crate::app::components::system_settings_common::rounded_action_btn_style;
use crate::app::i18n::I18n;
use desktop_ui_controls::overlays::BelowOverlay;
use iced::Element;
use iced::widget::{button, text};

pub(in crate::app) fn draft_value(color: Option<[u8; 3]>) -> String {
    color.map_or_else(
        || DEFAULT_COLOR.to_owned(),
        |[red, green, blue]| format!("#{red:02X}{green:02X}{blue:02X}"),
    )
}

pub(super) fn control<'a>(
    i18n: I18n,
    value: Option<&'a str>,
    enabled: bool,
    open: Message,
    close: Message,
    change: impl Fn(String) -> Message + Clone + Send + Sync + 'static,
    save: impl Fn(Option<[u8; 3]>) -> Message + Clone + Send + Sync + 'static,
) -> Element<'a, Message> {
    let expanded = value.is_some();
    let trigger = palette_button(
        i18n.__("标题颜色"),
        expanded,
        enabled.then(|| if expanded { close.clone() } else { open }),
    );
    match value {
        Some(value) => popover(i18n, trigger, value, close, change, save, !enabled),
        None => trigger,
    }
}

pub(super) fn popover<'a>(
    i18n: I18n,
    trigger: Element<'a, Message>,
    value: &'a str,
    close: Message,
    change: impl Fn(String) -> Message + Clone + Send + Sync + 'static,
    save: impl Fn(Option<[u8; 3]>) -> Message + Clone + Send + Sync + 'static,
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
    let picker = color_picker_panel_on_select(i18n, value, change, select, Some(reset.into()));
    BelowOverlay::new(trigger, picker)
        .show(true)
        .gap(6.0)
        .within_window()
        .capture_keyboard()
        .dismiss_on_escape()
        .on_close(close)
        .into()
}
