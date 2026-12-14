use crate::view_style::ViewStyle;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_TEXT_SIZE, danger_action_btn_style, primary_action_btn_style,
    provider_logo_svg, rounded_action_btn_style, settings_divider, settings_group_card,
    settings_muted_text_style,
    settings_panel, settings_section_content, settings_success_badge, settings_value_badge,
};
use desktop_i18n::settings_models::connection_text::text as connection_text;
use desktop_i18n::settings_models::messages::render as owned_text;
use crate::provider_state::{
    ModelCatalogEntry, ProviderSummary, SHIJU_OFFICIAL_PROVIDER_ID, SHIJU_OFFICIAL_PROVIDER_NAME,
    is_shiju_official_provider_id,
};
use crate::view_message::{Message};
use crate::view_message as message;
use iced::alignment::Horizontal;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, progress_bar, row, text};
use iced::{Alignment, Element, Length};

pub(super) fn provider_item_row<'a>(
    logo_id: impl Into<String>,
    title: impl Into<String>,
    description: impl Into<String>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let logo_id = logo_id.into();
    let title = title.into();
    let description = description.into();
    let mut labels = column![text(title).size(15).wrapping(Wrapping::WordOrGlyph)].spacing(5);
    if !description.is_empty() {
        labels = labels.push(
            text(description)
                .size(12)
                .wrapping(Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }

    container(
        row![
            row![
                container(provider_logo_svg(&logo_id, 18.0)).center_x(32).center_y(32),
                labels.width(Length::Fill)
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .width(Length::Fill),
            container(control.into()).align_right(Length::Fill),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .padding([14, 0])
    .width(Length::Fill)
    .into()
}

pub(super) struct PopularProviderMatch {
    pub(super) display: String,
    pub(super) provider_id: Option<String>,
    pub(super) is_connected: bool,
}

pub(super) fn popular_provider_match(
    pattern: &str,
    catalog_items: &[ModelCatalogEntry],
    providers: &[ProviderSummary],
) -> PopularProviderMatch {
    if is_shiju_official_provider_id(pattern) {
        return PopularProviderMatch {
            display: SHIJU_OFFICIAL_PROVIDER_NAME.to_string(),
            provider_id: Some(SHIJU_OFFICIAL_PROVIDER_ID.to_string()),
            is_connected: providers
                .iter()
                .any(|provider| is_shiju_official_provider_id(&provider.id) && provider.connected),
        };
    }

    let pat_lower = pattern.to_ascii_lowercase();
    let found_catalog = catalog_items.iter().find(|p| {
        let id_lower = p.provider_id.to_ascii_lowercase();
        let name_lower = p.provider_name.to_ascii_lowercase();
        id_lower == pat_lower
            || id_lower.contains(&pat_lower)
            || name_lower == pat_lower
            || name_lower.contains(&pat_lower)
    });

    if let Some(p) = found_catalog {
        let is_connected = providers.iter().any(|pp| pp.id == p.provider_id && pp.connected);
        return PopularProviderMatch {
            display: p.provider_name.clone(),
            provider_id: Some(p.provider_id.clone()),
            is_connected,
        };
    }

    if let Some(p) = providers.iter().find(|p| {
        let id_lower = p.id.to_ascii_lowercase();
        let name_lower = p.name.to_ascii_lowercase();
        id_lower == pat_lower
            || id_lower.contains(&pat_lower)
            || name_lower == pat_lower
            || name_lower.contains(&pat_lower)
    }) {
        return PopularProviderMatch {
            display: p.name.clone(),
            provider_id: Some(p.id.clone()),
            is_connected: p.connected,
        };
    }

    PopularProviderMatch { display: pattern.to_string(), provider_id: None, is_connected: false }
}

pub fn view<'a>(s: &'a crate::provider_state::ProviderSettingsState, style: ViewStyle<'a>) -> Element<'a, Message> {
    let header_busy = s.loading || s.models_syncing;

    let header = row![
        container(style.page_heading(connection_text(style.locale, "模型提供商"), connection_text(style.locale, "统一管理已连接、热门和自定义的模型提供商入口。")))
        .width(Length::Fill),
        button(
            text(if s.models_syncing {
                connection_text(style.locale, "同步中…")
            } else {
                connection_text(style.locale, "从 models.dev 同步")
            })
            .size(SETTINGS_CONTROL_TEXT_SIZE)
        )
        .on_press_maybe(
            (!header_busy)
                .then_some(Message::Settings(message::SettingsMessage::ProviderModelsSyncRemote,))
        )
        .padding([8, 12])
        .style(if s.models_syncing {
            rounded_action_btn_style
        } else {
            primary_action_btn_style
        }),
        button(
            text(if s.loading {
                connection_text(style.locale, "刷新中…")
            } else {
                connection_text(style.locale, "刷新")
            })
            .size(SETTINGS_CONTROL_TEXT_SIZE)
        )
        .on_press_maybe(
            (!header_busy)
                .then_some(Message::Settings(message::SettingsMessage::ProvidersRefresh,))
        )
        .padding([8, 12])
        .style(rounded_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut root = column![header].spacing(16);

    if s.models_syncing {
        root = root.push(settings_panel(
            column![
                row![
                    text(s.models_sync_label.display(style.locale)).size(13),
                    container(text(" ")).width(Length::Fill),
                    text(format!("{:.0}%", s.models_sync_progress * 100.0))
                        .size(12)
                        .style(settings_muted_text_style),
                ]
                .align_y(Alignment::Center),
                container(progress_bar(0.0..=1.0, s.models_sync_progress)).height(8),
            ]
            .spacing(10),
        ));
    }

    root = root.push(style.group_heading(connection_text(style.locale, "已连接的提供商"), connection_text(
            style.locale,
            "查看当前已连接的提供商并管理账号。",
        )));

    let connected = s.providers.iter().filter(|provider| provider.connected
        && crate::provider_state::provider_visible(&provider.id)).collect::<Vec<_>>();
    if connected.is_empty() {
        root = root.push(settings_panel(
            text(connection_text(style.locale, "暂无已连接的提供商。"))
                .size(13)
                .style(settings_muted_text_style),
        ));
    } else {
        let mut connected_panel = column![];

        for (index, p) in connected.iter().enumerate() {
            let is_in_use = is_shiju_official_provider_id(&p.id)
                || s.connections.iter().any(|connection| {
                    connection.provider_id == p.id
                        && connection.selected
                        && connection.inference_available != Some(false)
                });
            let source_badge = if is_in_use {
                settings_success_badge(connection_text(style.locale, "使用中"))
            } else {
                settings_value_badge(p.source_label.display(style.locale))
            };
            let is_confirming_disconnect =
                s.disconnect_confirm_provider_id.as_deref() == Some(p.id.as_str());
            let controls: Element<'_, Message> = if is_confirming_disconnect {
                row![
                    source_badge,
                    button(
                        text(connection_text(style.locale, "取消"))
                            .size(SETTINGS_CONTROL_TEXT_SIZE)
                    )
                    .on_press(Message::Settings(
                        message::SettingsMessage::ProviderDisconnectCanceled,
                    ))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
                    button(
                        text(connection_text(style.locale, "确认断开"))
                            .size(SETTINGS_CONTROL_TEXT_SIZE)
                    )
                    .on_press(Message::Settings(
                        message::SettingsMessage::ProviderDisconnectConfirmed(p.id.clone()),
                    ))
                    .padding([8, 12])
                    .style(danger_action_btn_style),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .wrap()
                .align_x(Horizontal::Right)
                .into()
            } else {
                let mut controls = row![
                    source_badge,
                    button(
                        text(if is_shiju_official_provider_id(&p.id) {
                            connection_text(style.locale, "重新授权")
                        } else {
                            connection_text(style.locale, "管理连接")
                        })
                        .size(SETTINGS_CONTROL_TEXT_SIZE)
                    )
                    .on_press(Message::Settings(message::SettingsMessage::ProviderConnectOpen(
                        p.id.clone()
                    )))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
                    button(
                        text(connection_text(style.locale, "编辑"))
                            .size(SETTINGS_CONTROL_TEXT_SIZE)
                    )
                    .on_press(Message::Settings(message::SettingsMessage::CustomProviderEditOpen(
                        p.id.clone()
                    ),))
                    .padding([8, 12])
                    .style(rounded_action_btn_style),
                ];
                let has_selection = s.connections.iter().any(|connection| {
                    connection.provider_id == p.id && connection.selected
                });
                if has_selection {
                    controls = controls.push(
                        button(text(connection_text(style.locale, "断开连接")).size(SETTINGS_CONTROL_TEXT_SIZE))
                            .on_press(Message::Settings(message::SettingsMessage::ProviderDisconnectRequested(p.id.clone())))
                            .padding([8, 12])
                            .style(rounded_action_btn_style),
                    );
                }
                controls
                .spacing(8)
                .align_y(Alignment::Center)
                .wrap()
                .align_x(Horizontal::Right)
                .into()
            };

            connected_panel = connected_panel.push(provider_item_row(
                &p.id,
                p.name.clone(),
                p.id.clone(),
                controls,
            ));

            if index + 1 != connected.len() {
                connected_panel = connected_panel.push(settings_divider());
            }
        }

        root = root.push(settings_group_card(connected_panel));
    }

    root = root.push(style.group_heading(connection_text(style.locale, "热门提供商"), connection_text(
            style.locale,
            "根据热门模式匹配目录中的 provider，快速建立常用连接。",
        )));

    let official =
        popular_provider_match(SHIJU_OFFICIAL_PROVIDER_ID, &s.catalog_items, &s.providers);
    let mut official_controls =
        row![settings_value_badge(connection_text(style.locale, "官方推荐"))]
            .spacing(8)
            .align_y(Alignment::Center);
    if official.is_connected {
        official_controls = official_controls
            .push(settings_value_badge(connection_text(style.locale, "已连接")));
    } else {
        official_controls = official_controls.push(
            button(
                text(connection_text(style.locale, "连接")).size(SETTINGS_CONTROL_TEXT_SIZE),
            )
            .on_press(Message::Settings(message::SettingsMessage::ProviderConnectOpen(
                SHIJU_OFFICIAL_PROVIDER_ID.to_string(),
            )))
            .padding([8, 12])
            .style(primary_action_btn_style),
        );
    }
    let mut has_popular = desktop_ui_controls::shiju_cloud_enabled();
    let mut popular_panel = column![].extend(has_popular.then(|| provider_item_row(
        SHIJU_OFFICIAL_PROVIDER_ID,
        official.display,
        connection_text(style.locale, "识矩官方模型服务，连接后可自动发现可用模型。"),
        official_controls.wrap().align_x(Horizontal::Right),
    )));

    for (original_index, pat) in s
        .popular_patterns
        .iter()
        .enumerate()
        .filter(|(_, pattern)| !is_shiju_official_provider_id(pattern))
    {
        let PopularProviderMatch { display, provider_id, is_connected } =
            popular_provider_match(pat, &s.catalog_items, &s.providers);

        let logo_id = provider_id.clone().unwrap_or_else(|| "agent".to_owned());
        let mut controls = row![].spacing(8).align_y(Alignment::Center);

        if is_connected {
            controls =
                controls.push(settings_value_badge(connection_text(style.locale, "已连接")));
        } else if provider_id.is_none() {
            controls =
                controls.push(settings_value_badge(connection_text(style.locale, "未发现")));
        }

        if let Some(pid) = provider_id.clone().filter(|_| !is_connected) {
            controls = controls.push(
                button(
                    text(connection_text(style.locale, "连接"))
                        .size(SETTINGS_CONTROL_TEXT_SIZE),
                )
                .on_press(Message::Settings(message::SettingsMessage::ProviderConnectOpen(pid)))
                .padding([8, 12])
                .style(primary_action_btn_style),
            );
        }

        controls = controls.push(
            button(
                text(connection_text(style.locale, "移除")).size(SETTINGS_CONTROL_TEXT_SIZE),
            )
            .on_press(Message::Settings(message::SettingsMessage::PopularProviderRemove(
                original_index,
            )))
            .padding([8, 12])
            .style(rounded_action_btn_style),
        );

        let description = provider_id
            .map(|pid| format!("{} ID: {}", connection_text(style.locale, "提供商"), pid))
            .unwrap_or_else(|| owned_text(style.locale, "匹配模式：%s", std::slice::from_ref(pat)));

        if has_popular {
            popular_panel = popular_panel.push(settings_divider());
        }
        has_popular = true;
        popular_panel = popular_panel.push(provider_item_row(
            logo_id,
            display,
            description,
            controls.wrap().align_x(Horizontal::Right),
        ));
    }

    let discover_title = connection_text(style.locale, "发现更多提供商");
    let popular_action = settings_section_content(
        row![
            style.help_label(discover_title, text(discover_title).size(13), connection_text(
                    style.locale,
                    "从模型目录中浏览更多 provider，并快速加入热门或直接连接。"
                ))
            .width(Length::Fill)
            .wrap(),
            button(
                text(connection_text(style.locale, "更多模型提供商"))
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
            )
            .on_press(Message::Settings(message::SettingsMessage::ProviderCatalogOpen))
            .padding([8, 14])
            .style(primary_action_btn_style),
        ]
        .spacing(14)
        .align_y(Alignment::Center),
    );

    if has_popular {
        root = root.push(settings_group_card(popular_panel));
    }
    root = root.push(popular_action);

    root = root.push(style.group_heading(connection_text(style.locale, "自定义提供商"), connection_text(style.locale, "按 base URL 接入 OpenAI 兼容 provider。")));
    root = root.push(settings_group_card(provider_item_row(
        "agent",
        connection_text(style.locale, "OpenAI 兼容 provider"),
        "",
        row![
            button(
                text(connection_text(style.locale, "添加提供商"))
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
            )
            .on_press(Message::Settings(message::SettingsMessage::CustomProviderOpen))
            .padding([8, 12])
            .style(primary_action_btn_style),
        ]
        .align_y(Alignment::Center)
        .wrap()
        .align_x(Horizontal::Right),
    )));

    root.into()
}
