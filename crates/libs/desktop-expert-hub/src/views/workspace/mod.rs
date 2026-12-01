//! 组合专家、连接器、技能与资料知识库的专家中心桌面视图。

pub use crate::message::skill_hub::SkillHubMessage;
use desktop_skill_hub::skill_hub::ExpertHubSection;
type WorkspaceInput<'a> = ViewInput<'a>;
use iced::Element;

mod connectors;
mod detail;
mod experts;
mod install_guide;
mod installed_skills;
mod knowledge;
mod list;
mod public_skill_detail;
mod public_skills;
pub mod shiju_apps;
mod styles;
mod upgrade_actions;

fn section_tabs<M: Clone + 'static>(
    app: &WorkspaceInput<'_>,
    map: fn(Message) -> M,
) -> Element<'static, M> {
    use crate::views::shell::{self, Navigation};
    let screen = match app.screen {
        Screen::ExpertHub => shell::Screen::ExpertHub,
        Screen::ShijuSkills => shell::Screen::ShijuSkills,
        Screen::ShijuApps => shell::Screen::ShijuApps,
        _ => shell::Screen::Other,
    };
    shell::section_tabs(
        app.desktop_locale,
        app.expert_hub.section,
        screen,
        |message| match message {
            Navigation::SelectSection(section) => {
                Message::SkillHub(SkillHubMessage::SelectSection(section))
            }
            Navigation::OpenShijuSkills => Message::SkillHub(SkillHubMessage::OpenShijuSkills),
            Navigation::OpenShijuApps => Message::ShijuApps(ShijuAppsMessage::Open),
        },
        |label, description| {
            desktop_chat_view::message_view::markdown_selection::selectable_titled_text(
                label,
                description,
                Some(app.app_theme.palette().text),
                desktop_i18n::I18n::new(app.desktop_locale),
            )
        },
    )
    .map(map)
}

/// 构建专家中心一级分区，并为技能分区选择公共或识矩子页面。
pub fn view<'a, M: Clone + 'static>(
    app: &WorkspaceInput<'a>,
    map: fn(Message) -> M,
    layout: impl FnOnce(Element<'a, M>) -> Element<'a, M>,
    local_skills: impl FnOnce() -> Element<'a, M>,
) -> Element<'a, M> {
    let body = match app.expert_hub.section {
        ExpertHubSection::Experts => experts::view(app).map(map),
        ExpertHubSection::Connectors => connectors::view(app).map(map),
        ExpertHubSection::Knowledge => knowledge::view(app).map(map),
        ExpertHubSection::Skills if app.expert_hub.public_market.installed_open => {
            installed_skills::view(app).map(map)
        }
        ExpertHubSection::Skills if app.expert_hub.public_market.detail.is_some() => {
            public_skill_detail::view(app).map(map)
        }
        ExpertHubSection::Skills => public_skills::view(app, map, local_skills),
    };

    let base = layout(crate::views::shell::view(section_tabs(app, map), body));

    let base = installed_skills::with_delete_confirmation(app, base, map);
    connectors::with_binding_modal(app, base, map)
}

/// 构建兼容的识矩技能入口，复用专家中心技能列表与详情。
pub fn shiju_skills_view<'a, M: Clone + 'static>(
    app: &WorkspaceInput<'a>,
    map: fn(Message) -> M,
    layout: impl FnOnce(Element<'a, M>) -> Element<'a, M>,
) -> Element<'a, M> {
    let body = if app.expert_hub.detail.is_some() { detail::view(app) } else { list::view(app) };
    let base = layout(crate::views::shell::view(section_tabs(app, map), body.map(map)));
    let base = list::with_maintained_action(app, base, map);
    install_guide::with_uninstall_confirmation(app, base, map)
}

#[derive(Debug, Clone, Copy)]
pub enum Screen {
    ExpertHub,
    ShijuSkills,
    ShijuApps,
    Other,
}
#[derive(Debug, Clone)]
pub enum AccountMessage {
    StartBrowserLogin,
}
#[derive(Debug, Clone)]
pub enum ViewMessage {
    OpenUrlExternal(String),
}
#[derive(Debug, Clone)]
pub enum Message {
    SkillHub(crate::message::skill_hub::SkillHubMessage),
    OpenSkillSettings,
    ShijuApps(ShijuAppsMessage),
    Connectors(crate::message::connectors::ConnectorMessage),
    Account(AccountMessage),
    View(ViewMessage),
    CopyCode(String),
    AppendToInput(String),
    Selection { session_id: String, message_idx: usize, text_idx: usize, text: Option<String> },
    None,
}
pub use desktop_apps_ui::shiju_apps::ShijuAppsMessage;
pub struct ViewInput<'a> {
    pub expert_hub: &'a desktop_skill_hub::skill_hub::ExpertHubState,
    pub shiju_apps: &'a desktop_app_launch::ShijuAppsState,
    pub status_animation_frame: usize,
    pub desktop_locale: config_ui::DesktopLocale,
    pub app_theme: &'a iced::Theme,
    pub last_copied_code_hash: Option<u64>,
    pub project_path: &'a Option<String>,
    pub recent_projects: &'a [String],
    pub screen: Screen,
    pub has_project_chat: bool,
}

#[cfg(test)]
mod connectors_tests;
#[cfg(test)]
mod connectors_ui_refresh_39_tests;
#[cfg(test)]
mod detail_tests;
#[cfg(test)]
mod experts_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod list_tests;
#[cfg(test)]
mod mod_tests;
#[cfg(test)]
mod public_skill_detail_tests;
#[cfg(test)]
mod public_skills_tests;

pub use crate::message::skill_hub;

#[cfg(test)]
mod public_project_tests;

impl desktop_chat_view::message_view::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }
    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        use desktop_ui_controls::text_editor_context_menu::TextContextEffect;
        match effect {
            TextContextEffect::Copy(text) => Self::CopyCode(text),
            TextContextEffect::Append(text) => Self::AppendToInput(text),
            TextContextEffect::OpenUrl(url) => Self::View(ViewMessage::OpenUrlExternal(url)),
        }
    }
    fn selection(
        session_id: String,
        message_idx: usize,
        text_idx: usize,
        text: Option<String>,
    ) -> Self {
        Self::Selection { session_id, message_idx, text_idx, text }
    }
}
