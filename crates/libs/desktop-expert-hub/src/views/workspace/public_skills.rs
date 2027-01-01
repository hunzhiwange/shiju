use crate::views::workspace::{Message, ViewInput as WorkspaceInput};
use crate::views::{ViewInput, public_skills as domain};
use iced::Element;
pub(super) fn view<'a, M: Clone + 'static>(
    app: &WorkspaceInput<'a>,
    host_map: fn(Message) -> M,
    local_skills: impl FnOnce() -> Element<'a, M>,
) -> Element<'a, M> {
    let selected = match app.screen {
        super::Screen::Public(tab) => tab,
        _ => app.expert_hub.public_market.tab,
    };
    domain::view_at(
        &ViewInput {
            expert_hub: app.expert_hub,
            desktop_locale: app.desktop_locale,
            app_theme: app.app_theme,
        },
        selected,
        move |message| host_map(map(message)),
        local_skills,
    )
}
fn map(message: crate::views::Message) -> crate::views::workspace::Message {
    match message {
        crate::views::Message::SkillHub(m) => crate::views::workspace::Message::SkillHub(m),
        crate::views::Message::Connectors(m) => crate::views::workspace::Message::Connectors(m),
        crate::views::Message::StartBrowserLogin => crate::views::workspace::Message::Account(
            crate::views::workspace::AccountMessage::StartBrowserLogin,
        ),
        crate::views::Message::CopyCode(text) => crate::views::workspace::Message::CopyCode(text),
        crate::views::Message::OpenSkillSettings => crate::views::workspace::Message::OpenSkillSettings,
        crate::views::Message::None => crate::views::workspace::Message::None,
    }
}
pub(super) fn loading_view() -> Element<'static, Message> {
    domain::loading_view().map(map)
}
pub(super) fn error_view(i18n: desktop_i18n::I18n, error: &str) -> Element<'static, Message> {
    domain::error_view(i18n, error).map(map)
}
pub(super) fn suites_content(
    i18n: desktop_i18n::I18n,
    state: &desktop_skill_hub::skill_hub::PublicSkillMarketState,
) -> Element<'static, Message> {
    domain::suites_content(i18n, state).map(map)
}
pub(super) fn source_selector(
    i18n: desktop_i18n::I18n,
    state: &desktop_skill_hub::skill_hub::PublicSkillMarketState,
) -> Element<'static, Message> {
    domain::source_selector(i18n, state).map(map)
}
