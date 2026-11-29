use crate::types::SkillsSettingsTab;
use config_skills::SkillsPromptInjectionMode;
use desktop_i18n::{I18n, settings_extensions::text as tr};
use desktop_ui_controls::system_settings_common::*;
use desktop_ui_controls::system_settings_common::tabs::settings_tab_button_with_active_help;
use iced::{
    Element, Length,
    widget::{checkbox, column},
};
#[derive(Clone, Copy)]
pub struct ConfigContext<'a> {
    pub help: crate::HelpRenderer<Message>,
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: &'a iced::Theme,
    pub auto_load_project_skills: bool,
    pub prompt_injection_mode: SkillsPromptInjectionMode,
}
#[derive(Clone, Debug)]
pub enum Message {
    None,
    HelpOpen,
    #[cfg(not(target_arch = "wasm32"))]
    OpenSkillList,
    CopyText(String),
    SkillsTabChanged(SkillsSettingsTab),
    SkillsProjectAutoLoadToggled(bool),
    SkillsPromptInjectionModeChanged(SkillsPromptInjectionMode),
}
pub fn field_row<'a>(
    app: ConfigContext<'_>,
    label: &'static str,
    description: &'static str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let label = (app.help)(
        I18n::new(app.desktop_locale),
        Some(app.app_theme),
        label,
        settings_field_label(label),
        description.into(),
    )
    .width(Length::Fill)
    .wrap();
    settings_flexible_row_with_label(label, 330.0, control).into()
}

pub fn skills_tab_button(
    locale: config_ui::DesktopLocale,
    label: &'static str,
    tab: SkillsSettingsTab,
    active_tab: SkillsSettingsTab,
) -> Element<'static, Message> {
    settings_tab_button_with_active_help(
        tr(locale, label),
        tab == active_tab,
        Message::SkillsTabChanged(tab),
        || {
            let description = match tab {
                SkillsSettingsTab::Skills => tr(locale, "浏览、搜索和导入技能，查看发现顺序并调整系统配置。"),
                SkillsSettingsTab::DiscoveryOrder => tr(locale, "同名技能只展示最先命中的目录，保持项目优先，避免列表重复。"),
                SkillsSettingsTab::SystemConfig => tr(locale, "这里配置项目技能默认加载与 prompt injection；目录顺序单独展示。"),
            };
            let i18n = I18n::new(locale);
            let summary = desktop_ui_controls::selectable_text::markdown_selection::selectable_titled_text(
                tr(locale, label),
                description,
                None,
                i18n,
            );
            help::settings_help_with_details(summary, i18n, Message::HelpOpen)
        },
    )
    .into()
}

pub const SKILLS_TAB_LABELS: &[(&str, SkillsSettingsTab)] = &[
    ("技能", SkillsSettingsTab::Skills),
    ("顺序", SkillsSettingsTab::DiscoveryOrder),
    ("系统配置", SkillsSettingsTab::SystemConfig),
];
pub fn skills_tab_labels() -> &'static [(&'static str, SkillsSettingsTab)] {
    SKILLS_TAB_LABELS
}

pub fn system_config_view(app: ConfigContext<'_>) -> Element<'static, Message> {
    let s = app;

    let project_auto_load_row = field_row(
        app,
        tr(app.desktop_locale, "项目技能"),
        tr(
            app.desktop_locale,
            "自动向委托代理提供项目及父级 skills、.agents/skills；无需逐项选择。",
        ),
        checkbox(s.auto_load_project_skills)
            .label(tr(app.desktop_locale, "默认加载项目技能"))
            .on_toggle(Message::SkillsProjectAutoLoadToggled)
            .text_size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_checkbox_style),
    );

    let full_label = tr(app.desktop_locale, "注入完整技能");
    let compact_label = tr(app.desktop_locale, "注入技能标题和描述");
    let mode_label = match s.prompt_injection_mode {
        SkillsPromptInjectionMode::Full => full_label,
        SkillsPromptInjectionMode::Compact => compact_label,
    };
    let mode_row = field_row(
        app,
        tr(app.desktop_locale, "提示注入模式"),
        tr(app.desktop_locale, "选择发送给模型的技能内容。"),
        settings_select(
            [full_label, compact_label],
            Some(mode_label),
            move |label| {
                Message::SkillsPromptInjectionModeChanged(if label == full_label {
                    SkillsPromptInjectionMode::Full
                } else {
                    SkillsPromptInjectionMode::Compact
                })
            },
        )
        .width(Length::Fill),
    );

    let config_card = column![
        settings_group_card(column![project_auto_load_row, mode_row]),
    ]
    .spacing(16)
    .width(Length::Fill);

    config_card.into()
}

/// Compose the skill page around the selected domain content.
pub fn view<'a, M: Clone + 'static>(
    app: ConfigContext<'_>,
    active_tab: SkillsSettingsTab,
    save_error: &'a Option<String>,
    content: Element<'a, M>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    #[cfg(not(target_arch = "wasm32"))]
    use iced::{Alignment, widget::row};
    let tabs = settings_tab_row(skills_tab_labels().iter().map(|(label, tab)| {
        skills_tab_button(app.desktop_locale, label, *tab, active_tab).map(map)
    }))
    .wrap();
    #[cfg(not(target_arch = "wasm32"))]
    let tabs = row![
        tabs,
        iced::widget::Space::new().width(Length::Fill),
        settings_tab_button(
            tr(app.desktop_locale, "技能列表"),
            false,
            Some(map(Message::OpenSkillList)),
        )
        .style(rounded_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    let mut page = column![tabs]
    .spacing(16)
    .width(Length::Fill);

    if let Some(error) = save_error {
        page = page.push(settings_error_banner(I18n::new(app.desktop_locale).__(error)));
    }
    page.push(content).into()
}

impl desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyText(text)
    }
    fn context(_: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        Self::None
    }
    fn selection(_: String, _: usize, _: usize, _: Option<String>) -> Self {
        Self::None
    }
}
