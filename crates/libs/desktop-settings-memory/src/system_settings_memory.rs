use desktop_ui_controls::system_settings_common::help::settings_selectable_click_help_label as settings_hover_help_label;
use desktop_ui_controls::selectable_text::markdown_selection::selectable_titled_text;
use desktop_ui_controls::system_settings_common::{help::settings_click_help, tabs::settings_tab_button_with_active_help};
use crate::{fields::*, state::*, messages::{MemoryMessage, PageMessage}};
use desktop_ui_controls::system_settings_common::*;
use desktop_i18n::{I18n, settings_runtime::text as runtime_text};
use iced::{Element, Length};
use iced::widget::{button, column, text};
pub use crate::memory_tabs::{SettingsTabDescriptor, MEMORY_TABS, memory_tab_label};
pub fn view<'a, E: desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage + 'static>(s: &'a MemorySettingsState, storage: &'a StorageSettingsState, locale: config_ui::DesktopLocale, theme: &iced::Theme, embedding_routes: Element<'a, PageMessage<E>>) -> Element<'a, PageMessage<E>> {
    let i18n = I18n::new(locale);

    let general_section = column![
        settings_group_card(
            column![
                bool_row(
                    locale, theme,
                    runtime_text(locale, "自动保存"),
                    "",
                    s.auto_save,
                    runtime_text(locale, "自动保存用户输入到记忆"),
                    |value| {
                        PageMessage::Memory(MemoryMessage::AutoSaveToggled(
                            value,
                        ))
                    }
                ),
                settings_divider(),
                bool_row(
                    locale, theme,
                    runtime_text(locale, "记忆卫生清理"),
                    runtime_text(locale, "定期清理低价值或陈旧记忆。"),
                    s.hygiene_enabled,
                    runtime_text(locale, "启用记忆卫生清理"),
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::HygieneEnabledToggled(value),
                        )
                    },
                ),
                settings_divider(),
                bool_row(
                    locale, theme,
                    runtime_text(locale, "响应缓存"),
                    runtime_text(locale, "缓存部分响应结果以减少重复开销。"),
                    s.response_cache_enabled,
                    runtime_text(locale, "启用响应缓存"),
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ResponseCacheEnabledToggled(value),
                        )
                    },
                ),
                settings_divider(),
                bool_row(
                    locale, theme,
                    runtime_text(locale, "记忆快照"),
                    "",
                    s.snapshot_enabled,
                    runtime_text(locale, "启用记忆快照导出"),
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::SnapshotEnabledToggled(value),
                        )
                    },
                ),
                settings_divider(),
                bool_row(
                    locale, theme,
                    runtime_text(locale, "清理时快照"),
                    runtime_text(locale, "执行卫生清理时同步生成快照。"),
                    s.snapshot_on_hygiene,
                    runtime_text(locale, "清理时同步生成快照"),
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::SnapshotOnHygieneToggled(value),
                        )
                    },
                ),
                settings_divider(),
                bool_row(
                    locale, theme,
                    runtime_text(locale, "自动恢复"),
                    "",
                    s.auto_hydrate,
                    runtime_text(locale, "数据库缺失时自动从快照恢复"),
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::AutoHydrateToggled(value),
                        )
                    }
                ),
            ]
            .spacing(0)
        ),
    ]
    .spacing(16);

    let retention_section = column![
        settings_group_card(
            column![
                number_row(
                    runtime_text(locale, "归档天数"),
                    s.archive_after_days.to_string(),
                    runtime_text(locale, "天后归档"),
                    0.0,
                    3650.0,
                    1.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ArchiveAfterDaysChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "清除天数"),
                    s.purge_after_days.to_string(),
                    runtime_text(locale, "天后清除"),
                    0.0,
                    3650.0,
                    1.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::PurgeAfterDaysChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "对话保留天数"),
                    s.conversation_retention_days.to_string(),
                    runtime_text(locale, "天"),
                    0.0,
                    3650.0,
                    1.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ConversationRetentionDaysChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "嵌入缓存大小"),
                    s.embedding_cache_size.to_string(),
                    runtime_text(locale, "条"),
                    0.0,
                    1_000_000.0,
                    100.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::EmbeddingCacheSizeChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "分块最大 Token"),
                    s.chunk_max_tokens.to_string(),
                    "token",
                    1.0,
                    32_768.0,
                    16.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ChunkMaxTokensChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "缓存有效期"),
                    s.response_cache_ttl_minutes.to_string(),
                    runtime_text(locale, "分钟"),
                    0.0,
                    525_600.0,
                    5.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ResponseCacheTtlMinutesChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "缓存最大条目"),
                    s.response_cache_max_entries.to_string(),
                    runtime_text(locale, "条"),
                    0.0,
                    1_000_000.0,
                    100.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::ResponseCacheMaxEntriesChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "SQLite 超时"),
                    s.sqlite_open_timeout_secs.to_string(),
                    runtime_text(locale, "秒（0 表示无限等待）"),
                    0.0,
                    3600.0,
                    1.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::SqliteOpenTimeoutSecsChanged(value.round() as u32),
                        )
                    },
                ),
            ]
            .spacing(0)
        ),
    ]
    .spacing(16);

    let embedding_section = column![
        settings_group_card(
            column![
                text_row_with_help(
                    locale, theme,
                    runtime_text(locale, "嵌入提供者"),
                    runtime_text(locale, "阿里建议在嵌入路由里配置 alibaba-cn、text-embedding-v4 和 DashScope API Key。"),
                    "none / openai / alibaba-cn / custom:URL",
                    &s.embedding_provider,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::EmbeddingProviderChanged(value),
                        )
                    },
                ),
                settings_divider(),
                aligned_field_row(
                    column![
                        settings_hover_help_label(
                            i18n,
                            theme,
                            runtime_text(locale, "嵌入模型"),
                            settings_field_label(runtime_text(locale, "嵌入模型")),
                            runtime_text(locale, "填写模型名称，或用 hint:模式名 引用嵌入路由。"),
                        )
                        .wrap(),
                        button(text(runtime_text(locale, "hint:模式名")).size(13))
                            .on_press(PageMessage::Memory(
                                MemoryMessage::TabSelected(MemorySettingsTab::EmbeddingRoutes),
                            ))
                            .padding([3, 6])
                            .style(rounded_action_btn_style),
                    ]
                    .spacing(6),
                    settings_text_input("text-embedding-v4", &s.embedding_model)
                        .on_input(|value| {
                            PageMessage::Memory(
                                MemoryMessage::EmbeddingModelChanged(value),
                            )
                        })
                        .width(Length::Fill),
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "嵌入维度"),
                    s.embedding_dimensions.to_string(),
                    runtime_text(locale, "维"),
                    1.0,
                    65_536.0,
                    1.0,
                    0,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::EmbeddingDimensionsChanged(value.round() as u32),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "向量权重"),
                    format!("{:.2}", s.vector_weight),
                    "0.0 - 1.0",
                    0.0,
                    1.0,
                    0.01,
                    2,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::VectorWeightChanged(value),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "关键词权重"),
                    format!("{:.2}", s.keyword_weight),
                    "0.0 - 1.0",
                    0.0,
                    1.0,
                    0.01,
                    2,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::KeywordWeightChanged(value),
                        )
                    },
                ),
                settings_divider(),
                number_row(
                    runtime_text(locale, "最小相关度"),
                    format!("{:.2}", s.min_relevance_score),
                    "0.0 - 1.0",
                    0.0,
                    1.0,
                    0.01,
                    2,
                    PageMessage::None,
                    |value| {
                        PageMessage::Memory(
                            MemoryMessage::MinRelevanceScoreChanged(value),
                        )
                    },
                ),
            ]
            .spacing(0)
        ),
    ]
    .spacing(16);

    let tabs = settings_tab_row(MEMORY_TABS.iter().map(|descriptor| {
        let label = memory_tab_label(locale, descriptor.tab);
        settings_tab_button_with_active_help(
            label,
            descriptor.tab == s.active_tab,
            PageMessage::Memory(MemoryMessage::TabSelected(
                descriptor.tab,
            )),
            || {
                let description = match descriptor.tab {
                    MemorySettingsTab::General => "控制持久化、清理、快照和自动恢复等核心记忆行为。",
                    MemorySettingsTab::RetentionAndCache => "配置归档、清理、SQLite 打开超时与缓存容量。",
                    MemorySettingsTab::Embedding => "配置 embedding provider/model、维度和混合检索权重。",
                    MemorySettingsTab::EmbeddingRoutes => "按场景配置嵌入提供商、模型、维度和 API Key；在“嵌入与检索”中用 hint:模式名 引用。",
                    MemorySettingsTab::Storage => "选择记忆后端并配置连接。",
                };
                settings_click_help(selectable_titled_text(
                    label,
                    runtime_text(locale, description),
                    Some(theme.palette().text),
                    i18n,
                ))
            },
        )
        .into()
    }))
    .wrap();

    let selected_section: Element<'_, PageMessage<E>> = match s.active_tab {
        MemorySettingsTab::General => general_section.into(),
        MemorySettingsTab::RetentionAndCache => retention_section.into(),
        MemorySettingsTab::Embedding => embedding_section.into(),
        MemorySettingsTab::EmbeddingRoutes => {
            embedding_routes
        }
        MemorySettingsTab::Storage => storage_section(s, storage, locale, theme),
    };

    let mut sections = column![tabs]
    .spacing(16)
    .width(Length::Fill);

    if let Some(error) = active_save_error(s, storage) {
        sections = sections.push(settings_error_banner(
            desktop_i18n::settings_runtime::validation_error(locale, error),
        ));
    }

    sections.push(selected_section).into()
}

fn storage_section<'a, E: desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage + 'static>(
    state: &'a MemorySettingsState,
    storage: &'a StorageSettingsState,
    locale: config_ui::DesktopLocale,
    theme: &iced::Theme,
) -> Element<'a, PageMessage<E>> {
    let backend_row = field_row_with_help(
        locale,
        theme,
        runtime_text(locale, "存储后端"),
        runtime_text(locale, "选择记忆后端并保存。远程后端需要填写连接参数。"),
        settings_select(
            crate::memory_update::MEMORY_BACKEND_OPTIONS.map(str::to_owned),
            Some(state.backend.clone()),
            |value| PageMessage::Memory(MemoryMessage::BackendChanged(value)),
        )
        .disabled(storage.saving)
        .width(Length::Fill),
    );
    let mut content = column![settings_group_card(column![backend_row])].spacing(16);
    if state.backend == "postgres" {
        content = content.push(
            crate::system_settings_storage::embedded_view(storage, locale, theme)
                .map(PageMessage::Storage),
        );
    }
    let label = if storage.saving { "正在保存…" } else { "保存" };
    content
        .push(
            button(text(runtime_text(locale, label)))
                .padding([8, 14])
                .style(primary_action_btn_style)
                .on_press_maybe((!storage.saving).then_some(PageMessage::Memory(MemoryMessage::SaveBackend))),
        )
        .width(Length::Fill)
        .into()
}

pub fn active_save_error<'a>(s: &'a MemorySettingsState, storage: &'a StorageSettingsState) -> Option<&'a str> {
    match s.active_tab {
        MemorySettingsTab::Storage => storage.save_error.as_deref(),
        _ => s.save_error.as_deref(),
    }
}
