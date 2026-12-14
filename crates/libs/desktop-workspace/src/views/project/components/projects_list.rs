use iced::widget::image::Handle as ImageHandle;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Image, Space, button, column, container, mouse_area, scrollable, text};
use iced::{Background, Color, ContentFit, Element, Length, Theme};

use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_svg_style, icon_svg};



use super::super::badge_styles::project_item_button_style;
use super::super::utils::{
    contrast_text_color, lighten_color, mix_color, project_accent_color, project_badge_label,
};

mod overflow;
#[derive(Debug, Clone)]
pub enum Message {
 OpenRecentPressed(String), RecentHovered(Option<String>), CodeProjectsMenuChanged(bool), OpenFolderPressed,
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
 pub selected_action: Option<ProjectListAction>,
 pub desktop_locale: config_ui::DesktopLocale,
 pub project_attention: Vec<(&'a str, bool)>,
}


const VISIBLE_PROJECTS: usize = 6;
const PROJECT_SCROLLBAR_GUTTER: u16 = 7;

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
    let badge_size = 36.0;
    let button_size = 42.0;
    let badge_radius = 16.0;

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
                .content_fit(ContentFit::Fill)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            container(
                text(label).size(17).font(badge_font).style(move |_theme: &Theme| {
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
        .style(move |theme: &Theme| {
            let p = theme.extended_palette();
            let is_dark = super::super::badge_styles::is_dark_theme(theme);
            let border_accent = selected || is_hovered;
            let border_width = if selected {
                2.0
            } else if is_hovered {
                1.5
            } else {
                0.0
            };
            let background = if has_image_icon {
                None
            } else if use_custom_bg {
                let highlighted_bg = if selected {
                    mix_color(accent, Color::WHITE, 0.18)
                } else if is_hovered {
                    mix_color(accent, Color::WHITE, 0.10)
                } else {
                    badge_bg
                };
                Some(Background::Color(highlighted_bg))
            } else {
                let highlighted_bg = if selected {
                    mix_color(badge_bg, accent, 0.26)
                } else if is_hovered {
                    mix_color(badge_bg, accent, 0.16)
                } else {
                    badge_bg
                };
                Some(Background::Color(highlighted_bg))
            };
            let border_color = if has_image_icon {
                if selected {
                    mix_color(accent, p.background.base.color, 0.22)
                } else if is_hovered {
                    mix_color(accent, p.background.base.color, 0.32)
                } else {
                    mix_color(p.background.strong.color, p.background.base.color, 0.55)
                }
            } else {
                if selected {
                    mix_color(accent, Color::WHITE, 0.12)
                } else if is_hovered {
                    mix_color(accent, Color::WHITE, 0.22)
                } else {
                    lighten_color(p.background.strong.color)
                }
            };
            iced::widget::container::Style {
                background,
                border: iced::Border {
                    width: border_width,
                    color: border_color,
                    radius: badge_radius.into(),
                },
                text_color: Some(badge_text),
                shadow: if border_accent {
                    iced::Shadow {
                        color: if has_image_icon {
                            Color::BLACK.scale_alpha(if is_dark { 0.24 } else { 0.10 })
                        } else {
                            accent.scale_alpha(if selected {
                                if is_dark { 0.28 } else { 0.16 }
                            } else if is_dark {
                                0.20
                            } else {
                                0.10
                            })
                        },
                        offset: iced::Vector::new(0.0, if selected { 8.0 } else { 6.0 }),
                        blur_radius: if selected { 18.0 } else { 14.0 },
                    }
                } else {
                    iced::Shadow::default()
                },
                ..Default::default()
            }
        });

    let badge_content: Element<'a, Message> = if has_attention {
        let dot = container(Space::new())
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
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

        iced::widget::stack![badge, dot_layer].into()
    } else {
        badge.into()
    };

    let content = if show_name {
        column![badge_content, SingleLineLabel::new(title, 12.0).centered()]
            .align_x(iced::Alignment::Center)
            .spacing(6)
            .into()
    } else {
        badge_content
    };
    let button = button(content)
        .on_press(Message::OpenRecentPressed(path));
    let button = if show_name {
        button.padding(8).width(Length::FillPortion(1))
    } else {
        button.padding(0).width(button_size).height(button_size)
    };
    button
        .style(move |theme: &Theme, status| {
            let effective_status =
                if is_hovered { iced::widget::button::Status::Hovered } else { status };
            project_item_button_style(theme, selected, accent, effective_status)
        })
        .into()
}

fn navigation_badge_button<'a>(
    label: &'static str,
    tooltip: &'static str,
    message: Message,
    selected: bool,
) -> Element<'a, Message> {
    let badge = container(
        text(label)
            .size(20)
            .font(iced::Font { weight: iced::font::Weight::Bold, ..Default::default() }),
    )
    .width(36)
    .height(36)
    .align_x(iced::alignment::Horizontal::Center)
    .align_y(iced::alignment::Vertical::Center);
    title_tooltip(navigation_badge(badge, message, selected), tooltip, TooltipPosition::Right)
}

fn navigation_badge<'a>(
    badge: impl Into<Element<'a, Message>>,
    message: Message,
    selected: bool,
) -> Element<'a, Message> {
    button(badge)
        .on_press(message)
        .padding(0)
        .width(42)
        .height(42)
        .style(move |theme: &Theme, status| {
            let p = theme.extended_palette();
            let is_dark = super::super::badge_styles::is_dark_theme(theme);
            let hover_bg = if is_dark {
                p.background.weak.color
            } else {
                mix_color(p.background.base.color, p.background.weak.color, 0.35)
            };
            if selected {
                return iced::widget::button::Style {
                    background: Some(Background::Color(hover_bg)),
                    text_color: p.background.base.text,
                    border: iced::Border { radius: 16.0.into(), ..Default::default() },
                    ..Default::default()
                };
            }
            let hover_text =
                if is_dark { p.primary.base.color } else { Color::from_rgb8(20, 20, 20) };
            let (bg, btn_border_color, btn_text_color) = match status {
                iced::widget::button::Status::Hovered => {
                    let border =
                        if is_dark { p.primary.base.color } else { p.background.strong.color };
                    (Some(hover_bg), border, hover_text)
                }
                iced::widget::button::Status::Pressed => {
                    (
                        Some(p.background.strong.color.scale_alpha(0.5)),
                        p.background.strong.color.scale_alpha(0.85),
                        p.background.strong.color.scale_alpha(0.85),
                    )
                }
                _ => {
                    (
                        Some(if is_dark {
                            p.background.base.color.scale_alpha(0.48)
                        } else {
                            Color::WHITE.scale_alpha(0.66)
                        }),
                        lighten_color(p.background.strong.color),
                        if is_dark {
                            lighten_color(p.background.strong.color)
                        } else {
                            Color::from_rgb8(20, 20, 20)
                        },
                    )
                }
            };
            iced::widget::button::Style {
                background: bg.map(Background::Color),
                text_color: btn_text_color,
                border: iced::Border { width: 1.0, color: btn_border_color, radius: 16.0.into() },
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(if is_dark { 0.16 } else { 0.08 }),
                    offset: iced::Vector::new(0.0, 10.0),
                    blur_radius: 20.0,
                },
                ..Default::default()
            }
        })
        .into()
}

pub fn open_project_badge_button<'a>(i18n: desktop_i18n::I18n) -> Element<'a, Message> {
    navigation_badge_button(
        "+",
        i18n.__("打开项目"),
        Message::OpenFolderPressed,
        false,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn expert_hub_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    navigation_badge_button(
        i18n.__("技"),
        i18n.__(if desktop_ui_controls::shiju_cloud_enabled() { "专家 · 技能 · 连接器" } else { "专家 · 技能" }),
        Message::ExpertHub,
        selected,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_skills_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    navigation_badge_button(
        i18n.__("识"),
        i18n.__("识矩技能"),
        Message::ShijuSkills,
        selected,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_apps_badge_button<'a>(i18n: desktop_i18n::I18n, selected: bool) -> Element<'a, Message> {
    navigation_badge_button(
        i18n.__("应"),
        i18n.__("识矩应用"),
        Message::ShijuApps,
        selected,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn digital_employees_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    use desktop_assets::assets::{Icon, get_icon};
    use iced::widget::svg;

    let badge = container(
        svg(get_icon(Icon::Person))
            .width(20)
            .height(20)
            .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) }),
    )
    .center_x(36)
    .center_y(36);
    title_tooltip(
        navigation_badge(badge, Message::DigitalEmployees, selected),
        i18n.__("数字员工"),
        TooltipPosition::Right,
    )
}

fn agent_settings_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    use iced::widget::svg;

    let badge = container(
        desktop_ui_controls::system_settings_common::icon_svg(
            desktop_assets::assets::Icon::Robot,
            20.0,
        )
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) }),
    )
    .center_x(36)
    .center_y(36);
    title_tooltip(
        navigation_badge(badge, Message::OpenAgentManagement, selected),
        i18n.__("智能体"),
        TooltipPosition::Right,
    )
}

fn cron_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let badge = container(
        icon_svg(desktop_assets::assets::Icon::Clock, 20.0).style(icon_btn_svg_style),
    )
    .center_x(36)
    .center_y(36);
    title_tooltip(navigation_badge(badge, Message::OpenCron, selected), i18n.__("定时任务"), TooltipPosition::Right)
}

fn projects_badge_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let badge = container(
        icon_svg(desktop_assets::assets::Icon::FolderOpen, 20.0).style(icon_btn_svg_style),
    )
    .center_x(36)
    .center_y(36);
    title_tooltip(
        navigation_badge(badge, Message::OpenProjects, selected),
        i18n.__("项目管理"),
        TooltipPosition::Right,
    )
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
    let mut projects_col = column![].spacing(8).align_x(iced::Alignment::Center);
    for &(path, name) in projects.iter().take(VISIBLE_PROJECTS) {
        let project = recent_project_badge(app, path, name);
        let title = project.title.clone();
        let path = project.path.clone();
        let button =
            title_tooltip(project_badge_button(project, false), title, TooltipPosition::Right);
        if menu_open {
            projects_col = projects_col.push(button);
            continue;
        }

        let hover = mouse_area(button)
            .on_enter(Message::RecentHovered(Some(path.clone())))
            .on_move(move |_| Message::RecentHovered(Some(path.clone())));
        projects_col = if collapsed_hover_mode {
            projects_col.push(hover)
        } else {
            projects_col.push(hover.on_exit(Message::RecentHovered(None)))
        };
    }

    if projects.len() > VISIBLE_PROJECTS {
        projects_col = projects_col.push(overflow::view(app, &projects, menu_open));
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
        });
    }
    #[cfg(target_arch = "wasm32")]
    {
        projects_col = projects_col
            .push(open_project_badge_button(i18n))
            .push(projects_badge_button(i18n, app.selected_action == Some(ProjectListAction::Projects)))
            .push(agent_settings_badge_button(i18n, app.selected_action == Some(ProjectListAction::AgentSettings)))
            .push(cron_badge_button(i18n, app.selected_action == Some(ProjectListAction::Cron)));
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
