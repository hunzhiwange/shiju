use iced::widget::image::Handle as ImageHandle;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Image, Space, button, column, container, mouse_area, scrollable, svg, text};
use iced::{Background, Color, ContentFit, Element, Length, Theme};

use desktop_assets::assets::{Icon, get_icon};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::tooltip::tooltip_dark_style;

use super::super::utils::{
    contrast_text_color, lighten_color, mix_color, project_accent_color, project_badge_label,
};

mod overflow;
pub use overflow::SEARCH_INPUT_ID;
#[derive(Debug, Clone)]
pub enum Message {
 OpenRecentPressed(String), RecentHovered(Option<String>), CodeProjectsMenuChanged(bool), CodeProjectsSearchToggled, CodeProjectsSearchChanged(String), OpenFolderPressed,
 #[cfg(not(target_arch = "wasm32"))]
 ExpertHub,
 #[cfg(not(target_arch = "wasm32"))]
 ShijuSkills,
 #[cfg(not(target_arch = "wasm32"))]
 ShijuApps,
 #[cfg(not(target_arch = "wasm32"))]
 DigitalEmployees,
 OpenAgentManagement,
 OpenCron,
 OpenProjects,
}
pub struct Input<'a> {
 pub project_order: Option<&'a crate::project_order::ProjectOrder>,
 pub recent_projects: &'a [String],
 pub recent_projects_edits: &'a [String],
 pub recent_projects_meta: &'a [crate::project_message::edit_meta::RecentProjectMeta],
 pub project_path: &'a Option<String>,
 pub hovered_recent_project: &'a Option<String>,
 pub code_projects_menu_open: bool,
 pub code_projects_menu_search: Option<&'a str>,
 pub selected_action: Option<ProjectListAction>,
 pub desktop_locale: config_ui::DesktopLocale,
 pub project_attention: Vec<(&'a str, bool)>,
}


pub const CODE_LEFT_RAIL_WIDTH: f32 = 48.0;
const VISIBLE_PROJECTS: usize = 6;
const PROJECT_SCROLLBAR_GUTTER: u16 = 7;
const RAIL_BUTTON_SIZE: f32 = 32.0;
const RAIL_ICON_SIZE: f32 = 16.0;
const RAIL_COMPACT_ICON_SIZE: f32 = 15.0;
const RAIL_PROJECT_BADGE_SIZE: f32 = 20.0;
const PROJECT_BADGE_RADIUS: f32 = 999.0;
const RAIL_ITEM_SPACING: f32 = 5.0;

fn project_scroll_direction() -> Direction {
    Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))
}

pub fn title_tooltip<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    title: impl Into<String>,
    position: TooltipPosition,
) -> Element<'a, M> {
    let label = text(title.into())
        .size(12)
        .shaping(iced::widget::text::Shaping::Advanced)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph);
    Tooltip::new(
        content,
        container(label).max_width(360).padding([6, 10]).style(tooltip_dark_style),
        position,
    )
    .padding(0)
    .gap(8)
    .into()
}

fn parse_hex_color(input: &str) -> Option<Color> {
    let hex = input.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Color::from_rgb8(r, g, b))
}

fn icon_image_handle(icon: &str) -> Option<ImageHandle> {
    let raw = icon.trim();
    if raw.is_empty() {
        return None;
    }
    let path_str = raw.strip_prefix("file://").unwrap_or(raw);
    let path_str = path_str
        .strip_prefix("//")
        .map(|rest| format!("/{rest}"))
        .unwrap_or_else(|| path_str.to_string());
    let path = std::path::Path::new(&path_str);
    if path.exists() { Some(ImageHandle::from_path(path)) } else { None }
}

struct ProjectBadge {
    path: String,
    title: String,
    selected: bool,
    has_attention: bool,
    is_hovered: bool,
    custom_icon: Option<String>,
    custom_color: Option<Color>,
}

fn rail_button_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let palette = theme.extended_palette();
    let background = if matches!(status, button::Status::Pressed) {
        Some(palette.primary.weak.color.scale_alpha(0.42))
    } else if selected || matches!(status, button::Status::Hovered) {
        Some(palette.background.strong.color.scale_alpha(0.68))
    } else {
        None
    };
    button::Style {
        background: background.map(Background::Color),
        text_color: palette.background.base.text,
        border: iced::Border { radius: 8.0.into(), ..Default::default() },
        ..Default::default()
    }
}

pub(super) fn rail_icon(icon: Icon, selected: bool) -> svg::Svg<'static> {
    let size = match icon {
        Icon::Plus | Icon::Grid1x2 => RAIL_COMPACT_ICON_SIZE,
        _ => RAIL_ICON_SIZE,
    };
    let alpha = if selected { 0.96 } else { 0.78 };
    svg::Svg::new(get_icon(icon))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |theme: &Theme, _status| svg::Style {
            color: Some(if super::super::layout::styles::is_wechat(theme) {
                if selected { iced::color!(0x07c160) } else { iced::color!(0xb6b6b6) }
            } else {
                theme.palette().text.scale_alpha(alpha)
            }),
        })
}

fn rail_divider<'a>() -> Element<'a, Message> {
    container(Space::new().height(Length::Fixed(1.0)))
        .width(Length::Fixed(20.0))
        .style(|theme: &Theme| container::Style {
            background: Some(Background::Color(
                theme.extended_palette().background.strong.color.scale_alpha(0.52),
            )),
            ..Default::default()
        })
        .into()
}

fn project_badge_button<'a>(project: ProjectBadge, show_name: bool) -> Element<'a, Message> {
    let ProjectBadge {
        path,
        title,
        selected,
        has_attention,
        is_hovered,
        custom_icon,
        custom_color,
    } = project;
    let custom_icon_trimmed = custom_icon.as_deref().map(str::trim).filter(|v| !v.is_empty());
    let text_icon = custom_icon_trimmed
        .filter(|v| icon_image_handle(v).is_none())
        .map(|v| v.chars().next().unwrap_or_default().to_string());
    let label = text_icon.unwrap_or_else(|| project_badge_label(&title));
    let accent = custom_color.unwrap_or_else(|| project_accent_color(&path));
    let light_bg = lighten_color(accent);
    let badge_size = RAIL_PROJECT_BADGE_SIZE;
    let label_size: f32 = 11.0;

    let has_image_icon = custom_icon.as_deref().and_then(icon_image_handle).is_some();
    let use_custom_bg = custom_color.is_some() && custom_icon_trimmed.is_none() && !has_image_icon;
    let badge_bg = if use_custom_bg { accent } else { light_bg };
    let badge_text = if use_custom_bg { contrast_text_color(accent) } else { accent };

    let badge_font = if label.is_ascii() {
        iced::Font { weight: iced::font::Weight::Bold, ..Default::default() }
    } else {
        iced::Font::with_name(desktop_assets::fonts::ui_font_name())
    };

    let badge_content: Element<'a, Message> =
        if let Some(handle) = custom_icon.as_deref().and_then(icon_image_handle) {
            Image::new(handle)
                .border_radius(badge_size / 2.0)
                .content_fit(ContentFit::Fill)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            container(
                text(label).size(label_size).font(badge_font).style(move |_theme: &Theme| {
                    iced::widget::text::Style { color: Some(badge_text) }
                }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
        };

    let badge = container(badge_content)
        .width(Length::Fixed(badge_size))
        .height(Length::Fixed(badge_size))
        .clip(has_image_icon)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme: &Theme| {
            let background = if has_image_icon {
                None
            } else if use_custom_bg {
                let highlighted_bg = if selected {
                    mix_color(accent, Color::WHITE, 0.14)
                } else if is_hovered {
                    mix_color(accent, Color::WHITE, 0.08)
                } else {
                    badge_bg
                };
                Some(Background::Color(highlighted_bg))
            } else {
                let highlighted_bg = if selected {
                    mix_color(badge_bg, accent, 0.18)
                } else if is_hovered {
                    mix_color(badge_bg, accent, 0.10)
                } else {
                    badge_bg
                };
                Some(Background::Color(highlighted_bg))
            };
            iced::widget::container::Style {
                background,
                border: iced::Border {
                    width: 0.0,
                    color: Color::TRANSPARENT,
                    radius: PROJECT_BADGE_RADIUS.into(),
                },
                text_color: Some(badge_text),
                ..Default::default()
            }
        });

    let badge_content: Element<'a, Message> = if has_attention {
        let dot_size = if show_name { 8.0 } else { 6.0 };
        let dot = container(Space::new())
            .width(Length::Fixed(dot_size))
            .height(Length::Fixed(dot_size))
            .style(|theme: &Theme| {
                let bg = theme.extended_palette().background.base.color;
                container::Style {
                    background: Some(Background::Color(Color::from_rgb8(34, 197, 94))),
                    border: iced::Border { width: 1.0, color: bg, radius: 999.0.into() },
                    ..Default::default()
                }
            });

        let dot_layer = container(dot)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top);

        if show_name {
            iced::widget::stack![badge, dot_layer].into()
        } else {
            let stack_size = badge_size + 4.0;
            let centered = container(badge)
                .width(Length::Fixed(stack_size))
                .height(Length::Fixed(stack_size))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center);
            iced::widget::stack![centered, dot_layer].into()
        }
    } else {
        badge.into()
    };

    let content: Element<'a, Message> = if show_name {
        column![badge_content, SingleLineLabel::new(title, 12.0).centered()]
            .align_x(iced::Alignment::Center)
            .spacing(6)
            .into()
    } else {
        container(badge_content)
            .width(Length::Fixed(RAIL_BUTTON_SIZE))
            .height(Length::Fixed(RAIL_BUTTON_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    };
    let button = button(content).on_press(Message::OpenRecentPressed(path));
    let button = if show_name {
        button.padding(8).width(Length::FillPortion(1))
    } else {
        button.padding(0)
    };
    button
        .style(move |theme: &Theme, status| {
            let effective_status =
                if is_hovered { iced::widget::button::Status::Hovered } else { status };
            rail_button_style(theme, effective_status, selected)
        })
        .into()
}

pub(super) fn navigation_badge<'a>(
    badge: impl Into<Element<'a, Message>>,
    message: Message,
    selected: bool,
) -> Element<'a, Message> {
    button(
        container(badge)
            .width(Length::Fixed(RAIL_BUTTON_SIZE))
            .height(Length::Fixed(RAIL_BUTTON_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(message)
    .padding(0)
    .style(move |theme: &Theme, status| rail_button_style(theme, status, selected))
    .into()
}

fn rail_icon_button<'a>(
    icon: Icon,
    tooltip: &'static str,
    message: Message,
    selected: bool,
) -> Element<'a, Message> {
    title_tooltip(
        navigation_badge(rail_icon(icon, selected), message, selected),
        tooltip,
        TooltipPosition::Right,
    )
}

pub fn open_project_badge_button<'a>(i18n: desktop_i18n::I18n) -> Element<'a, Message> {
    rail_icon_button(Icon::Plus, i18n.__("打开项目"), Message::OpenFolderPressed, false)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn expert_hub_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    rail_icon_button(
        Icon::GearWideConnected,
        i18n.__(if desktop_ui_controls::shiju_cloud_enabled() {
            "专家 · 技能 · 连接器"
        } else {
            "专家 · 技能"
        }),
        Message::ExpertHub,
        selected,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_skills_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    rail_icon_button(Icon::Star, i18n.__("识矩技能"), Message::ShijuSkills, selected)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_apps_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    rail_icon_button(Icon::Grid1x2, i18n.__("识矩应用"), Message::ShijuApps, selected)
}

#[cfg(not(target_arch = "wasm32"))]
fn digital_employees_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    rail_icon_button(Icon::Person, i18n.__("数字员工"), Message::DigitalEmployees, selected)
}

fn agent_settings_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    rail_icon_button(Icon::Robot, i18n.__("智能体"), Message::OpenAgentManagement, selected)
}

fn cron_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    rail_icon_button(Icon::Clock, i18n.__("定时任务"), Message::OpenCron, selected)
}

fn projects_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    rail_icon_button(Icon::FolderOpen, i18n.__("项目管理"), Message::OpenProjects, selected)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectListAction {
    #[cfg(not(target_arch = "wasm32"))]
    OpenProject,
    #[cfg(not(target_arch = "wasm32"))]
    ExpertHub,
    #[cfg(not(target_arch = "wasm32"))]
    ShijuSkills,
    #[cfg(not(target_arch = "wasm32"))]
    ShijuApps,
    AgentSettings,
    #[cfg(not(target_arch = "wasm32"))]
    DigitalEmployees,
    Cron,
    Projects,
}

#[cfg(not(target_arch = "wasm32"))]
const PROJECT_LIST_ACTIONS: [ProjectListAction; 8] = [
    ProjectListAction::OpenProject,
    ProjectListAction::Projects,
    ProjectListAction::ExpertHub,
    ProjectListAction::ShijuSkills,
    ProjectListAction::ShijuApps,
    ProjectListAction::AgentSettings,
    ProjectListAction::DigitalEmployees,
    ProjectListAction::Cron,
];

#[cfg(not(target_arch = "wasm32"))]
pub fn project_list_action_order() -> [&'static str; 8] {
    PROJECT_LIST_ACTIONS.map(|action| match action {
        ProjectListAction::OpenProject => "open_project",
        ProjectListAction::ExpertHub => "expert_hub",
        ProjectListAction::ShijuSkills => "shiju_skills",
        ProjectListAction::ShijuApps => "shiju_apps",
        ProjectListAction::AgentSettings => "agent_settings",
        ProjectListAction::DigitalEmployees => "digital_employees",
        ProjectListAction::Cron => "cron",
        ProjectListAction::Projects => "projects",
    })
}

fn recent_project_badge(app: &Input<'_>, path: &str, name: &str) -> ProjectBadge {
    let path = path.to_owned();
    let title = if name.trim().is_empty() { path.clone() } else { name.to_owned() };
    let meta = app.recent_projects_meta.iter().find(|meta| meta.path == path);
    let selected = app.project_path.as_ref() == Some(&path);
    let has_attention = app.project_attention.iter().find(|(key, _)| *key == path).map(|(_, attention)| *attention).unwrap_or(false);
    let is_hovered = app.hovered_recent_project.as_ref() == Some(&path);
    ProjectBadge {
        path,
        title,
        selected,
        has_attention,
        is_hovered,
        custom_icon: meta.and_then(|meta| meta.icon.clone()),
        custom_color: meta.and_then(|meta| meta.icon_color.as_deref()).and_then(parse_hex_color),
    }
}

pub fn projects_list<'a>(app: &Input<'_>, collapsed_hover_mode: bool) -> Element<'a, Message> {
    projects_list_with_picker(app, collapsed_hover_mode, std::convert::identity, |trigger, entries, open| {
        overflow::view(app, trigger, entries, open)
    })
}

pub fn projects_list_with_picker<'a, M: 'a>(
    app: &Input<'_>,
    collapsed_hover_mode: bool,
    map: fn(Message) -> M,
    picker: impl FnOnce(Element<'a, M>, &[(&str, &str)], bool) -> Element<'a, M>,
) -> Element<'a, M> {
    let mut projects: Vec<_> = app
        .recent_projects
        .iter()
        .zip(app.recent_projects_edits)
        .map(|(path, name)| (path.as_str(), name.as_str()))
        .collect();
    if let Some(order) = app.project_order {
        order.sort(&mut projects, |(path, _)| path);
    }
    let menu_open = app.code_projects_menu_open && projects.len() > VISIBLE_PROJECTS;
    let mut projects_col = column![].spacing(RAIL_ITEM_SPACING).align_x(iced::Alignment::Center);
    for &(path, name) in projects.iter().take(VISIBLE_PROJECTS) {
        let project = recent_project_badge(app, path, name);
        let title = project.title.clone();
        let path = project.path.clone();
        let button =
            title_tooltip(project_badge_button(project, false), title, TooltipPosition::Right);
        if menu_open {
            projects_col = projects_col.push(button.map(map));
            continue;
        }

        let hover = mouse_area(button)
            .on_enter(Message::RecentHovered(Some(path.clone())))
            .on_move(move |_| Message::RecentHovered(Some(path.clone())));
        projects_col = if collapsed_hover_mode {
            projects_col.push(Element::from(hover).map(map))
        } else {
            projects_col.push(Element::from(hover.on_exit(Message::RecentHovered(None))).map(map))
        };
    }

    if projects.len() > VISIBLE_PROJECTS {
        projects_col = projects_col.push(picker(overflow::trigger(menu_open).map(map), &projects, menu_open));
    }

    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    for action in PROJECT_LIST_ACTIONS {
        if !desktop_ui_controls::shiju_cloud_enabled() && matches!(action,
            ProjectListAction::ShijuSkills | ProjectListAction::ShijuApps | ProjectListAction::DigitalEmployees
        ) {
            continue;
        }
        let selected = app.selected_action == Some(action);
        projects_col = projects_col.push(match action {
            ProjectListAction::OpenProject => open_project_badge_button(i18n),
            ProjectListAction::Projects => projects_badge_button(i18n, selected),
            ProjectListAction::ExpertHub => expert_hub_badge_button(i18n, selected),
            ProjectListAction::ShijuSkills => shiju_skills_badge_button(i18n, selected),
            ProjectListAction::ShijuApps => shiju_apps_badge_button(i18n, selected),
            ProjectListAction::AgentSettings => agent_settings_badge_button(i18n, selected),
            ProjectListAction::DigitalEmployees => digital_employees_badge_button(i18n, selected),
            ProjectListAction::Cron => cron_badge_button(i18n, selected),
        }.map(map));
        if action == ProjectListAction::OpenProject {
            projects_col = projects_col.push(rail_divider().map(map));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        projects_col = projects_col
            .push(open_project_badge_button(i18n).map(map))
            .push(rail_divider().map(map))
            .push(projects_badge_button(i18n, app.selected_action == Some(ProjectListAction::Projects)).map(map))
            .push(agent_settings_badge_button(i18n, app.selected_action == Some(ProjectListAction::AgentSettings)).map(map))
            .push(cron_badge_button(i18n, app.selected_action == Some(ProjectListAction::Cron)).map(map));
    }

    scrollable(
        container(projects_col)
            .width(Length::Fill)
            .padding([6, PROJECT_SCROLLBAR_GUTTER])
            .align_x(iced::alignment::Horizontal::Center),
    )
    .direction(project_scroll_direction())
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
#[cfg(test)]
#[path = "projects_list_tests.rs"]
mod projects_list_tests;
