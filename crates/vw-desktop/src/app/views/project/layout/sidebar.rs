use crate::app::{App, Message, message};
use super::sessions_panel::project_sessions_panel_container;
use desktop_workspace::views::project::layout::sidebar as layout;

pub(super) fn wechat_sidebar_theme(app: &App) -> Option<iced::Theme> {
    use crate::app::components::top_bar::{ChatLayout, chat_layout};
    (chat_layout(app) == ChatLayout::Wechat).then(|| {
        let name = app.appearance.app_theme.to_string();
        iced::Theme::custom(
            name,
            iced::theme::Palette {
                background: iced::color!(0x393939),
                text: iced::color!(0xf1f1f1),
                primary: iced::color!(0x07c160),
                ..iced::theme::Palette::DARK
            },
        )
    })
}

pub fn sidebar_group(
    app: &App,
    width: f32,
    rail: f32,
    scale: f32,
    radius: f32,
) -> (iced::Element<'_, Message>, Option<iced::Element<'_, Message>>) {
    let expanded = app.navigation_panels.show_settings
        || app.navigation_tabs.screen.shows_workspace_session_sidebar();
    let (sidebar, handle) = layout::sidebar_group(
        expanded,
        super::super::components::projects_list(app, !expanded),
        project_sessions_panel_container(
            app,
            width,
            rail,
            scale,
            radius,
            app.navigation_tabs.project_path.clone(),
        ),
        Message::View(Box::new(message::ViewMessage::SettingsDragStarted)),
        width,
        rail,
        scale,
    );
    let sidebar = match wechat_sidebar_theme(app) {
        Some(theme) => iced::widget::themer(Some(theme), sidebar).into(),
        None => sidebar,
    };
    (sidebar, handle)
}
#[cfg(test)]
pub fn hover_overlay_layout<'a>(app: &'a App, left: iced::Element<'a, Message>, right: iced::Element<'a, Message>, width:f32, rail:f32, scale:f32, radius:f32, spacing:f32) -> iced::Element<'a, Message> {
    layout::hover_overlay_layout(left,right,app.workspace_state.hovered_recent_project.clone().map(|p| project_sessions_panel_container(app,width,rail,scale,radius,Some(p))), Message::Project(Box::new(message::ProjectMessage::RecentOverlayClosed)),width,rail,scale,spacing)
}
