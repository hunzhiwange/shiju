use std::convert::identity;

use super::Message;
use super::fixture::Fixture;
use desktop_skill_hub::skill_hub::{ExpertHubSection, SkillTab};

#[test]
fn expert_hub_shell_builds_all_sections_and_skill_tabs() {
    let (mut app, _) = Fixture::new();

    for section in
        [ExpertHubSection::Experts, ExpertHubSection::Connectors, ExpertHubSection::Skills]
    {
        app.expert_hub.section = section;
        let element: iced::Element<'_, Message> = super::view(&app.input(), identity, identity, || {
            iced::widget::Space::new().into()
        });
        std::hint::black_box(element);
    }

    for tab in [
        SkillTab::Marketplace,
        SkillTab::Installed,
        SkillTab::System,
        SkillTab::Mine,
        SkillTab::Install,
    ] {
        app.expert_hub.skill_tab = tab;
        let element: iced::Element<'_, Message> = super::shiju_skills_view(&app.input(), identity, identity);
        std::hint::black_box(element);
    }
}
