use crate::git_panel::messages::UiMessage;
use crate::git_panel::repository_ops::{HistoryCopyKind, RepositoryState, short_commit_sha};
use crate::message_git::repository::history::Message;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::icons::{
    icon_btn, icon_btn_style, icon_btn_svg_style, icon_svg,
};
use desktop_ui_controls::system_settings_common::select::{menu_card_style, menu_option_style};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::tooltip::Position;
use iced::widget::{Tooltip, button, column, container, row, text};
use iced::{Alignment, Element, Length};

const HASH_TEXT_SIZE: f32 = 12.0;

pub(super) fn with_commit_menu<'a, External: Clone + 'static>(
    i18n: I18n,
    state: &RepositoryState,
    sha: &str,
    commit: Element<'a, UiMessage<External>>,
) -> Element<'a, UiMessage<External>> {
    let row_sha = sha.to_owned();
    let trigger = RightClickArea::new(
        commit,
        Box::new(move |position| {
            UiMessage::History(Message::OpenCommitMenu(row_sha.clone(), position))
        }),
    )
    .preserve_on_right_click();
    let Some((_, position)) = state.commit_menu.as_ref().filter(|(target, _)| target == sha) else {
        return trigger.into();
    };

    let actions = [
        HistoryCopyKind::FullHash,
        HistoryCopyKind::ShortHash,
        HistoryCopyKind::Record,
        HistoryCopyKind::Message,
    ]
    .map(|kind| {
        button(text(i18n.__(kind.label())).size(12))
            .padding([6, 9])
            .width(Length::Fill)
            .style(|theme, status| menu_option_style(theme, status, false))
            .on_press(UiMessage::History(Message::Copy(sha.to_owned(), kind)))
            .into()
    });
    let menu = container(column(actions).spacing(2).width(Length::Fixed(168.0)))
        .padding(5)
        .style(menu_card_style);
    PointBelowOverlay::new(trigger, menu)
        .show(true)
        .anchor(*position)
        .within_window()
        .close_on_target_click(true)
        .capture_keyboard()
        .on_close(UiMessage::History(Message::CloseCommitMenu))
        .into()
}

pub(super) fn hashes<External: Clone + 'static>(
    i18n: I18n,
    state: &RepositoryState,
    sha: &str,
) -> Element<'static, UiMessage<External>> {
    let short_sha = short_commit_sha(sha);
    let has_full_hash = short_sha != sha;
    let short_copy = copy_button(i18n, state, sha, HistoryCopyKind::ShortHash);
    let mut short = row![text(short_sha).size(HASH_TEXT_SIZE), short_copy]
        .spacing(3)
        .align_y(Alignment::Center);
    if has_full_hash {
        let (icon, label) = if state.show_full_hash {
            (Icon::ChevronUp, "收起完整提交哈希")
        } else {
            (Icon::ChevronDown, "展开完整提交哈希")
        };
        short = short.push(icon_btn(
            icon,
            i18n.__(label),
            Some(UiMessage::History(Message::ToggleHash(sha.to_owned()))),
        ));
    }
    let full = (has_full_hash && state.show_full_hash).then(|| {
        let label = text(sha.to_owned()).size(HASH_TEXT_SIZE).wrapping(text::Wrapping::Glyph);
        row![label, copy_button(i18n, state, sha, HistoryCopyKind::FullHash)]
            .spacing(3)
            .align_y(Alignment::Center)
            .wrap()
    });
    column![short, full].spacing(2).into()
}

fn copy_button<External: Clone + 'static>(
    i18n: I18n,
    state: &RepositoryState,
    sha: &str,
    kind: HistoryCopyKind,
) -> Element<'static, UiMessage<External>> {
    let (icon, label) = if state.copied_hashes.contains_key(&(sha.to_owned(), kind)) {
        (Icon::Check, "已复制")
    } else {
        (Icon::Copy, kind.label())
    };
    let trigger = button(icon_svg(icon, HASH_TEXT_SIZE).style(icon_btn_svg_style))
        .padding([4, 6])
        .style(icon_btn_style)
        .on_press(UiMessage::History(Message::Copy(sha.to_owned(), kind)));
    let tip = container(text(i18n.__(label)).size(12)).padding([6, 10]).style(tooltip_dark_style);
    Tooltip::new(trigger, tip, Position::Bottom).gap(6).into()
}
