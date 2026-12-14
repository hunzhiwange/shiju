use super::{Message, ViewInput as WorkspaceInput};
use crate::views::{self, ViewInput};
use iced::Element;

pub(super) fn view<'a>(app: &WorkspaceInput<'a>) -> Element<'a, Message> {
    views::detail::view(
        &ViewInput {
            expert_hub: app.expert_hub,
            desktop_locale: app.desktop_locale,
            app_theme: app.app_theme,
        },
        app.last_copied_code_hash,
    )
}
