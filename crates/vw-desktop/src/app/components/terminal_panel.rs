use crate::app::{App, Message};
use crate::app::message::ViewMessage;
#[cfg(not(target_arch = "wasm32"))]
use desktop_assets::assets::Icon;
#[cfg(not(target_arch = "wasm32"))]
use desktop_terminal::terminal_panel::{TAB_HEIGHT, TAB_TOOLBAR_BUTTON_WIDTH};
#[cfg(not(target_arch = "wasm32"))]
use crate::app::message::TerminalMessage;
#[cfg(not(target_arch = "wasm32"))]
use desktop_ui_controls::single_line_label::SingleLineLabel;
#[cfg(not(target_arch = "wasm32"))]
use desktop_ui_controls::system_settings_common::{icon_svg, icons::icon_btn_style};
#[cfg(not(target_arch = "wasm32"))]
use desktop_ui_controls::tab_overflow::Tab;
#[cfg(not(target_arch = "wasm32"))]
use iced::{
    Alignment, Border, Color, Element, Length, Point, Theme,
    widget::{Space, button, container, hover, row, svg},
};

#[cfg(not(target_arch = "wasm32"))]
mod workspace;
#[cfg(not(target_arch = "wasm32"))]
mod group_strip;
#[cfg(all(test, unix, not(target_arch = "wasm32")))]
mod drop_tests;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use group_strip::group_strip;

#[cfg(not(target_arch = "wasm32"))]
const GROUP_TAB_PADDING: f32 = 2.0;
#[cfg(not(target_arch = "wasm32"))]
const GROUP_TAB_HEIGHT: f32 = TAB_HEIGHT + 2.0 * GROUP_TAB_PADDING;

pub fn view(app: &App) -> iced::Element<'_, Message> {
    surface(app, false)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn resource_view(app: &App) -> iced::Element<'_, Message> {
    surface(app, true)
}

fn surface(app: &App, resource_tab: bool) -> iced::Element<'_, Message> {
    use desktop_terminal::terminal_panel;

    #[cfg(not(target_arch = "wasm32"))]
    let group = if resource_tab {
        app.terminal.resource_group()
    } else {
        Some(crate::app::terminal::dock_group(app))
    };
    #[cfg(not(target_arch = "wasm32"))]
    let Some((group, panes)) = group.and_then(|id| Some((id, app.terminal.group_panes(id)?))) else {
        return iced::widget::Space::new().into();
    };
    #[cfg(not(target_arch = "wasm32"))]
    let active_group = group == app.terminal.active_group();
    #[cfg(target_arch = "wasm32")]
    let active_group = true;
    #[cfg(not(target_arch = "wasm32"))]
    let active_id = panes.grid.get(panes.focused).and_then(|pane| pane.active_id);
    #[cfg(target_arch = "wasm32")]
    let active_id = app.terminal.active_id;

    let input = desktop_terminal::ViewInput {
        tabs: &app.terminal.tabs,
        active_id,
        is_visible: resource_tab || app.terminal.is_visible,
        height: app.terminal.height,
        tab_context_menu_id: active_group.then_some(app.terminal.tab_context_menu_id).flatten(),
        tab_context_menu_pos: active_group.then_some(app.terminal.tab_context_menu_pos).flatten(),
        desktop_locale: app.general_settings.desktop_locale,
        focused: active_group && app.focus_area == crate::app::FocusArea::Terminal,
        #[cfg(not(target_arch = "wasm32"))]
        panes,
        #[cfg(not(target_arch = "wasm32"))]
        content_menu: active_group.then_some(app.terminal.content_menu).flatten(),
        #[cfg(not(target_arch = "wasm32"))]
        content_menu_link: active_group
            .then_some(app.terminal.content_menu_link.as_ref())
            .flatten(),
        #[cfg(not(target_arch = "wasm32"))]
        is_fullscreen: !resource_tab && app.terminal.is_fullscreen,
    };
    #[cfg(not(target_arch = "wasm32"))]
    if input.is_visible {
        let chat_actions = app.navigation_tabs.screen == crate::app::Screen::Project
            && !app.navigation_panels.show_system_settings;
        let content = workspace::view(app, group, resource_tab, move || {
            terminal_panel::panes_view_with_launch(
                input,
                chat_actions,
                !resource_tab,
                map_message,
                move |pane| crate::app::cli_workbench::terminal_launch_menu(app, group, pane),
                move |pane, tab, (header, body)| {
                    let header = file_drop_target(app, header, move |paths| {
                        Message::Terminal(TerminalMessage::OpenDroppedPaths(
                            panes.instance.clone(),
                            pane,
                            paths,
                        ))
                    });
                    let body = match tab {
                        Some(id) => file_drop_target(app, body, move |paths| {
                            Message::Terminal(TerminalMessage::PasteDroppedPaths(
                                id, paths,
                            ))
                        }),
                        None => body,
                    };
                    (header, body)
                },
            )
        });
        let content = terminal_panel::with_rename_overlay(input, content, map_message);
        return if app.terminal.is_resource_tab_visible() {
            content.map(move |message| Message::TerminalGroup(group, Box::new(message)))
        } else {
            content
        };
    }
    terminal_panel::view(input).map(map_message)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn file_drop_target<'a>(
    app: &App,
    content: Element<'a, Message>,
    message: impl Fn(Vec<std::path::PathBuf>) -> Message + 'a,
) -> Element<'a, Message> {
    use desktop_chat_input::input_panel::drop_area::DropArea;

    let paths = &app.file_tree_interaction.dragging_file_paths;
    let on_release = (!paths.is_empty()).then(|| message(paths.iter().map(Into::into).collect()));
    let area = DropArea::new(content, on_release, None, false)
        .on_native_drop(move |path| message(vec![path]))
        .capture_release();
    #[cfg(target_os = "macos")]
    let area = area.with_native_cursor(desktop_file_tree::native_drop::cursor_position);
    Element::new(area)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn terminal_header_drop_target<'a>(
    app: &App,
    header: Element<'a, Message>,
    group: u64,
) -> Element<'a, Message> {
    let Some(panes) = app.terminal.group_panes(group) else {
        return header;
    };
    let instance = panes.instance.clone();
    let pane = panes.focused;
    file_drop_target(app, header, move |paths| {
        Message::Terminal(TerminalMessage::OpenDroppedPaths(
            instance.clone(), pane, paths,
        ))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn group_tab(
    title: String,
    selected: bool,
    select: Message,
    close: Option<Message>,
    close_label: &'static str,
    indicators: impl Fn() -> Vec<Element<'static, Message>> + 'static,
    context_menu: impl Fn(Point) -> Message + 'static,
) -> Tab<'static, Message> {
    let width = (title.chars().count() as f32 * 8.4 + 39.0).clamp(58.0, 222.0)
        + indicators().len() as f32 * 20.0
        + if close.is_some() { TAB_TOOLBAR_BUTTON_WIDTH } else { 0.0 };
    let tab_title = title.clone();
    let tab_select = select.clone();
    let tab_close = close.clone();
    Tab {
        width,
        title,
        active: selected,
        select,
        close,
        context_menu: std::rc::Rc::new(context_menu),
        view: Box::new(move || {
            let close = tab_close.clone().map(|message| {
                container(workspace::icon_button(Icon::X, close_label, message))
                    .center_x(TAB_TOOLBAR_BUTTON_WIDTH)
                    .center_y(TAB_HEIGHT)
                    .into()
            });
            group_tab_view(
                tab_title.clone(),
                width,
                selected,
                tab_select.clone(),
                close,
                indicators(),
            )
        }),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn group_tab_view(
    label: String,
    width: f32,
    selected: bool,
    select: Message,
    close: Option<Element<'static, Message>>,
    indicators: Vec<Element<'static, Message>>,
) -> Element<'static, Message> {
    let label = container(SingleLineLabel::new(label, 13.0)).center_y(TAB_HEIGHT);
    let content = row![
        icon_svg(Icon::Terminal, 13.0).style(move |theme: &Theme, _| svg::Style {
            color: Some(group_tab_foreground(theme, selected)),
        }),
        label,
    ]
    .extend(indicators)
    .spacing(6)
    .align_y(Alignment::Center);
    let title = container(content).padding([0, 8]).width(Length::Fill);
    let content: Element<'static, Message> = match close {
        Some(close) if selected => row![title, close].align_y(Alignment::Center).into(),
        Some(close) => hover(
            row![title, Space::new().width(TAB_TOOLBAR_BUTTON_WIDTH)],
            container(close).align_right(Length::Fill).center_y(Length::Fill),
        ),
        None => title.into(),
    };
    let tab = button(content)
        .padding(0)
        .width(Length::Fill)
        .style(move |theme, status| button::Style {
            text_color: group_tab_foreground(theme, selected),
            border: Border::default().rounded(5),
            ..icon_btn_style(theme, status)
        })
        .on_press(select);
    container(tab)
        .padding(GROUP_TAB_PADDING)
        .width(width)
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
