use crate::views::workspace::{Message, ViewInput as WorkspaceInput};
use crate::views::{ViewInput, knowledge};
use iced::Element;
pub(super) fn view<'a>(app: &WorkspaceInput<'a>) -> Element<'a, Message> {
    knowledge::view(&ViewInput {
        expert_hub: app.expert_hub,
        desktop_locale: app.desktop_locale,
        app_theme: app.app_theme,
    })
}
