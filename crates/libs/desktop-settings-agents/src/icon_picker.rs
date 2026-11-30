use crate::message::Event;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::{agent_icons, overlays::BelowOverlay, system_settings_common::*};
use iced::widget::{button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Theme};

pub(crate) fn view<'a>(
    i18n: I18n,
    selected: Option<&str>,
    default_preview: impl Fn() -> Element<'a, Event>,
    open: bool,
    on_toggle: Option<Event>,
    on_close: Event,
    on_select: impl Fn(Option<String>) -> Event,
) -> Element<'a, Event> {
    let selected = selected.filter(|id| agent_icons::find(id).is_some());
    let trigger = button(
        row![
            selected
                .and_then(agent_icons::find)
                .map_or_else(&default_preview, |icon| agent_icons::glyph(icon, 18.0)),
            agent_icons::glyph(Icon::ChevronDown, 11.0),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .style(rounded_action_btn_style)
    .padding([8, 12])
    .on_press_maybe(if open { Some(on_close.clone()) } else { on_toggle });
    if !open {
        return trigger.into();
    }

    let option = |name: &'static str, id: Option<&str>, icon: Option<Icon>| -> Element<'a, Event> {
        let active = selected == id;
        let preview = match icon {
            Some(icon) if active => icon_svg(icon, 18.0)
                .style(|theme: &Theme, _| iced::widget::svg::Style {
                    color: Some(theme.extended_palette().primary.base.text),
                })
                .into(),
            Some(icon) => agent_icons::glyph(icon, 18.0),
            None => default_preview(),
        };
        tooltip(
            button(container(preview).center(18))
                .padding(8)
                .style(if active { primary_action_btn_style } else { rounded_action_btn_style })
                .on_press(on_select(id.map(str::to_owned))),
            container(text(i18n.__(name)).size(12)).padding(6).style(settings_panel_style),
            tooltip::Position::Top,
        )
        .into()
    };
    let choices = std::iter::once(option("默认", None, None))
        .chain(agent_icons::choices().map(|(id, icon, name)| option(name, Some(id), Some(icon))));
    let popup = container(
        column![settings_field_label(i18n.__("选择图标")), row(choices).spacing(5).wrap()]
            .spacing(8),
    )
    .padding(12)
    .width(253)
    .style(settings_modal_card_style);
    BelowOverlay::new(trigger, popup)
        .show(true)
        .gap(6.0)
        .within_window()
        .dismiss_on_escape()
        .on_close(on_close)
        .into()
}
