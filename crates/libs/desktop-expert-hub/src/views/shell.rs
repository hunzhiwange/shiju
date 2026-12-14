use desktop_ui_controls::system_settings_common::{settings_tab_button, settings_tab_row};
use desktop_ui_controls::system_settings_common::help::settings_click_help;
use desktop_ui_controls::system_settings_common::tabs::settings_tab_button_with_active_help;
use desktop_i18n::I18n;
use desktop_skill_hub::skill_hub::ExpertHubSection;
use iced::{Element, Length};
use iced::widget::{column, container};
pub use crate::message::HubPage as Screen;
#[derive(Debug, Clone)]
pub enum Navigation { SelectSection(ExpertHubSection), OpenShijuSkills, OpenShijuApps }
pub fn section_tabs<M: Clone + 'static>(
    locale: config_ui::DesktopLocale,
    selected_section: ExpertHubSection,
    screen: Screen,
    map: fn(Navigation) -> M,
    render_help: impl Fn(&'static str, &'static str) -> Element<'static, M>,
) -> Element<'static, M> {
    let i18n = I18n::new(locale);
    let sections = [
        ("专家", ExpertHubSection::Experts, Some("浏览 SkillHub 专家包")),
        ("连接器", ExpertHubSection::Connectors, None),
        ("技能", ExpertHubSection::Skills, Some("发现适合当前工作的公开技能与套件")),
        ("识矩知识库", ExpertHubSection::Knowledge, None),
    ];
    let tabs = settings_tab_row(sections.into_iter().filter(|(_, section, _)| {
        desktop_ui_controls::shiju_cloud_enabled() || matches!(section, ExpertHubSection::Experts | ExpertHubSection::Skills)
    }).map(|(label, section, description)| {
        let label = i18n.__(label);
        let selected = screen == Screen::ExpertHub && selected_section == section;
        let on_press = map(Navigation::SelectSection(section));
        if let Some(description) = description {
            settings_tab_button_with_active_help(label, selected, on_press, || {
                settings_click_help(render_help(label, i18n.__(description)))
            })
            .into()
        } else {
            settings_tab_button(label, selected, Some(on_press)).into()
        }
    }));
    if !desktop_ui_controls::shiju_cloud_enabled() {
        return tabs.wrap().into();
    }
    tabs.push(settings_tab_button(
        i18n.__("识矩技能"),
        screen == Screen::ShijuSkills,
        Some(map(Navigation::OpenShijuSkills)),
    ))
    .push(settings_tab_button(
        i18n.__("识矩应用"),
        screen == Screen::ShijuApps,
        Some(map(Navigation::OpenShijuApps)),
    ))
    .wrap()
    .into()
}


pub fn view<'a, M: Clone + 'static>(tabs: Element<'a, M>, body: Element<'a, M>) -> Element<'a, M> {
    container(column![tabs, body].spacing(12))
        .width(Length::Fill).height(Length::Fill).padding([24, 28]).into()
}
