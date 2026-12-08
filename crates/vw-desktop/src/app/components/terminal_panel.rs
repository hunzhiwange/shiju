//! Terminal view assembly and local message mapping.
use crate::app::{App, Message};
use crate::app::message::ViewMessage;
#[cfg(not(target_arch = "wasm32"))]
use desktop_assets::assets::Icon;
#[cfg(not(target_arch = "wasm32"))]
use desktop_terminal::terminal_panel::TAB_HEIGHT;
#[cfg(not(target_arch = "wasm32"))]
use desktop_ui_controls::system_settings_common::{icon_svg, icons::icon_btn_style};
#[cfg(not(target_arch = "wasm32"))]
use iced::{
    Alignment, Border, Color, Element, Theme, padding,
    widget::{button, container, row, svg, text},
};

#[cfg(not(target_arch = "wasm32"))]
mod workspace;

pub fn view(app: &App) -> iced::Element<'_, Message> {
    surface(app, false)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resource_view(app: &App) -> iced::Element<'_, Message> {
    surface(app, true)
}

fn surface(app: &App, resource_tab: bool) -> iced::Element<'_, Message> {
    use desktop_terminal::terminal_panel;

    let input = desktop_terminal::ViewInput {
        tabs: &app.terminal.tabs,
        active_id: app.terminal.active_id,
        is_visible: resource_tab || app.terminal.is_visible,
        height: app.terminal.height,
        tab_context_menu_id: app.terminal.tab_context_menu_id,
        tab_context_menu_pos: app.terminal.tab_context_menu_pos,
        desktop_locale: app.general_settings.desktop_locale,
        focused: app.focus_area == crate::app::FocusArea::Terminal,
        #[cfg(not(target_arch = "wasm32"))]
        panes: &app.terminal.panes,
        #[cfg(not(target_arch = "wasm32"))]
        content_menu: app.terminal.content_menu,
        #[cfg(not(target_arch = "wasm32"))]
        is_fullscreen: app.terminal.is_fullscreen,
    };
    #[cfg(not(target_arch = "wasm32"))]
    if input.is_visible {
        let chat_actions = app.navigation_tabs.screen == crate::app::Screen::Project
            && !app.navigation_panels.show_system_settings;
        let content = workspace::view(app, resource_tab, move || {
            terminal_panel::panes_view_with_launch(
                input,
                chat_actions,
                !resource_tab,
                map_message,
                move |pane| crate::app::cli_workbench::terminal_launch_menu(app, pane),
            )
        });
        return terminal_panel::with_rename_overlay(input, content, map_message);
    }
    terminal_panel::view(input).map(map_message)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn group_tab<'a>(
    label: impl text::IntoFragment<'a>,
    selected: bool,
    select: Option<Message>,
    close: Option<Element<'a, Message>>,
    indicators: impl IntoIterator<Item = Element<'a, Message>>,
) -> Element<'a, Message> {
    // Offset the text baseline to align the visible glyphs with the centered icons.
    let label = container(text(label).size(13).wrapping(text::Wrapping::None))
        .center_y(TAB_HEIGHT)
        .padding(padding::bottom(4));
    let content = row![
        icon_svg(Icon::Terminal, 13.0).style(move |theme: &Theme, _| svg::Style {
            color: Some(group_tab_foreground(theme, selected)),
        }),
        label,
    ]
    .extend(indicators)
    .spacing(6)
    .align_y(Alignment::Center);
    let tab = button(content)
        .padding([0, 8])
        .style(move |theme, status| button::Style {
            text_color: group_tab_foreground(theme, selected),
            border: Border::default().rounded(5),
            ..icon_btn_style(theme, status)
        })
        .on_press_maybe(select);
    container(row![tab].extend(close).align_y(Alignment::Center))
        .padding(2)
        .style(move |theme| {
            let background = theme.extended_palette().background;
            container::Style {
                background: selected.then(|| background.weak.color.into()),
                border: if selected {
                    Border::default().rounded(7).width(1).color(background.strong.color)
                } else {
                    Border::default()
                },
                ..Default::default()
            }
        })
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn group_tab_foreground(theme: &Theme, selected: bool) -> Color {
    theme.palette().text.scale_alpha(if selected { 1.0 } else { 0.72 })
}

fn map_message(message: desktop_terminal::message::Message) -> Message {
    use desktop_terminal::message::Message as Local;
    match message {
        Local::Terminal(message) => Message::Terminal(message),
        Local::Batch(messages) => Message::Batch(messages.into_iter().map(map_message).collect()),
        Local::Hide => Message::View(ViewMessage::ToggleTerminalPanel),
    }
}
