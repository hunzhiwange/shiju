use iced::widget::{Space, button, column, container, row, rule, scrollable, text};
use iced::{Border, Element, Length, Theme};

use super::split_menu::split_items;
use desktop_ui_controls::overlays::point_below::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_i18n::I18n;
use crate::message::TerminalMessage;
use crate::message::ContentAction;
use crate::TerminalTab;
use crate::{ViewInput, message::Message};

pub fn terminal_link_at(
    term: &iced_term::Terminal,
    id: u64,
    position: iced::Point,
) -> Option<iced_term::ResolvedLink> {
    let padding = super::terminal_content_padding(id);
    term.link_at_position(position.x - padding.left, position.y - padding.top)
}

pub(super) fn terminal_surface<'a>(
    app: ViewInput<'a>,
    tab: &'a TerminalTab,
    chat_actions: bool,
) -> Element<'a, Message> {
    surface(
        &tab.term,
        tab.id,
        app.desktop_locale,
        app.content_menu,
        app.content_menu_link,
        chat_actions,
    )
}

pub fn surface<'a>(
    term: &'a iced_term::Terminal,
    id: u64,
    locale: config_ui::DesktopLocale,
    content_menu: Option<(u64, iced::Point)>,
    content_menu_link: Option<&'a iced_term::ResolvedLink>,
    chat_actions: bool,
) -> Element<'a, Message> {
    let terminal = container(
        iced_term::TerminalView::show(term)
            .map(|event| Message::Terminal(TerminalMessage::Event(event))),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(super::terminal_content_padding(id));
    let surface = RightClickArea::new(
        terminal.into(),
        Box::new(move |position| Message::Terminal(TerminalMessage::ContentMenuOpen(id, position))),
    )
    .preserve_on_right_click();
    let position = content_menu.filter(|(menu_id, _)| *menu_id == id);
    let menu = if position.is_some() {
        menu(locale, id, term.has_selection(), chat_actions, content_menu_link)
    } else {
        Space::new().into()
    };

    PointBelowOverlay::new(surface, menu)
        .show(position.is_some())
        .anchor(position.map_or(iced::Point::ORIGIN, |(_, position)| position))
        .gap(2.0)
        .context_menu()
        .on_close(Message::Terminal(TerminalMessage::ContentMenuClose))
        .into()
}

fn menu(
    locale: config_ui::DesktopLocale,
    id: u64,
    selected: bool,
    chat_actions: bool,
    link: Option<&iced_term::ResolvedLink>,
) -> Element<'static, Message> {
    let i18n = I18n::new(locale);
    let item = |label, shortcut, action, enabled: bool| {
        button(
            row![
                text(label).size(13),
                Space::new().width(Length::Fill),
                text(shortcut).size(12).style(|theme: &Theme| text::Style {
                    color: Some(theme.palette().text.scale_alpha(0.65)),
                }),
            ]
            .height(Length::Fill)
            .align_y(iced::Alignment::Center)
            .spacing(12),
        )
        .width(Length::Fill)
        .height(30)
        .padding([4, 9])
        .on_press_maybe(
            enabled.then_some(Message::Terminal(TerminalMessage::ContentMenuAction(id, action))),
        )
        .style(|theme: &Theme, status| {
            let palette = theme.extended_palette().background;
            button::Style {
                background: match status {
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(palette.weak.color.into())
                    }
                    _ => None,
                },
                border: Border::default().rounded(5),
                text_color: match status {
                    button::Status::Disabled => palette.base.text.scale_alpha(0.42),
                    _ => palette.base.text,
                },
                ..Default::default()
            }
        })
    };
    let shortcut = |mac, other| if cfg!(target_os = "macos") { mac } else { other };
    let [split_left, split_right, split_up, split_down] = split_items(locale, |direction| {
        TerminalMessage::ContentMenuAction(id, ContentAction::Split(direction))
    });
    let mut items = column![];
    if let Some(link) = link {
        match link {
            iced_term::ResolvedLink::Path(_) => {
                items = items
                    .push(item(i18n.__("打开"), "", ContentAction::OpenLink, true))
                    .push(item(
                        i18n.__(desktop_i18n::file_manager::reveal_label()),
                        "",
                        ContentAction::RevealInFinder,
                        true,
                    ))
                    .push(item(
                        i18n.__("用默认应用打开"),
                        "",
                        ContentAction::OpenWithDefaultApp,
                        true,
                    ))
                    .push(item(i18n.__("复制路径"), "", ContentAction::CopyLink, true))
                    .push(rule::horizontal(1));
            }
            iced_term::ResolvedLink::Url(_) => {
                items = items
                    .push(item(i18n.__("打开链接"), "", ContentAction::OpenLink, true))
                    .push(item(i18n.__("复制链接"), "", ContentAction::CopyLink, true))
                    .push(rule::horizontal(1));
            }
        }
    }
    let mut items = items.extend([
        item(i18n.__("新建终端"), "", ContentAction::NewTerminal, true).into(),
        rule::horizontal(1).into(),
        item(i18n.__("复制"), shortcut("⌘ C", "Ctrl+Shift+C"), ContentAction::Copy, selected).into(),
        item(i18n.__("粘贴"), "", ContentAction::Paste, true).into(),
        item(
            i18n.__("粘贴纯文本"),
            shortcut("⌘ V", "Ctrl+Shift+V"),
            ContentAction::PasteText,
            true,
        )
        .into(),
        item(i18n.__("全选"), shortcut("⌘ A", "Ctrl+Shift+A"), ContentAction::SelectAll, true).into(),
        item(i18n.__("清屏"), shortcut("⌘ K", "Ctrl+Shift+K"), ContentAction::Clear, true).into(),
    ]);
    for target in desktop_ui_controls::text_editor_context_menu::NoteTarget::ALL {
        items = items.push(item(target.label(i18n), "", ContentAction::AddNote(target), selected));
    }
    if chat_actions {
        items = items.push(rule::horizontal(1))
            .push(item(i18n.__("在聊天中求助"), "", ContentAction::AskInChat, true))
            .push(item(i18n.__("插入到聊天"), "", ContentAction::InsertInChat, selected));
    }
    let items = items.extend([
        rule::horizontal(1).into(),
        split_left,
        split_right,
        split_up,
        split_down,
        rule::horizontal(1).into(),
    ])
    .push(item(i18n.__("关闭终端标签页"), "", ContentAction::CloseTab, true))
    .spacing(2);
    container(scrollable(items).direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(4).scroller_width(4).spacing(3),
    )))
    .width(240)
    .padding(4)
    .style(|theme: &Theme| {
        let palette = theme.extended_palette().background;
        container::Style {
            background: Some(palette.base.color.into()),
            border: Border::default().rounded(8).width(1).color(palette.strong.color),
            shadow: iced::Shadow {
                color: iced::Color::BLACK.scale_alpha(0.18),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..Default::default()
        }
    })
    .into()
}
