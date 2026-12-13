use super::browser::{
    DetailActionStyle, detail_action_button, empty_state, loading_banner, status_banner,
};
use super::catalog::{catalog_item_button_style, icon_svg};
use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_icon_tile_style,
    settings_muted_text_style, settings_page_heading_with_help, settings_panel_style,
    settings_divider, settings_success_badge, settings_text_input_style, settings_value_badge,
};
use desktop_i18n::{I18n, settings_extensions::text as tr};
use gateway_desktop_settings::{DEMO_PLUGIN_ICON_SVG, DEMO_PLUGIN_LOGO_SVG};
use crate::types::PluginCatalogItem;
use crate::Event as Message;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, responsive, row, scrollable, svg, text, text_input};
use iced::{Alignment, Element, Length};
use config_ui::DesktopLocale;

pub const PLUGINS_HELP: &str = "原包来源、依赖观察与信任状态；文件存在不代表运行兼容。";

pub fn plugin_matches_query(
    locale: DesktopLocale,
    plugin: &PluginCatalogItem,
    query: &str,
) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }

    let query = query.to_ascii_lowercase();
    plugin.id.to_ascii_lowercase().contains(&query)
        || plugin.display_name.to_ascii_lowercase().contains(&query)
        || plugin.version.to_ascii_lowercase().contains(&query)
        || plugin.description.to_ascii_lowercase().contains(&query)
        || source_label(locale, plugin).to_ascii_lowercase().contains(&query)
        || source_label(DesktopLocale::SimplifiedChinese, plugin)
            .to_ascii_lowercase()
            .contains(&query)
        || plugin
            .source_path
            .as_ref()
            .is_some_and(|path| path.to_ascii_lowercase().contains(&query))
}

pub fn plugin_set_enabled_message(plugin_id: &str, enabled: bool) -> Message {
    Message::PluginsSetEnabledRequested {
        plugin_id: plugin_id.to_string(),
        enabled,
    }
}

pub fn plugin_delete_message(plugin_id: &str) -> Message {
    Message::PluginsDeleteRequested(plugin_id.to_string())
}

fn plugin_initials(plugin: &PluginCatalogItem) -> String {
    let initials = plugin
        .display_name
        .split(|ch: char| ch.is_whitespace() || ch == '-' || ch == '_')
        .filter_map(|part| part.chars().next())
        .take(2)
        .collect::<String>();

    if initials.is_empty() {
        plugin.id.chars().take(2).collect::<String>().to_ascii_uppercase()
    } else {
        initials.to_ascii_uppercase()
    }
}

fn artwork_svg(data: &'static str, width: f32, height: f32) -> iced::widget::Svg<'static> {
    svg(svg::Handle::from_memory(data.as_bytes())).width(width).height(height)
}

fn status_badge(locale: DesktopLocale, enabled: bool) -> Element<'static, Message> {
    if enabled {
        settings_success_badge(tr(locale, "已启用"))
    } else {
        settings_value_badge(tr(locale, "已禁用"))
    }
}

pub fn plugin_catalog_item(
    locale: DesktopLocale,
    plugin: PluginCatalogItem,
    is_selected: bool,
) -> Element<'static, Message> {
    let icon: Element<'static, Message> =
        if plugin.artwork.as_ref().is_some_and(|asset| asset.demo_icon) {
            artwork_svg(DEMO_PLUGIN_ICON_SVG, 32.0, 32.0).into()
        } else {
            text(plugin_initials(&plugin)).size(16).into()
        };
    let plugin_id = plugin.id.clone();
    let display_name = plugin.display_name.clone();
    let version = plugin.version.clone();
    let description = plugin.description.clone();
    let component_text =
        desktop_i18n::__!(desktop_i18n::I18n::new(locale), "%u 个组件", plugin.component_count)
            .expect("valid skills display template");
    let details = column![
        row![
            text(display_name)
                .size(15)
                .width(Length::Fill)
                .wrapping(iced::widget::text::Wrapping::Glyph),
            status_badge(locale, plugin.enabled),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        text(description)
            .size(13)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::Glyph)
            .style(settings_muted_text_style),
        row![
            text(plugin_id)
                .size(12)
                .wrapping(iced::widget::text::Wrapping::Glyph)
                .style(settings_muted_text_style),
            text(format!("v{version}")).size(12).style(settings_muted_text_style),
            text(component_text).size(12).style(settings_muted_text_style),
        ]
        .extend(plugin.origin.is_builtin().then(|| {
            text(tr(locale, "内置")).size(12).style(settings_muted_text_style).into()
        }))
        .spacing(10)
        .align_y(Alignment::Center)
        .wrap(),
    ]
    .extend(plugin.dependency_checks.iter().any(|check| check.status != "present").then(|| {
        text(tr(locale, super::plugin_dependency_summary(&plugin.dependency_checks)))
            .size(12)
            .into()
    }))
    .spacing(8)
    .width(Length::Fill);

    let content = container(
        row![
            container(icon)
                .width(44)
                .height(44)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center)
                .style(settings_icon_tile_style),
            details,
        ]
        .spacing(14)
        .align_y(Alignment::Start),
    )
    .width(Length::Fill);

    button(content)
        .width(Length::Fill)
        .padding([12, 14])
        .on_press(Message::PluginsSelected(plugin.id))
        .style(move |theme, status| {
            let mut style = catalog_item_button_style(theme, status, is_selected);
            if !is_selected {
                style.border.width = 0.0;
            }
            style
        })
        .into()
}

fn plugin_path_note(locale: DesktopLocale, path: Option<&str>) -> Element<'static, Message> {
    let text_value = path.unwrap_or(tr(locale, "未关联本地插件目录。")).to_string();
    row![
        icon_svg(Icon::FolderOpen, 15.0),
        text(text_value)
            .size(12)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::Glyph)
            .style(settings_muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Start)
    .into()
}

pub fn plugin_detail_panel(
    locale: DesktopLocale,
    selected: Option<&PluginCatalogItem>,
    busy: bool,
    can_open_folder: bool,
) -> Element<'static, Message> {
    let Some(plugin) = selected else {
        return empty_state(
            tr(locale, "未选择插件"),
            tr(locale, "从左侧列表选择一个插件查看本地管理动作。"),
        );
    };

    let plugin_id = plugin.id.clone();
    let display_name = plugin.display_name.clone();
    let description = plugin.description.clone();
    let path = plugin.source_path.as_deref().filter(|path| !path.trim().is_empty());
    let enabled = plugin.enabled;
    let component_count = plugin.component_count;
    let version = plugin.version.clone();

    let actions = row![
        detail_action_button(
            locale,
            "打开文件夹",
            Icon::FolderOpen,
            DetailActionStyle::Secondary,
            path.filter(|_| can_open_folder && !busy)
                .map(|path| Message::PluginsOpenFolder(path.to_owned())),
        ),
        detail_action_button(
            locale,
            tr(locale, "更新"),
            Icon::ArrowRepeat,
            DetailActionStyle::Secondary,
            (!busy).then_some(Message::PluginsUpdateOpen(
                plugin_id.clone()
            ))
        ),
        detail_action_button(
            locale,
            if enabled { tr(locale, "禁用") } else { tr(locale, "启用") },
            if enabled { Icon::EyeSlash } else { Icon::Eye },
            DetailActionStyle::Secondary,
            (!busy).then_some(plugin_set_enabled_message(&plugin_id, !enabled)),
        ),
    ]
    .extend((!plugin.origin.is_builtin()).then(|| {
        detail_action_button(
            locale,
            tr(locale, "删除"),
            Icon::Trash,
            DetailActionStyle::Danger,
            (!busy).then_some(plugin_delete_message(&plugin_id)),
        )
    }))
    .spacing(8)
    .align_y(Alignment::Center)
    .wrap();

    let logo = if plugin.artwork.as_ref().is_some_and(|asset| asset.demo_logo) {
        artwork_svg(DEMO_PLUGIN_LOGO_SVG, 112.0, 42.0)
    } else {
        icon_svg(Icon::Box, 18.0)
    };

    container(
        column![
            row![
                column![
                    text(display_name).size(18).wrapping(iced::widget::text::Wrapping::Glyph),
                    text(description)
                        .size(13)
                        .width(Length::Fill)
                        .wrapping(iced::widget::text::Wrapping::Glyph)
                        .style(settings_muted_text_style),
                ]
                .spacing(4)
                .width(Length::Fill),
                logo,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            row![
                text(format!("v{version}")).size(12).style(settings_muted_text_style),
                status_badge(locale, enabled),
                text(
                    desktop_i18n::__!(desktop_i18n::I18n::new(locale), "%u 个组件", component_count)
                        .expect("valid skills display template"),
                )
                .size(12)
                .style(settings_muted_text_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap(),
            settings_divider(),
            column![
                text(source_label(locale, plugin))
                    .size(13)
                    .wrapping(iced::widget::text::Wrapping::Glyph),
                plugin_path_note(locale, path),
            ]
            .spacing(8),
            actions,
            settings_divider(),
            column![
                text(tr(locale, super::plugin_dependency_summary(&plugin.dependency_checks)))
                    .size(13),
                text(tr(locale, hook_label(&plugin.hook_review))).size(12),
            ]
            .spacing(6),
        ]
        .extend((!plugin.dependency_checks.is_empty()).then(|| {
            dependency_panel(locale, &plugin.dependency_checks)
        }))
        .spacing(12),
    )
    .padding([16, 18])
    .width(Length::Fill)
    .style(settings_panel_style)
    .into()
}

pub fn view<'a>(app: ViewState<'a>) -> Element<'a, Message> {
    view_with_heading(app, true)
}

pub fn embedded_view(app: ViewState<'_>) -> Element<'_, Message> {
    view_with_heading(app, false)
}

fn view_with_heading(app: ViewState<'_>, show_heading: bool) -> Element<'_, Message> {
    let locale = app.desktop_locale;
    let s = app;
    let plugins = s
        .plugin_catalog
        .iter()
        .filter(|plugin| plugin_matches_query(locale, plugin, s.query.trim()))
        .cloned()
        .collect::<Vec<_>>();
    let selected = s
        .selected_plugin_id
        .as_ref()
        .and_then(|selected| plugins.iter().find(|plugin| plugin.id == *selected))
        .or_else(|| plugins.first())
        .cloned();

    let search_input = text_input(tr(locale, "搜索插件"), s.query)
        .on_input(Message::SkillsQueryChanged)
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style)
        .width(Length::Fill);

    let mut header = column![].spacing(16).width(Length::Fill);
    if show_heading {
        header = header.push(settings_page_heading_with_help(
            I18n::new(locale),
            app.app_theme,
            tr(locale, "插件"),
            tr(locale, PLUGINS_HELP),
        ));
    }
    let header = header
        .push(row![
            detail_action_button(
                locale,
                tr(locale, "安装插件"),
                Icon::Box,
                DetailActionStyle::Primary,
                (!s.plugin_loading).then_some(Message::PluginsInstallOpen),
            ),
            detail_action_button(
                locale,
                if s.plugin_loading { tr(locale, "刷新中") } else { tr(locale, "刷新") },
                Icon::ArrowRepeat,
                DetailActionStyle::Secondary,
                (!s.plugin_loading).then_some(Message::PluginsRefresh),
            ),
            text(
                desktop_i18n::__!(I18n::new(locale), "%u 个插件", plugins.len())
                    .expect("valid skills display template"),
            )
            .size(12)
            .style(settings_muted_text_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .wrap())
        .push(search_input);

    let mut content = column![header].spacing(16).width(Length::Fill);

    if let Some(message) = &s.plugin_status_message {
        let rendered = s
            .plugin_status_message_translation
            .as_ref()
            .map(|value| {
                value
                    .render(desktop_i18n::I18n::new(locale))
                    .expect("valid skills status template")
            })
            .unwrap_or_else(|| message.clone());
        content = content.push(status_banner(rendered, s.plugin_status_is_error));
    }

    if s.plugin_loading && s.plugin_catalog.is_empty() {
        content = content.push(loading_banner(tr(locale, "刷新中")));
        return content.into();
    }

    if plugins.is_empty() {
        content = content.push(empty_state(
            tr(locale, "暂无插件"),
            tr(locale, "本地插件目录中没有可展示的插件包。"),
        ));
        return content.into();
    }

    content = content.push(
        responsive(move |size| {
            let stacked = size.width < 760.0;
            let list = plugins.iter().cloned().fold(column![].spacing(8), |list, plugin| {
                let is_selected =
                    selected.as_ref().is_some_and(|selected| selected.id == plugin.id);
                list.push(plugin_catalog_item(locale, plugin, is_selected))
            });
            let list_panel = container(
                scrollable(list.padding([0, 7]))
                    .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
                    .height(Length::Shrink),
            )
            .max_height(if stacked { 244 } else { 484 })
            .width(Length::FillPortion(5));
            let detail_panel =
                container(plugin_detail_panel(
                    locale,
                    selected.as_ref(),
                    s.plugin_loading,
                    s.can_open_folder,
                ))
                    .width(Length::FillPortion(4));

            if stacked {
                column![list_panel, detail_panel].spacing(14).into()
            } else {
                row![list_panel, detail_panel].spacing(14).align_y(Alignment::Start).into()
            }
        })
        .height(Length::Shrink),
    );

    content.into()
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod plugins_tests;

fn source_label(locale: DesktopLocale, plugin: &PluginCatalogItem) -> String {
    let kind = match plugin.origin.kind.as_str() {
        "git" => "Git",
        "npm" => "npm",
        "local" => tr(locale, "本地安装"),
        "builtin" => tr(locale, "内置"),
        "directory" => tr(locale, "目录发现"),
        _ => tr(locale, "来源待确认"),
    };
    let market = plugin.origin.marketplace.as_deref().unwrap_or(tr(locale, "无市场归属"));
    desktop_i18n::__!(
        desktop_i18n::I18n::new(locale),
        "来源：%s · %s · 解析版本 %s",
        (kind).to_string(),
        (market).to_string(),
        (plugin.origin.resolved_version.as_deref().unwrap_or(tr(locale, "未记录"))).to_string()
    )
    .expect("valid skills display template")
}
fn hook_label(status: &str) -> &'static str {
    match status {
        "not_declared" => "未声明钩子",
        "pending" => "钩子待信任；审核前不会执行",
        "trusted" => "已记录钩子信任；仍受宿主策略约束",
        "unsupported" => "钩子含不支持的声明",
        _ => "钩子信任状态待验证",
    }
}
fn dependency_panel(
    locale: DesktopLocale,
    checks: &[gateway_desktop_settings::DesktopPluginDependencyDto],
) -> Element<'static, Message> {
    let content = checks.iter().fold(column![].spacing(9), |column, check| {
        let label = match check.status.as_str() {
            "present" => tr(locale, "已检测存在"),
            "missing_host" => tr(locale, "缺少宿主程序"),
            "missing_package" => tr(locale, "包内资源缺失"),
            "unverified" => tr(locale, "待验证"),
            "scope_excluded" => tr(locale, "范围外托管能力"),
            "unsupported_platform" => tr(locale, "当前网关平台不支持"),
            "invalid" => tr(locale, "声明无效"),
            _ => tr(locale, "未知状态"),
        };
        let detail = if check.status == "unsupported_platform" {
            tr(locale, "原生电脑操控需要 macOS 网关。")
        } else {
            &check.detail
        };
        column.push(
            column![
                text(format!("{} · {}：{label}", check.component, check.dependency))
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::Glyph),
                text(detail.to_owned())
                    .size(12)
                    .wrapping(iced::widget::text::Wrapping::Glyph)
                    .style(settings_muted_text_style),
            ]
            .spacing(3),
        )
    });
    container(
        scrollable(content.padding([0, 7]))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .height(Length::Shrink),
    )
    .max_height(180)
    .into()
}

#[derive(Clone, Copy)]
pub struct ViewState<'a> {
 pub can_open_folder: bool,
 pub desktop_locale: DesktopLocale, pub app_theme: &'a iced::Theme,
 pub query: &'a String, pub plugin_catalog: &'a Vec<PluginCatalogItem>,
 pub selected_plugin_id: &'a Option<String>, pub plugin_loading: bool,
 pub plugin_status_message: &'a Option<String>, pub plugin_status_message_translation: &'a Option<desktop_i18n::format::Message>, pub plugin_status_is_error: bool,
}

pub(crate) fn failure_feedback(locale: DesktopLocale, error: &str) -> String {
    desktop_i18n::__!(I18n::new(locale), "插件安装失败：%s", error)
        .expect("valid plugin failure template")
}
