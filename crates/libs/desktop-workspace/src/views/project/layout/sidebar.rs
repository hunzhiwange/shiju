use iced::{Element, Length};
use iced::widget::{Space, column, container, mouse_area, opaque, row, stack};
use super::super::handles::HResizeHandle;
use super::styles::left_rail_style;
use super::chrome::overlay_divider;

pub fn sidebar_group<'a, Message: Clone + 'static>(show_settings: bool, rail: Element<'a, Message>, projects_panel: Element<'a, Message>, drag: Message, settings_panel_width: f32, left_rail_width: f32, session_panel_width_scale: f32) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    if show_settings {
        let projects_list = rail;

        let sidebar = container(
            container(
                column![projects_list].align_x(iced::alignment::Horizontal::Center).spacing(2),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([10, 0])
            .style(left_rail_style),
        )
        .width(Length::Fixed(left_rail_width))
        .height(Length::Fill);

        let resize_handle = mouse_area(HResizeHandle)
            .on_press(drag);

        (
            row![sidebar, projects_panel]
                .width(Length::Fixed(
                    left_rail_width
                        + ((settings_panel_width - left_rail_width) * session_panel_width_scale)
                            .max(0.0),
                ))
                .height(Length::Fill)
                .into(),
            Some(resize_handle.into()),
        )
    } else {
        let projects_list = rail;

        let settings_toggle = container(
            container(projects_list)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([10, 0])
                .style(left_rail_style),
        )
        .width(Length::Fixed(left_rail_width))
        .height(Length::Fill);

        (settings_toggle.into(), None)
    }
}

pub fn hover_overlay_layout<'a, Message: Clone + 'static>(left_sidebar: Element<'a, Message>, right_column: Element<'a, Message>, hover_panel: Option<Element<'a, Message>>, close: Message, settings_panel_width: f32, left_rail_width: f32, session_panel_width_scale: f32, spacing: f32) -> Element<'a, Message> {
    let workspace = row![
        Space::new().width(Length::Fixed(left_rail_width)),
        overlay_divider(spacing),
        right_column,
    ]
    .spacing(spacing)
    .width(Length::Fill)
    .height(Length::Fill);

    let mut workspace = mouse_area(workspace);
    let sidebar = row![left_sidebar].height(Length::Fill);
    let hovering = hover_panel.is_some();
    let sidebar = if let Some(panel) = hover_panel {
        // The opaque sidebar masks the workspace until the pointer actually reaches it.
        workspace = workspace.on_enter(close.clone());
        let panel_width = ((settings_panel_width - left_rail_width) * session_panel_width_scale).max(0.0);
        sidebar.push(panel).width(Length::Fixed(left_rail_width + panel_width))
    } else {
        sidebar.width(Length::Fixed(left_rail_width))
    };

    let mut area = mouse_area(stack![workspace, opaque(sidebar)]);
    if hovering {
        area = area.on_exit(close);
    }
    area.into()
}
