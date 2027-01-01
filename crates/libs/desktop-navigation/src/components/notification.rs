use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{GlassElevation, ResolvedGlassTokens, specular_rim_overlay};
use desktop_ui_controls::system_settings_common::{round_icon_btn_style, rounded_action_btn_style};
#[derive(Debug, Clone)]
pub enum NotificationMessage {
    EditorAction(usize, iced::widget::text_editor::Action),
    Copy(usize),
    Remove(usize),
    ClearAll,
    ToggleExpanded,
}

pub struct Input<'a> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub notifications: &'a [Notification],
    pub notification_editors:
        &'a std::collections::HashMap<usize, iced::widget::text_editor::Content>,
    pub copied_notification_id: Option<usize>,
    pub notifications_scroll_id: iced::widget::Id,
}
#[derive(Debug, Clone)]
pub enum Message {
    Notification(NotificationMessage),
}

use iced::widget::svg::{self, Svg};
use iced::widget::{
    Space, Stack, button, column, container, mouse_area, opaque, row, scrollable, text, text_editor,
};
use iced::{Alignment, Color, Element, Length, Theme};

pub(crate) use super::notification_styles::*;

pub fn view<'a>(app: Input<'a>) -> Element<'a, Message> {
    view_with_glass(app, None)
}

pub fn view_with_glass<'a>(
    app: Input<'a>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, Message> {
    fn icon_svg(icon: Icon, size: f32) -> Svg<'static> {
        Svg::new(assets::get_icon(icon))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .style(|theme: &Theme, _status| svg::Style { color: Some(theme.palette().text) })
    }

    let accent = Color::from_rgb8(0x4D, 0x7C, 0xD6);
    let total_notifications = app.notifications.len();

    let list: Element<'_, Message> = if app.notifications.is_empty() {
        container(
            column![
                container(
                    icon_svg(Icon::Journals, 16.0).style(move |_theme: &Theme, _status| {
                        svg::Style { color: Some(accent) }
                    }),
                )
                .width(Length::Fixed(38.0))
                .height(Length::Fixed(38.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(move |theme: &Theme| accent_badge_style(theme, accent)),
                text(desktop_i18n::I18n::new(app.desktop_locale).__("暂无通知")).size(14).style(
                    |theme: &Theme| iced::widget::text::Style {
                        color: Some(if is_dark_theme(theme) {
                            theme.extended_palette().background.base.text.scale_alpha(0.92)
                        } else {
                            theme.palette().text.scale_alpha(0.84)
                        }),
                    }
                ),
                text(
                    desktop_i18n::I18n::new(app.desktop_locale)
                        .__("新的系统消息会在这里汇总展示。")
                )
                .size(12)
                .style(|theme: &Theme| {
                    let p = theme.extended_palette();
                    iced::widget::text::Style {
                        color: Some(p.background.weak.text.scale_alpha(0.72)),
                    }
                }),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .padding([28, 20])
        .into()
    } else {
        column(app.notifications.iter().rev().map(|n| {
            let time_str = {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let duration =
                        n.created_at.duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
                    let dt = time::OffsetDateTime::from_unix_timestamp(duration.as_secs() as i64)
                        .unwrap();
                    let fmt =
                        time::format_description::parse_borrowed::<2>("[hour]:[minute]:[second]")
                            .unwrap();
                    dt.format(&fmt).unwrap_or_default()
                }
                #[cfg(target_arch = "wasm32")]
                {
                    desktop_i18n::I18n::new(app.desktop_locale).__("刚刚").to_owned()
                }
            };

            let notification_id = n.id;
            let msg_element: Element<'_, Message> = if let Some(editor_content) =
                app.notification_editors.get(&n.id).filter(|_| n.localized_message.is_none())
            {
                container(desktop_ui_controls::selectable_text::with_text_area_menu(
                    desktop_i18n::I18n::new(app.desktop_locale),
                    editor_content,
                    text_editor(editor_content)
                        .on_action(move |a| {
                            Message::Notification(NotificationMessage::EditorAction(
                                notification_id,
                                a,
                            ))
                        })
                        .size(13)
                        .padding(0)
                        .height(Length::Shrink)
                        .style(|theme: &Theme, _status| notification_text_editor_style(theme)),
                ))
                .width(Length::Fill)
                .into()
            } else {
                text(n.render(desktop_i18n::I18n::new(app.desktop_locale)))
                    .size(13)
                    .width(Length::Fill)
                    .style(|theme: &Theme| iced::widget::text::Style {
                        color: Some(if is_dark_theme(theme) {
                            theme.extended_palette().background.base.text.scale_alpha(0.92)
                        } else {
                            theme.palette().text.scale_alpha(0.86)
                        }),
                    })
                    .into()
            };

            let copied = app.copied_notification_id == Some(n.id);
            let copy_label = notification_copy_label(copied);

            let item_card = container(
                column![
                    row![
                        text(time_str).size(10).width(Length::Fill).style(|theme: &Theme| {
                            iced::widget::text::Style {
                                color: Some(
                                    theme.extended_palette().background.weak.text.scale_alpha(0.72),
                                ),
                            }
                        }),
                        button(
                            text(desktop_i18n::I18n::new(app.desktop_locale).__(copy_label))
                                .size(10)
                        )
                        .on_press(Message::Notification(NotificationMessage::Copy(n.id)))
                        .padding([3, 8])
                        .style(move |theme: &Theme, status| {
                            copy_action_btn_style(theme, status, copied)
                        }),
                        button(
                            text(desktop_i18n::I18n::new(app.desktop_locale).__("删除")).size(10)
                        )
                        .on_press(Message::Notification(NotificationMessage::Remove(n.id)))
                        .padding([3, 8])
                        .style(delete_action_btn_style)
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    msg_element
                ]
                .spacing(8),
            )
            .padding([11, 12]);
            if let Some(tokens) = tokens {
                let style = item_glass_style(tokens, accent);
                item_card.style(move |_| style).into()
            } else {
                item_card.style(move |theme: &Theme| item_style(theme, accent)).into()
            }
        }))
        .spacing(8)
        .into()
    };

    let count_badge: Element<'_, Message> = if total_notifications > 0 {
        container(
            text(total_notifications.to_string())
                .size(11)
                .style(move |_theme: &Theme| iced::widget::text::Style { color: Some(accent) }),
        )
        .padding([4, 10])
        .style(move |theme: &Theme| accent_badge_style(theme, accent))
        .into()
    } else {
        Space::new().width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into()
    };

    let content = column![
        row![
            row![
                text(desktop_i18n::I18n::new(app.desktop_locale).__("通知")).size(14).style(
                    |theme: &Theme| {
                        let p = theme.extended_palette();
                        iced::widget::text::Style { color: Some(p.background.strong.text) }
                    }
                ),
                count_badge
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            button(text(desktop_i18n::I18n::new(app.desktop_locale).__("清空")).size(12))
                .on_press_maybe(
                    (total_notifications > 0)
                        .then_some(Message::Notification(NotificationMessage::ClearAll)),
                )
                .padding([6, 10])
                .style(rounded_action_btn_style),
            button(icon_svg(Icon::X, 12.0))
                .on_press(Message::Notification(NotificationMessage::ToggleExpanded))
                .padding(6)
                .style(round_icon_btn_style)
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        scrollable(
            container(list)
                .width(Length::Fill)
                .padding(iced::Padding::default().left(3.0).right(3.0)),
        )
        .id(app.notifications_scroll_id.clone())
        .direction(iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Fixed(312.0))
    ]
    .spacing(10);

    let panel: Element<'_, Message> = if let Some(tokens) = tokens {
        let style = panel_glass_style(tokens);
        let base = container(content).width(Length::Fixed(368.0)).padding(14).style(move |_| style);
        if tokens.specular_top.a > 0.001 {
            Stack::new()
                .push(base)
                .push(specular_rim_overlay(tokens, GlassElevation::Elevated, 22.0))
                .into()
        } else {
            base.into()
        }
    } else {
        container(content).width(Length::Fixed(368.0)).padding(14).style(panel_style).into()
    };

    opaque(mouse_area(panel))
}

#[derive(Debug, Clone)]
pub struct Notification {
    pub localized_message: Option<desktop_i18n::format::Message>,
    pub id: usize,
    pub message: String,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub created_at: web_time::SystemTime,
}

impl Notification {
    pub fn render(&self, i18n: desktop_i18n::I18n) -> String {
        self.localized_message
            .as_ref()
            .map(|message| message.render(i18n).expect("valid notification template"))
            .unwrap_or_else(|| self.message.clone())
    }
}

pub fn push_notification(
    notifications: &mut Vec<Notification>,
    next_id: &mut usize,
    message: String,
) {
    let id = *next_id;
    *next_id += 1;
    notifications.push(Notification {
        localized_message: None,
        id,
        message,
        created_at: web_time::SystemTime::now(),
    });
}

pub fn push_localized_notification(
    notifications: &mut Vec<Notification>,
    next_id: &mut usize,
    source: &str,
    arguments: Vec<desktop_i18n::format::Argument>,
) {
    let message = desktop_i18n::format::Message::new(source, arguments);
    let fallback = message
        .render(desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
        .expect("valid notification template");
    push_notification(notifications, next_id, fallback);
    notifications.last_mut().expect("notification was inserted").localized_message = Some(message);
}
