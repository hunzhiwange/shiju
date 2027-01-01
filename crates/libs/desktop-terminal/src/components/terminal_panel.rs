use std::rc::Rc;

use iced::widget::{button, column, container, row, text, text_input};
use iced::{Background, Element, Font, Length, Point, Theme};

use desktop_assets::assets::Icon;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::overlays::point_below::PointBelowOverlay;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, icon_svg, primary_action_btn_style,
    rounded_action_btn_style, settings_close_button, settings_modal_card,
    settings_modal_header, settings_modal_overlay_with_backdrop_dismiss, settings_muted_text_style,
    settings_text_input_style,
};
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::tab_overflow;
use desktop_i18n::I18n;
use crate::TerminalTab;
use crate::{ViewInput, message};
use crate::message::{Message, TabCloseScope, TerminalMessage};

#[cfg(not(target_arch = "wasm32"))]
#[path = "terminal_content_menu.rs"]
mod content_menu;
#[cfg(not(target_arch = "wasm32"))]
#[path = "terminal_pane_grid.rs"]
mod pane_grid;

#[cfg(not(target_arch = "wasm32"))]
#[path = "terminal_split_menu.rs"]
mod split_menu;

use desktop_ui_controls::tab_panes::{TAB_HEADER_HEIGHT, tab_width as terminal_tab_width};
pub use desktop_ui_controls::tab_panes::TAB_HEIGHT;
pub const TAB_TOOLBAR_BUTTON_WIDTH: f32 = 30.0;

fn terminal_tab_is_active(active_id: Option<u64>, tab_id: u64, index: usize) -> bool {
    active_id.map_or(index == 0, |active_id| active_id == tab_id)
}

fn active_terminal_tab_index(
    active_id: Option<u64>,
    tab_ids: impl IntoIterator<Item = u64>,
) -> Option<usize> {
    let mut first_index = None;

    for (index, tab_id) in tab_ids.into_iter().enumerate() {
        if first_index.is_none() {
            first_index = Some(index);
        }
        if active_id == Some(tab_id) {
            return Some(index);
        }
    }

    first_index
}

fn terminal_surface_style(theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(theme.extended_palette().background.base.color)),
        ..Default::default()
    }
}

#[cfg(any(test, not(target_arch = "wasm32")))]
fn terminal_content_padding(tab_id: u64) -> iced::Padding {
    let left_offset = (tab_id % 2) as f32 * 0.01;
    iced::Padding { top: 8.0, right: 8.0, bottom: 4.0, left: 8.0 + left_offset }
}

#[cfg(not(target_arch = "wasm32"))]
fn fullscreen_button(app: ViewInput<'_>) -> Element<'static, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let (icon, label) = if app.is_fullscreen {
        (Icon::FullscreenExit, i18n.__("退出全屏"))
    } else {
        (Icon::Fullscreen, i18n.__("全屏"))
    };
    toolbar_tooltip(
        toolbar_icon_button(icon, Message::Terminal(message::TerminalMessage::ToggleFullscreen)),
        label,
    )
}

fn toolbar_tooltip(
    control: impl Into<Element<'static, Message>>,
    label: &'static str,
) -> Element<'static, Message> {
    use iced::widget::tooltip::{Position, Tooltip};

    Tooltip::new(control, text(label).size(12), Position::Bottom)
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
        .into()
}

fn toolbar_icon_button(icon: Icon, on_press: Message) -> button::Button<'static, Message> {
    let size = if matches!(icon, Icon::Plus) { 16.0 } else { 14.0 };
    let icon = container(icon_svg(icon, size).style(icon_btn_svg_style))
        .center_x(TAB_TOOLBAR_BUTTON_WIDTH)
        .center_y(TAB_HEIGHT);
    button(icon)
        .on_press(on_press)
        .padding(0)
        .style(icon_btn_style)
}

fn pane_view<'a, M: Clone + 'a>(
    app: ViewInput<'a>,
    tabs: Vec<&'a TerminalTab>,
    active_id: Option<u64>,
    controls: iced::widget::Row<'a, M>,
    new_shell: message::TerminalMessage,
    #[cfg(not(target_arch = "wasm32"))] chat_actions: bool,
    on_message: impl Fn(Message) -> M + Clone + 'a,
) -> (Element<'a, M>, Element<'a, M>) {
    let locale = app.desktop_locale;
    #[cfg(not(target_arch = "wasm32"))]
    let can_close_tabs = app.panes.grid.iter().map(|(_, pane)| pane.tabs.len()).sum::<usize>() > 1;
    #[cfg(target_arch = "wasm32")]
    let can_close_tabs = app.tabs.len() > 1;
    let header = pane_header(
        #[cfg(not(target_arch = "wasm32"))]
        &app.panes.instance,
        tabs.iter().map(|tab| {
            let title = if tab.default_title {
                I18n::new(locale).format("终端 %u", &[tab.id.into()])
                    .expect("terminal title template")
            } else {
                tab.title.clone()
            };
            (tab.id, title, || None)
        }),
        active_id,
        cfg!(not(target_arch = "wasm32")),
        can_close_tabs,
        app.tab_context_menu_id,
        app.tab_context_menu_pos,
        locale,
        controls.height(TAB_HEADER_HEIGHT).align_y(iced::Alignment::Center),
        Some(on_message(Message::Terminal(new_shell))),
        on_message.clone(),
    );

    let active_tab = active_terminal_tab_index(active_id, tabs.iter().map(|tab| tab.id))
        .and_then(|index| tabs.get(index).copied());

    let out: Element<'_, Message> = if let Some(_tab) = active_tab {
        #[cfg(not(target_arch = "wasm32"))]
        {
            content_menu::terminal_surface(app, _tab, chat_actions)
        }
        #[cfg(target_arch = "wasm32")]
        {
            container(text(desktop_i18n::I18n::new(app.desktop_locale).__("Web 不支持终端")))
                .padding([10, 12])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
    } else {
        container(text("").font(Font::DEFAULT))
            .padding([10, 12])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    (header, pane_surface(out.map(on_message)))
}

pub fn pane_header<'a, M: Clone + 'a, I: Fn() -> Option<Element<'a, Message>> + 'a>(
    #[cfg(not(target_arch = "wasm32"))] instance: &iced::widget::Id,
    tabs: impl IntoIterator<Item = (u64, String, I)>,
    active_id: Option<u64>,
    can_duplicate_menu_tab: bool,
    can_close_tabs: bool,
    tab_context_menu_id: Option<u64>,
    tab_context_menu_pos: Option<(f32, f32)>,
    locale: config_ui::DesktopLocale,
    controls: iced::widget::Row<'a, M>,
    on_blank_double_click: Option<M>,
    on_message: impl Fn(Message) -> M + Clone + 'a,
) -> Element<'a, M> {
    let i18n = I18n::new(locale);
    let mut tab_ids = Vec::new();
    let tabs = tabs
        .into_iter()
        .enumerate()
        .map(|(index, (tab_id, title, indicator))| {
            if tab_context_menu_id.is_some() {
                tab_ids.push(tab_id);
            }
            let active = terminal_tab_is_active(active_id, tab_id, index);
            let width = terminal_tab_width(&title);
            let tab_title = title.clone();
            let context_message = on_message.clone();
            let view_message = on_message.clone();
            tab_overflow::Tab {
                width,
                title,
                active,
                select: on_message(Message::Terminal(TerminalMessage::Select(tab_id))),
                close: can_close_tabs
                    .then(|| on_message(Message::Terminal(TerminalMessage::Close(tab_id)))),
                context_menu: Rc::new(move |point| {
                    context_message(Message::Terminal(TerminalMessage::TabContextOpen(
                        tab_id, point.x, point.y,
                    )))
                }),
                view: Box::new(move || {
                    terminal_tab(
                        tab_id,
                        tab_title.clone(),
                        indicator(),
                        width,
                        active,
                        can_close_tabs,
                        (tab_context_menu_id != Some(tab_id)).then(|| i18n.__("关闭终端标签页")),
                    )
                    .map(view_message.clone())
                }),
            }
        })
        .collect();
    let strip = tab_overflow::strip(
        tabs,
        TAB_HEADER_HEIGHT,
        0.0,
        i18n.__("更多标签页"),
        on_blank_double_click,
    );
    let toolbar = row![strip, controls].height(TAB_HEADER_HEIGHT);
    let toolbar = container(toolbar).width(Length::Fill).style(terminal_surface_style);
    let Some(tab_id) = tab_context_menu_id.filter(|id| tab_ids.contains(id)) else {
        return toolbar.into();
    };
    let menu = tab_context_menu(
        locale,
        on_message(Message::Terminal(TerminalMessage::RenameStart(tab_id))),
        can_duplicate_menu_tab
            .then(|| on_message(Message::Terminal(TerminalMessage::Duplicate(tab_id)))),
        can_close_tabs.then(|| on_message(Message::Terminal(TerminalMessage::Close(tab_id)))),
        &tab_ids,
        tab_id,
        #[cfg(not(target_arch = "wasm32"))]
        Some(&|other| {
            on_message(Message::Terminal(TerminalMessage::SwapTabs(instance.clone(), tab_id, other)))
        }),
        #[cfg(target_arch = "wasm32")]
        None,
        |scope| on_message(Message::Terminal(TerminalMessage::CloseTabs(tab_id, scope))),
    );
    let overlay = PointBelowOverlay::new(toolbar, menu)
        .show(true)
        .gap(2.0)
        .within_window()
        .context_menu()
        .on_close(on_message(Message::Terminal(TerminalMessage::TabContextClose)));
    match tab_context_menu_pos {
        Some((x, y)) => overlay.global_anchor(Point::new(x, y)),
        None => overlay.anchor(Point::new(0.0, TAB_HEIGHT)),
    }
    .into()
}

fn terminal_tab<'a>(
    tab_id: u64,
    title: String,
    indicator: Option<Element<'a, Message>>,
    tab_width: f32,
    active: bool,
    can_close_tabs: bool,
    close_label: Option<&'static str>,
) -> Element<'a, Message> {
    desktop_ui_controls::tab_panes::tab(
        tab_id,
        title,
        indicator,
        tab_width,
        active,
        Message::Terminal(TerminalMessage::Select(tab_id)),
        can_close_tabs.then_some(Message::Terminal(TerminalMessage::Close(tab_id))),
        close_label,
    )
}

pub fn tab_context_menu<'a, M: Clone + 'a>(
    locale: config_ui::DesktopLocale,
    rename: M,
    duplicate: Option<M>,
    close: Option<M>,
    tab_ids: &[u64],
    anchor: u64,
    move_to: Option<&dyn Fn(u64) -> M>,
    close_tabs: impl Fn(TabCloseScope) -> M,
) -> Element<'a, M> {
    desktop_ui_controls::tab_panes::context_menu(
        locale, rename, duplicate, close, tab_ids, anchor, move_to, close_tabs, None,
    )
}

pub fn pane_surface<'a, M: 'a>(out: Element<'a, M>) -> Element<'a, M> {
    container(out)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0)
        .style(terminal_surface_style)
        .into()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shared_grid<'a, M: Clone + 'a>(
    panes: &'a crate::panes::TerminalPanes,
    shortcut_focus: Option<&'a iced::widget::Id>,
    on_message: impl Fn(message::TerminalMessage) -> M + Clone + 'a,
    content: impl Fn(iced::widget::pane_grid::Pane, &crate::panes::TerminalPane, bool)
        -> (Element<'a, M>, Element<'a, M>) + 'a,
) -> Element<'a, M> {
    pane_grid::shared(panes, shortcut_focus, on_message, content)
}

#[cfg(not(target_arch = "wasm32"))]
pub use content_menu::{surface as terminal_content, terminal_link_at};
#[cfg(not(target_arch = "wasm32"))]
pub use split_menu::split_control;

pub fn view<'a>(app: ViewInput<'a>) -> Element<'a, Message> {
    with_rename_overlay(app, panes_view(app), |message| message)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn panes_view_with_launch<'a, M: Clone + 'a>(
    app: ViewInput<'a>,
    chat_actions: bool,
    show_dock_controls: bool,
    on_message: impl Fn(Message) -> M + Clone + 'a,
    launch: impl Fn(iced::widget::pane_grid::Pane) -> Element<'a, M> + 'a,
    wrap_pane: impl Fn(
        iced::widget::pane_grid::Pane,
        Option<u64>,
        (Element<'a, M>, Element<'a, M>),
    ) -> (Element<'a, M>, Element<'a, M>) + 'a,
) -> Element<'a, M> {
    if !app.is_visible {
        return container(column![]).into();
    }

    panes_surface(pane_grid::view(
        app, chat_actions, show_dock_controls, on_message, launch, wrap_pane,
    ))
}

pub fn panes_view<'a>(app: ViewInput<'a>) -> Element<'a, Message> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let i18n = I18n::new(app.desktop_locale);
        panes_view_with_launch(app, true, true, |message| message, move |pane| {
            toolbar_tooltip(
                toolbar_icon_button(
                    Icon::Plus,
                    Message::Terminal(message::TerminalMessage::AddToPane(pane)),
                ),
                i18n.__("新建终端"),
            )
        }, |_, _, parts| parts)
    }

    #[cfg(target_arch = "wasm32")]
    {
        if !app.is_visible {
            return container(column![]).into();
        }

        let i18n = I18n::new(app.desktop_locale);
        let (header, out) = pane_view(
            app,
            app.tabs.iter().collect(),
            app.active_id,
            row![
                toolbar_tooltip(
                    toolbar_icon_button(Icon::Plus, Message::Terminal(message::TerminalMessage::Add)),
                    i18n.__("新建终端"),
                ),
                toolbar_tooltip(
                    toolbar_icon_button(Icon::EyeSlash, Message::Hide),
                    i18n.__("隐藏终端面板"),
                ),
            ],
            message::TerminalMessage::Add,
            |message| message,
        );
        panes_surface(column![header, out].width(Length::Fill).height(Length::Fill).into())
    }
}

fn panes_surface<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme: &Theme| iced::widget::container::Style {
            background: Some(theme.extended_palette().background.weak.color.into()),
            ..Default::default()
        })
        .into()
}

pub fn with_rename_overlay<'a, M: Clone + 'static>(
    app: ViewInput<'a>,
    content: Element<'a, M>,
    on_message: impl Fn(Message) -> M + 'a,
) -> Element<'a, M> {
    if app.is_visible
        && let Some(active_id) = app.active_id
        && let Some(t) = app.tabs.iter().find(|t| t.id == active_id)
        && let Some(edit_title) = &t.edit_title
    {
        let cancel = on_message(Message::Terminal(message::TerminalMessage::RenameCancel(active_id)));
        let save = on_message(Message::Terminal(message::TerminalMessage::RenameSave(active_id)));
        return rename_overlay(
            content,
            app.desktop_locale,
            app.height < 190.0,
            ("重命名终端", edit_title),
            (cancel, save),
            move |value| on_message(Message::Terminal(message::TerminalMessage::RenameChanged(active_id, value))),
        );
    }
    content
}

pub const RENAME_INPUT: &str = "terminal-rename-input";

pub fn rename_overlay<'a, M: Clone + 'static>(
    content: Element<'a, M>,
    locale: config_ui::DesktopLocale,
    compact: bool,
    (title, value): (&'static str, &str),
    (cancel, save): (M, M),
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let i18n = I18n::new(locale);
    let mut heading = column![text(i18n.__(title)).size(18)].spacing(4);
    if !compact {
        heading = heading.push(
            text(i18n.__("输入一个便于识别的新名称")).size(13).style(settings_muted_text_style),
        );
    }
    let header = settings_modal_header(heading, settings_close_button(cancel.clone()));
    let rename_input = text_input(i18n.__("输入新名称"), value)
        .id(RENAME_INPUT)
        .on_input(on_input)
        .on_submit(save.clone())
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .width(Length::Fill)
        .style(settings_text_input_style);

    let actions = row![
        button(text(i18n.__("取消")).size(14))
            .on_press(cancel.clone())
            .padding([8, 18])
            .height(38)
            .style(rounded_action_btn_style),
        button(text(i18n.__("确定")).size(14))
            .on_press(save)
            .padding([8, 18])
            .height(38)
            .style(primary_action_btn_style),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);

    let (dialog, vertical_padding) = if compact {
        let controls = row![rename_input, actions].spacing(10).align_y(iced::Alignment::Center);
        (column![header, controls].spacing(6), 5)
    } else {
        let footer = container(actions).align_right(Length::Fill);
        (column![header, rename_input, footer].spacing(10), 12)
    };
    let card = settings_modal_card(dialog)
        .padding([vertical_padding, 20])
        .width(Length::Fill)
        .max_width(420.0);
    settings_modal_overlay_with_backdrop_dismiss(content, cancel, card)
}

#[cfg(test)]
#[path = "terminal_panel_tests.rs"]
mod tests;
