//! 构建账号状态入口、账号切换菜单及相关主题样式。

use crate::message::AccountMessage;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::icons::{icon_svg, is_dark_mode};
use desktop_ui_controls::overlays::AboveOverlay;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, primary_action_btn_style,
    rounded_action_btn_style, settings_divider, settings_muted_text_style,
    settings_text_input_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;

use crate::state::AccountState;
use crate::state::MonthlyQuotaState;
use config_ui::DesktopLocale;
#[derive(Debug, Clone)]
pub enum Message {
    Account(AccountMessage),
    OpenInstallGuide,
    OpenSettings,
}
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::{Shaping, Wrapping};
use iced::widget::tooltip::{Position, Tooltip};
use iced::widget::{button, column, container, row, scrollable, svg, text, text_input};
use iced::{Background, Border, Color, Element, Font, Length, Shadow, Theme, font};

#[path = "account_quota_ring.rs"]
mod quota_ring;

/// 账号菜单统一使用的滚动条宽度。
pub const ACCOUNT_SCROLLBAR_WIDTH: u32 = 4;
const AVATAR_SIZE: f32 = 24.0;
const ACCOUNT_LABEL_FONT: Font = Font { weight: font::Weight::Bold, ..Font::DEFAULT };

fn account_message(message: AccountMessage) -> Message {
    Message::Account(message)
}

#[cfg(not(target_arch = "wasm32"))]
fn install_guide_message() -> Message {
    Message::OpenInstallGuide
}

/// 返回账号入口当前应展示的操作状态或登录人及公司。
pub fn trigger_label(account: &AccountState, locale: DesktopLocale) -> String {
    if let Some(label) = account.operation.label() {
        return desktop_i18n::I18n::new(locale).__(label).to_string();
    }
    account
        .active_account()
        .map(|account| {
            let company = account.identity().company_name();
            match account.profile() {
                Some(profile) => format!("{}（{company}）", profile.name()),
                None => company.to_string(),
            }
        })
        .unwrap_or_else(|| desktop_i18n::I18n::new(locale).__("登录账号").to_string())
}

fn account_label(account: &AccountState, locale: DesktopLocale, index: usize) -> String {
    let selected = &account.accounts()[index];
    let company_name = selected.identity().company_name();
    let matching = account
        .accounts()
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate.identity().company_name() == company_name)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if matching.len() <= 1 {
        company_name.to_string()
    } else {
        let position = matching.iter().position(|candidate| *candidate == index).unwrap_or(0) + 1;
        desktop_i18n::__!(desktop_i18n::I18n::new(locale), "%s · 账户 %u", company_name, position)
            .expect("valid account label")
    }
}

fn menu_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    iced::widget::container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        text_color: Some(palette.background.base.text),
        border: Border { color: palette.background.strong.color, width: 1.0, radius: 12.0.into() },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.26),
            offset: iced::Vector::new(0.0, 5.0),
            blur_radius: 18.0,
        },
        ..Default::default()
    }
}

fn avatar_style(
    theme: &Theme,
    status: button::Status,
    signed_in: bool,
    menu_open: bool,
) -> button::Style {
    let palette = theme.extended_palette();
    let highlighted =
        menu_open || matches!(status, button::Status::Hovered | button::Status::Pressed);
    let radius = AVATAR_SIZE / 2.0;
    if signed_in && !highlighted {
        let mut style = primary_action_btn_style(theme, status);
        style.border.radius = radius.into();
        return style;
    }

    let (background, text_color, border_color, border_width) = if highlighted {
        if is_dark_mode(theme) {
            (Color::from_rgb8(55, 72, 105), Color::WHITE, Color::from_rgb8(151, 185, 243), 1.5)
        } else {
            (
                Color::from_rgb8(224, 235, 255),
                Color::from_rgb8(23, 41, 73),
                Color::from_rgb8(65, 103, 173),
                1.5,
            )
        }
    } else {
        (
            palette.background.weak.color,
            palette.background.weak.text,
            palette.background.strong.color,
            1.0,
        )
    };
    button::Style {
        background: Some(background.into()),
        text_color,
        border: Border {
            color: border_color,
            width: border_width,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

fn account_row_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    active: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let background = if active {
        Some(Background::Color(palette.primary.weak.color))
    } else if matches!(status, iced::widget::button::Status::Hovered) {
        Some(Background::Color(palette.background.weak.color))
    } else {
        None
    };
    iced::widget::button::Style {
        background,
        text_color: if active {
            palette.primary.weak.text
        } else if status == iced::widget::button::Status::Disabled {
            palette.background.base.text.scale_alpha(0.55)
        } else {
            palette.background.base.text
        },
        border: Border { radius: 7.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn delete_account_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    if status != iced::widget::button::Status::Disabled {
        style.border.color = theme.extended_palette().danger.base.color.scale_alpha(0.58);
    }
    style
}

pub fn menu(account: &AccountState, locale: DesktopLocale) -> Element<'_, Message> {
    container(account_menu(account, locale, true)).width(Length::Fixed(320.0)).into()
}

/// 移动账号页使用可收缩的同一套登录与账号操作。
pub fn inline_menu(account: &AccountState, locale: DesktopLocale) -> Element<'_, Message> {
    account_menu(account, locale, false)
}

fn account_menu(
    account: &AccountState,
    locale: DesktopLocale,
    is_popup: bool,
) -> Element<'_, Message> {
    let i18n = desktop_i18n::I18n::new(locale);
    let busy = account.operation.is_busy();
    let can_submit_manual = !busy && !account.manual_input.expose().trim().is_empty();
    let active_id = account.repository().active_account_id();
    let mut account_rows = column![].spacing(3).width(Length::Fill);
    let is_empty = account.accounts().is_empty();
    if is_empty {
        account_rows = account_rows.push(
            container(text(i18n.__("暂无本地账户")).size(13).style(settings_muted_text_style))
                .padding([8, 10]),
        );
    } else {
        for (index, stored_account) in account.accounts().iter().enumerate() {
            let active = active_id == Some(stored_account.id());
            let marker = if active { "✓" } else { "" };
            let content = row![
                text(account_label(account, locale, index))
                    .size(13)
                    .width(Length::Fill)
                    .wrapping(Wrapping::WordOrGlyph),
                text(marker).size(13),
            ]
            .spacing(8)
            .align_y(iced::Alignment::Center);
            let mut item = button(content)
                .width(Length::Fill)
                .padding([8, 10])
                .style(move |theme, status| account_row_style(theme, status, active));
            if !busy && !active {
                item = item.on_press(account_message(AccountMessage::SelectSaved(
                    stored_account.id().to_string(),
                )));
            }
            let mut delete = button(text(i18n.__("删除")).size(12))
                .padding([8, 10])
                .style(delete_account_button_style);
            if !busy {
                delete = delete.on_press(account_message(AccountMessage::DeleteSaved(
                    stored_account.id().to_string(),
                )));
            }
            account_rows = account_rows.push(
                row![item, delete].spacing(4).align_y(iced::Alignment::Center).width(Length::Fill),
            );
        }
    }

    let accounts = scrollable(container(account_rows).padding([0, 7]).width(Length::Fill))
        .height(if is_empty { Length::Shrink } else { Length::Fixed(124.0) })
        .direction(Direction::Vertical(
            Scrollbar::new().width(ACCOUNT_SCROLLBAR_WIDTH).scroller_width(ACCOUNT_SCROLLBAR_WIDTH),
        ));
    let input = text_input(i18n.__("手工输入 skey"), account.manual_input.expose())
        .secure(true)
        .on_input(|value| {
            account_message(AccountMessage::ManualInputChanged(
                desktop_account::ManualSkeyInput::new(value),
            ))
        })
        .on_submit_maybe(can_submit_manual.then(|| account_message(AccountMessage::SubmitManual)))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style);
    let confirm = button(text(i18n.__("确认")).size(SETTINGS_CONTROL_TEXT_SIZE))
        .padding(SETTINGS_CONTROL_PADDING)
        .style(primary_action_btn_style)
        .on_press_maybe(can_submit_manual.then(|| account_message(AccountMessage::SubmitManual)));
    let waiting_for_authorization =
        matches!(&account.operation, crate::state::AccountOperation::WaitingAuthorization { .. });
    let browser_label = if waiting_for_authorization {
        i18n.__("取消等待")
    } else if account.active_account().is_some() {
        i18n.__("切换账号登录")
    } else {
        i18n.__("登录")
    };
    let mut browser = button(text(browser_label).size(13))
        .width(Length::Fill)
        .padding([9, 10])
        .style(rounded_action_btn_style);
    if waiting_for_authorization {
        browser = browser.on_press(account_message(AccountMessage::CancelBrowserLogin));
    } else if !busy {
        browser = browser.on_press(account_message(AccountMessage::StartBrowserLogin));
    }

    let title = if is_popup && (active_id.is_some() || busy) {
        trigger_label(account, locale)
    } else if active_id.is_some() {
        i18n.__("账户").to_string()
    } else {
        i18n.__("登录账户系统").to_string()
    };
    let mut content = column![
        text(title).size(14).shaping(Shaping::Advanced).wrapping(Wrapping::WordOrGlyph),
        accounts,
        settings_divider(),
        row![input, confirm].spacing(6).align_y(iced::Alignment::Center),
        browser,
    ]
    .spacing(8)
    .width(Length::Fill);
    let sign_out = if active_id.is_some() {
        let mut details = button(text(i18n.__("账户信息")).size(13))
            .width(Length::Fill)
            .padding([9, 10])
            .style(rounded_action_btn_style);
        if !busy {
            details = details.on_press(account_message(AccountMessage::OpenDetails));
        }
        let mut sign_out = button(text(i18n.__("退出登录")).size(13))
            .width(Length::Fill)
            .padding([9, 10])
            .style(rounded_action_btn_style);
        #[cfg(not(target_arch = "wasm32"))]
        let mut install_guide = button(text(i18n.__("安装识矩技能")).size(13))
            .width(Length::Fill)
            .padding([9, 10])
            .style(rounded_action_btn_style);
        if !busy {
            #[cfg(not(target_arch = "wasm32"))]
            {
                install_guide = install_guide.on_press(install_guide_message());
            }
            sign_out = sign_out.on_press(account_message(AccountMessage::SignOut));
        }
        content = content.push(details);
        #[cfg(not(target_arch = "wasm32"))]
        {
            content = content.push(install_guide);
        }
        Some(sign_out.into())
    } else {
        None
    };
    if is_popup {
        content = content.push(
            button(
                row![icon_svg(Icon::Gear, 14.0), text(i18n.__("设置")).size(13)]
                    .spacing(8)
                    .align_y(iced::Alignment::Center),
            )
            .width(Length::Fill)
            .padding([9, 10])
            .style(rounded_action_btn_style)
            .on_press(Message::OpenSettings),
        );
    }
    let content = content.extend(sign_out);

    container(content).width(Length::Fill).padding(12).style(menu_style).into()
}

/// 构建账号入口；菜单关闭时只返回触发按钮，打开时附加上层弹窗。
pub fn view(account: &AccountState, locale: DesktopLocale) -> Element<'_, Message> {
    let active = account.active_account();
    let signed_in = active.is_some();
    let menu_open = account.menu_open;
    let avatar: Element<'_, Message> = if let Some(active) = active {
        let name =
            active.profile().map_or(active.identity().company_name(), |profile| profile.name());
        let initials: String = name
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(2)
            .map(|initial| initial.to_ascii_uppercase())
            .collect();
        text(initials)
            .size(10)
            .font(ACCOUNT_LABEL_FONT)
            .shaping(Shaping::Advanced)
            .wrapping(Wrapping::None)
            .into()
    } else {
        icon_svg(Icon::Person, 14.0)
            .style(|theme, _| svg::Style {
                color: Some(if is_dark_mode(theme) { Color::WHITE } else { Color::BLACK }),
            })
            .into()
    };
    let trigger = button(container(avatar).center_x(AVATAR_SIZE).center_y(AVATAR_SIZE))
        .on_press(account_message(AccountMessage::ToggleMenu))
        .padding(0)
        .style(move |theme, status| avatar_style(theme, status, signed_in, menu_open));

    let trigger: Element<'_, Message> = if menu_open {
        trigger.into()
    } else {
        let mut details = column![].spacing(3);
        if let Some(active) = active {
            if let Some(profile) = active.profile() {
                details = details.push(
                    text(profile.name())
                        .size(13)
                        .font(ACCOUNT_LABEL_FONT)
                        .color(Color::WHITE)
                        .shaping(Shaping::Advanced)
                        .wrapping(Wrapping::WordOrGlyph),
                );
            }
            details = details.push(
                text(active.identity().company_name())
                    .size(12)
                    .color(Color::from_rgb8(216, 221, 230))
                    .shaping(Shaping::Advanced)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
        if !signed_in || account.operation.label().is_some() {
            details = details.push(
                text(trigger_label(account, locale))
                    .size(12)
                    .font(ACCOUNT_LABEL_FONT)
                    .color(Color::WHITE),
            );
        }
        Tooltip::new(trigger, container(details).max_width(260), Position::Top)
            .gap(6.0)
            .padding(8.0)
            .style(tooltip_dark_style)
            .into()
    };

    AboveOverlay::new(trigger, menu(account, locale))
        .show(menu_open)
        .gap(5.0)
        .snap_within_viewport(true)
        .on_close(account_message(AccountMessage::CloseMenu))
        .block_background_events(true)
        .into()
}

fn quota_money(amount: f64) -> String {
    if amount > 0.0 && amount < 0.01 { format!("¥{amount:.4}") } else { format!("¥{amount:.2}") }
}

/// Displays the employee Key's monthly balance next to the account entry.
pub fn monthly_quota(
    account: &AccountState,
    locale: DesktopLocale,
) -> Option<Element<'_, Message>> {
    let signed_in = account.active_account().is_some();
    if !signed_in && !cfg!(target_arch = "wasm32") {
        return None;
    }
    let i18n = I18n::new(locale);
    let title = i18n.__("本月额度");
    let unlimited = i18n.__("无月限额");
    let mut details = column![text(title).size(14), settings_divider()].spacing(8);
    let ring = match account.monthly_quota {
        MonthlyQuotaState::Ready(quota) | MonthlyQuotaState::Loading(Some(quota)) => {
            let reset_at = chrono::DateTime::from_timestamp(quota.reset_at, 0)
                .and_then(|reset| reset.checked_add_signed(chrono::TimeDelta::hours(8)))
                .map(|reset| reset.format("%m/%d").to_string())
                .unwrap_or_else(|| "—".into());
            let limit =
                quota.remaining.map_or_else(|| unlimited.to_string(), |_| quota_money(quota.limit));
            let balance = quota.remaining.map_or_else(|| unlimited.to_string(), quota_money);
            details = details
                .push(quota_detail(i18n.__("本月余额"), balance))
                .push(quota_detail(i18n.__("本月已用"), quota_money(quota.used)))
                .push(quota_detail(i18n.__("月限额"), limit))
                .push(quota_detail(i18n.__("重置日（北京时间）"), reset_at));
            match quota.remaining {
                Some(remaining) if quota.limit > 0.0 => {
                    quota_ring::QuotaRing::Limited((remaining / quota.limit).clamp(0.0, 1.0))
                }
                Some(_) => quota_ring::QuotaRing::Unknown,
                None => quota_ring::QuotaRing::Unlimited,
            }
        }
        status => {
            let label = if !signed_in {
                i18n.__("请先登录识矩账户")
            } else if matches!(status, MonthlyQuotaState::Unavailable) {
                i18n.__("额度暂不可用")
            } else {
                i18n.__("加载中…")
            };
            details = details.push(text(label).size(13).style(settings_muted_text_style));
            quota_ring::QuotaRing::Unknown
        }
    };
    let trigger = ring.view();
    Some(
        Tooltip::new(trigger, container(details).width(Length::Fixed(248.0)), Position::Top)
            .gap(5.0)
            .padding(12.0)
            .style(menu_style)
            .into(),
    )
}

fn quota_detail(label: &str, value: String) -> Element<'_, Message> {
    row![text(label).size(13), iced::widget::Space::new().width(Length::Fill), text(value).size(13)]
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
