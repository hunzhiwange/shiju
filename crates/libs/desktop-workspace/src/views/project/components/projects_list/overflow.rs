use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Element, Length, Radians};

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::overlays::SideOverlay;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_style, icon_btn_svg_style};
use desktop_ui_controls::system_settings_common::{
    icon_btn, icon_svg, settings_muted_text_style, settings_text_input, with_settings_modal_escape,
};

use super::{Input, Message};

use super::super::super::badge_styles::content_panel_style;
use super::{
    PROJECT_SCROLLBAR_GUTTER, TooltipPosition, navigation_badge, project_badge_button,
    project_scroll_direction, rail_icon, recent_project_badge, title_tooltip,
};

const PROJECTS_PER_ROW: usize = 4;
const HEADER_ACTION_SLOT_WIDTH: f32 = 26.0;
pub const SEARCH_INPUT_ID: &str = "code-projects-overflow-search";

fn matches_project(query: &str, path: &str, name: &str) -> bool {
    query.is_empty()
        || name.to_lowercase().contains(query)
        || path.to_lowercase().contains(query)
}

pub(super) fn trigger(open: bool) -> Element<'static, Message> {
    let open_menu = Message::CodeProjectsMenuChanged(true);
    let icon = rail_icon(Icon::DotsThreeVertical, open).rotation(Radians(std::f32::consts::FRAC_PI_2));
    let trigger = navigation_badge(icon, open_menu.clone(), open);
    if open { trigger } else { mouse_area(trigger).on_enter(open_menu).into() }
}

pub(super) fn view<'a>(
    app: &Input<'_>,
    trigger: Element<'a, Message>,
    entries: &[(&str, &str)],
    open: bool,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    if !open {
        return trigger;
    }

    let search_label = i18n.__("搜索项目");
    let (search_icon, search_tooltip) = if app.code_projects_menu_search.is_some() {
        (Icon::X, i18n.__("收起搜索"))
    } else {
        (Icon::Search, search_label)
    };
    let search_button = title_tooltip(
        button(icon_svg(search_icon, 14.0).style(icon_btn_svg_style))
            .padding([4, 6])
            .style(icon_btn_style)
            .on_press(Message::CodeProjectsSearchToggled),
        search_tooltip,
        TooltipPosition::Bottom,
    );
    let header = container(
        row![
            Space::new().width(Length::Fixed(HEADER_ACTION_SLOT_WIDTH)),
            container(text(i18n.__("全部项目")).size(14)).center_x(Length::Fill),
            container(search_button)
                .width(Length::Fixed(HEADER_ACTION_SLOT_WIDTH))
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([0, PROJECT_SCROLLBAR_GUTTER]);

    let query = app.code_projects_menu_search.unwrap_or_default().trim().to_lowercase();
    let filtered: Vec<(&str, &str)> = entries
        .iter()
        .copied()
        .filter(|&(path, name)| matches_project(&query, path, name))
        .collect();

    let body: Element<'static, Message> = if filtered.is_empty() {
        container(text(i18n.__("未找到匹配的项目")).size(13).style(settings_muted_text_style))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .padding([24, PROJECT_SCROLLBAR_GUTTER])
            .into()
    } else {
        let mut grid = column![].spacing(6);
        for chunk in filtered.chunks(PROJECTS_PER_ROW) {
            let mut projects = row![].spacing(6);
            for &(path, name) in chunk {
                let project = recent_project_badge(app, path, name);
                let title = project.title.clone();
                projects = projects.push(title_tooltip(
                    project_badge_button(project, true),
                    title,
                    TooltipPosition::Bottom,
                ));
            }
            for _ in chunk.len()..PROJECTS_PER_ROW {
                projects = projects.push(Space::new().width(Length::FillPortion(1)));
            }
            grid = grid.push(projects);
        }
        scrollable(container(grid).width(Length::Fill).padding([0, PROJECT_SCROLLBAR_GUTTER]))
            .direction(project_scroll_direction())
            .into()
    };

    let mut content = column![header].spacing(8);
    if let Some(search_query) = app.code_projects_menu_search {
        let input = settings_text_input(search_label, search_query)
            .id(SEARCH_INPUT_ID)
            .width(Length::Fill)
            .on_input(Message::CodeProjectsSearchChanged);
        let mut controls = row![input].spacing(4).align_y(Alignment::Center);
        if !search_query.is_empty() {
            controls = controls.push(icon_btn(
                Icon::Eraser,
                i18n.__("清空"),
                Some(Message::CodeProjectsSearchChanged(String::new())),
            ));
        }
        let search_row =
            container(controls).padding([0, PROJECT_SCROLLBAR_GUTTER]).width(Length::Fill);
        content = content.push(with_settings_modal_escape(
            search_row.into(),
            Message::CodeProjectsSearchToggled,
        ));
    }
    let panel = container(content.push(body))
        .width(440)
        .max_height(390)
        .padding([12, 6])
        .style(content_panel_style);

    let close_menu = Message::CodeProjectsMenuChanged(false);
    let mut overlay = SideOverlay::new(trigger, panel)
        .show(true)
        .gap(10.0)
        .on_close(close_menu.clone());
    if app.code_projects_menu_search.is_none() {
        overlay = overlay.on_mouse_exit(close_menu);
    }
    overlay.into()
}
