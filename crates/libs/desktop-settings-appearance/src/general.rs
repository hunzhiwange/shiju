use crate::general_fields::{self, GeneralSettingField};
use crate::headings::{
    HelpRenderer, settings_flexible_row_with_help, settings_group_heading_with_help,
};
use desktop_i18n::I18n;
use desktop_settings_security::SettingsTabDescriptor as TabDescriptor;
use desktop_ui_controls::settings_navigation::GeneralSettingsTab;
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::system_settings_common::{
    help::settings_click_help, tabs::settings_tab_button_with_active_help,
};
use iced::widget::{button, column, row, slider, text};
use iced::{Alignment, Element, Length, Theme};
use std::borrow::Cow;
pub struct View<'a, S> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: &'a Theme,
    pub shell: S,
    pub shell_options: Vec<S>,
    pub font_family: &'a str,
    pub displayed_font_size: f32,
    pub chat_timezone: &'a str,
    pub launch_at_login: bool,
    pub launch_at_login_busy: bool,
    pub close_to_tray: bool,
    pub shiju_cloud_saving: bool,
    pub task_completion_notification: bool,
    pub notification_supported: bool,
    pub visual_quality_mode: config_ui::VisualQualityMode,
    pub window_backdrop_mode: config_ui::WindowBackdropMode,
    pub ambient_glow_enabled: bool,
    pub native_backdrop_supported: bool,
    pub general_settings_tab: GeneralSettingsTab,
}
#[derive(Debug, Clone)]
pub enum Action<S> {
    ShellSelected(S),
    TerminalSystemTheme,
    FontSelected(String),
    FontSizePreview(f32),
    FontSizePreviewCommit,
    LocaleSelected(config_ui::DesktopLocale),
    TimezoneSelected(String),
    ShijuCloudToggled(bool),
    LaunchAtLoginToggled(bool),
    CloseToTrayToggled(bool),
    TaskCompletionNotificationToggled(bool),
    TestTaskCompletionNotification,
    VisualQualityModeSelected(config_ui::VisualQualityMode),
    WindowBackdropModeSelected(config_ui::WindowBackdropMode),
    AmbientGlowToggled(bool),
    TabSelected(GeneralSettingsTab),
}
const GENERAL_CONTROL_WIDTH: f32 = 280.0;

pub const GENERAL_TABS: &[TabDescriptor<GeneralSettingsTab>] = &[
    TabDescriptor::new(GeneralSettingsTab::Interface, "界面", &[]),
    TabDescriptor::new(GeneralSettingsTab::Terminal, "终端", &[]),
    TabDescriptor::new(GeneralSettingsTab::Editor, "编辑器", &["editor", "code"]),
    TabDescriptor::new(
        GeneralSettingsTab::Themes,
        "主题",
        &["应用主题", "themes", "gallery", "palette", "custom", "builtin", "画廊", "配色", "色板"],
    ),
    TabDescriptor::new(
        GeneralSettingsTab::Companion,
        "智能伙伴",
        &["mini", "companion", "pet", "伙伴", "头像"],
    ),
];

fn general_field_with_help<'a, S, Message: Clone + 'static>(
    app: &View<'_, S>,
    help: HelpRenderer<Message>,
    field: &GeneralSettingField,
    description: impl Into<Cow<'a, str>>,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    settings_flexible_row_with_help(
        help,
        i18n,
        app.app_theme,
        i18n.__(field.label),
        description,
        GENERAL_CONTROL_WIDTH,
        control,
    )
    .id(field.id)
}

fn interface_field_row<'a, S, Message: Clone + 'static>(
    app: &View<'_, S>,
    help: HelpRenderer<Message>,
    field: &GeneralSettingField,
    description: impl Into<Cow<'a, str>>,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    general_field_with_help(app, help, field, description, control).padding([12, 0]).into()
}

pub fn view<
    'a,
    S: Clone + Copy + PartialEq + std::fmt::Display + 'static,
    Message: Clone + 'static,
>(
    app: &View<'a, S>,
    event: fn(Action<S>) -> Message,
    help: HelpRenderer<Message>,
    subpage: Element<'a, Message>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let locales = ["简体中文", "繁體中文", "English"];
    let locale_index = match app.desktop_locale {
        config_ui::DesktopLocale::SimplifiedChinese => 0,
        config_ui::DesktopLocale::TraditionalChinese => 1,
        config_ui::DesktopLocale::English => 2,
    };
    let locale_pick = settings_select(locales, Some(locales[locale_index]), move |label| {
        let locale = match label {
            "繁體中文" => config_ui::DesktopLocale::TraditionalChinese,
            "English" => config_ui::DesktopLocale::English,
            _ => config_ui::DesktopLocale::SimplifiedChinese,
        };
        event(Action::LocaleSelected(locale))
    })
    .width(GENERAL_CONTROL_WIDTH);

    let shell_pick = settings_select(app.shell_options.clone(), Some(app.shell), move |v| {
        event(Action::ShellSelected(v))
    })
    .width(GENERAL_CONTROL_WIDTH);

    let term_theme_pick =
        settings_select([i18n.__("跟随系统")], Some(i18n.__("跟随系统")), move |_| {
            event(Action::TerminalSystemTheme)
        })
        .width(GENERAL_CONTROL_WIDTH);

    let font_pick = settings_select(
        [
            "JetBrains Mono".to_string(),
            "Fira Code".to_string(),
            "Menlo".to_string(),
            "Monaco".to_string(),
        ],
        Some(app.font_family.to_string()),
        move |v| event(Action::FontSelected(v)),
    )
    .width(GENERAL_CONTROL_WIDTH);

    let timezone_pick = settings_select(
        config_ui::timezone_options().into_iter().map(str::to_string).collect::<Vec<_>>(),
        Some(app.chat_timezone.to_string()),
        move |v| event(Action::TimezoneSelected(v)),
    )
    .width(GENERAL_CONTROL_WIDTH);

    let quality_ultra = i18n.__("极致玻璃");
    let quality_balanced = i18n.__("平衡流畅");
    let quality_reduced = i18n.__("降低透明度");
    let selected_quality = match app.visual_quality_mode {
        config_ui::VisualQualityMode::Ultra => quality_ultra,
        config_ui::VisualQualityMode::Balanced => quality_balanced,
        config_ui::VisualQualityMode::ReducedTransparency => quality_reduced,
    };
    let visual_quality_pick = settings_select(
        [quality_ultra, quality_balanced, quality_reduced],
        Some(selected_quality),
        move |label| {
            let mode = if label == quality_ultra {
                config_ui::VisualQualityMode::Ultra
            } else if label == quality_reduced {
                config_ui::VisualQualityMode::ReducedTransparency
            } else {
                config_ui::VisualQualityMode::Balanced
            };
            event(Action::VisualQualityModeSelected(mode))
        },
    )
    .width(GENERAL_CONTROL_WIDTH);

    let backdrop_follow = i18n.__("跟随主题");
    let backdrop_native = i18n.__("开启系统毛玻璃");
    let backdrop_off = i18n.__("关闭");
    let selected_backdrop = match app.window_backdrop_mode {
        config_ui::WindowBackdropMode::FollowTheme => backdrop_follow,
        config_ui::WindowBackdropMode::NativeVibrancy => backdrop_native,
        config_ui::WindowBackdropMode::Off => backdrop_off,
    };
    let window_backdrop_pick = settings_select(
        [backdrop_follow, backdrop_native, backdrop_off],
        Some(selected_backdrop),
        move |label| {
            let mode = if label == backdrop_native {
                config_ui::WindowBackdropMode::NativeVibrancy
            } else if label == backdrop_off {
                config_ui::WindowBackdropMode::Off
            } else {
                config_ui::WindowBackdropMode::FollowTheme
            };
            event(Action::WindowBackdropModeSelected(mode))
        },
    )
    .width(GENERAL_CONTROL_WIDTH);
    let window_backdrop_control: Element<'_, Message> = if app.native_backdrop_supported {
        window_backdrop_pick.into()
    } else {
        column![
            window_backdrop_pick,
            text(i18n.__("当前平台不支持系统原生毛玻璃，已自动回退为应用内预模糊玻璃"))
                .size(12)
                .style(settings_muted_text_style),
        ]
        .spacing(6)
        .width(GENERAL_CONTROL_WIDTH)
        .into()
    };

    let reduced_transparency =
        app.visual_quality_mode == config_ui::VisualQualityMode::ReducedTransparency;
    let ambient_glow_toggle = settings_toggle(app.ambient_glow_enabled && !reduced_transparency)
        .on_toggle_maybe(
            (!reduced_transparency)
                .then_some(move |enabled| event(Action::AmbientGlowToggled(enabled))),
        );
    let ambient_glow_control: Element<'_, Message> = if reduced_transparency {
        row![
            text(i18n.__("降低透明度")).size(12).style(settings_muted_text_style),
            ambient_glow_toggle,
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .wrap()
        .into()
    } else {
        ambient_glow_toggle.into()
    };

    let launch_toggle = settings_toggle(app.launch_at_login).on_toggle_maybe(
        (!app.launch_at_login_busy && !cfg!(target_arch = "wasm32"))
            .then_some(move |enabled| event(Action::LaunchAtLoginToggled(enabled))),
    );
    let tray_toggle = settings_toggle(app.close_to_tray).on_toggle_maybe(
        (!cfg!(target_arch = "wasm32"))
            .then_some(move |enabled| event(Action::CloseToTrayToggled(enabled))),
    );

    let displayed_font_size = app.displayed_font_size;
    let size_slider =
        slider(10.0..=18.0, displayed_font_size, move |v| event(Action::FontSizePreview(v)))
            .on_release(event(Action::FontSizePreviewCommit))
            .width(Length::Fill);

    let active_tab = app.general_settings_tab;
    let tabs = settings_tab_row(GENERAL_TABS.iter().map(|descriptor| {
        let label = i18n.__(descriptor.label);
        settings_tab_button_with_active_help(
            label,
            descriptor.tab == active_tab,
            event(Action::TabSelected(descriptor.tab)),
            || {
                let description = match descriptor.tab {
                    GeneralSettingsTab::Themes => {
                        "浏览内置、预设与自定义主题，应用或管理本地主题包。"
                    }
                    _ => "通过标签切换界面、终端、编辑器与主题配置。",
                };
                settings_click_help(help(
                    label,
                    i18n.__(description).into(),
                    Some(app.app_theme.palette().text),
                    i18n,
                ))
            },
        )
        .into()
    }))
    .wrap();

    let content: Element<'_, Message> = match active_tab {
        GeneralSettingsTab::Interface => column![
            settings_group_heading_with_help(
                help,
                i18n,
                app.app_theme,
                i18n.__("界面"),
                i18n.__("应用外观与预览行为。"),
            ),
            settings_group_card(
                column![
                    interface_field_row(
                        app,
                        help,
                        &general_fields::LAUNCH_ON_LOGIN,
                        i18n.__("随系统自动启动识矩，仅对当前设备生效。"),
                        launch_toggle,
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::CLOSE_TO_TRAY,
                        i18n.__(if cfg!(target_os = "macos") {
                            "点击红色关闭按钮后继续运行；从屏幕顶部菜单栏的识矩图标显示窗口或退出。"
                        } else {
                            "关闭主窗口后在后台运行，可从托盘显示窗口或退出。"
                        }),
                        tray_toggle,
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::SHIJU_CLOUD,
                        i18n.__("关闭后隐藏识矩云账户和云服务入口，保留登录状态和数据。"),
                        settings_toggle(desktop_ui_controls::shiju_cloud_enabled())
                            .on_toggle_maybe((!app.shiju_cloud_saving).then_some(move |enabled| {
                                event(Action::ShijuCloudToggled(enabled))
                            }),),
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::LANGUAGE,
                        i18n.__("当前桌面端使用的界面语言。"),
                        locale_pick,
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::TASK_NOTIFICATION,
                        i18n.__(if app.notification_supported {
                            "本轮对话成功完成后发送系统通知，需在系统中允许通知。"
                        } else {
                            "当前仅支持 macOS 和 Windows 桌面端。"
                        }),
                        row![
                            button(text(i18n.__("发送测试通知")).size(13))
                                .on_press_maybe(
                                    app.notification_supported
                                        .then_some(event(Action::TestTaskCompletionNotification,),)
                                )
                                .padding([8, 14])
                                .style(rounded_action_btn_style),
                            settings_toggle(app.task_completion_notification).on_toggle_maybe(
                                app.notification_supported.then_some(move |enabled| event(
                                    Action::TaskCompletionNotificationToggled(enabled),
                                ),)
                            ),
                        ]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .wrap(),
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::CHAT_TIMEZONE,
                        i18n.__(
                            "用于模型时间上下文，新会话生效。定时任务在新建或重新保存时使用此设置。"
                        ),
                        timezone_pick,
                    ),
                ]
                .spacing(0)
            ),
            settings_group_heading_with_help(
                help,
                i18n,
                app.app_theme,
                i18n.__("视觉质感与性能"),
                format!(
                    "{} / {} / {}",
                    i18n.__("渲染质量"),
                    i18n.__("窗口原生毛玻璃"),
                    i18n.__("输入舱微光氛围"),
                ),
            ),
            settings_group_card(
                column![
                    interface_field_row(
                        app,
                        help,
                        &general_fields::VISUAL_QUALITY_MODE,
                        format!(
                            "{} / {} / {}",
                            i18n.__("极致玻璃"),
                            i18n.__("平衡流畅"),
                            i18n.__("降低透明度"),
                        ),
                        visual_quality_pick,
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::WINDOW_BACKDROP_MODE,
                        if app.native_backdrop_supported {
                            Cow::Owned(format!(
                                "{} / {} / {}",
                                i18n.__("跟随主题"),
                                i18n.__("开启系统毛玻璃"),
                                i18n.__("关闭"),
                            ))
                        } else {
                            Cow::Borrowed(
                                i18n.__(
                                    "当前平台不支持系统原生毛玻璃，已自动回退为应用内预模糊玻璃",
                                ),
                            )
                        },
                        window_backdrop_control,
                    ),
                    settings_divider(),
                    interface_field_row(
                        app,
                        help,
                        &general_fields::AMBIENT_GLOW,
                        i18n.__("开启悬浮输入舱星尘微光与受光高光效果；低配设备可关闭以节省 GPU",),
                        ambient_glow_control,
                    ),
                ]
                .spacing(0)
            ),
        ]
        .spacing(16)
        .into(),
        GeneralSettingsTab::Terminal => column![
            settings_group_heading_with_help(
                help,
                i18n,
                app.app_theme,
                i18n.__("终端"),
                i18n.__("默认 Shell、主题与字体。")
            ),
            settings_group_card(
                column![
                    general_field_with_help(
                        app,
                        help,
                        &general_fields::TERMINAL_SHELL,
                        i18n.__("新终端默认使用的 Shell。"),
                        shell_pick
                    ),
                    settings_divider(),
                    general_field_with_help(
                        app,
                        help,
                        &general_fields::TERMINAL_THEME,
                        i18n.__("当前仅跟随系统主题。"),
                        term_theme_pick
                    ),
                    settings_divider(),
                    general_field_with_help(
                        app,
                        help,
                        &general_fields::TERMINAL_FONT,
                        i18n.__("选择终端字体家族。"),
                        font_pick,
                    ),
                    settings_divider(),
                    general_field_with_help(
                        app,
                        help,
                        &general_fields::TERMINAL_FONT_SIZE,
                        i18n.__("在 10pt 到 18pt 之间调整终端字号。"),
                        row![
                            size_slider,
                            settings_value_badge(format!("{} pt", displayed_font_size as u32))
                        ]
                        .spacing(12)
                        .width(GENERAL_CONTROL_WIDTH)
                        .align_y(Alignment::Center),
                    ),
                ]
                .spacing(0)
            ),
        ]
        .spacing(16)
        .into(),
        GeneralSettingsTab::Editor => subpage,
        GeneralSettingsTab::Companion => subpage,
        GeneralSettingsTab::Themes => subpage,
    };

    column![tabs, content].spacing(28).padding([8, 7]).max_width(1040).into()
}
