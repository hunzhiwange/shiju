use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{
    Space, Stack, button, column, container, mouse_area, row, scrollable, svg, text,
};
use iced::{Background, Border, Color, Element, Length, Point, Shadow, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{
    FadeEdge, GlassElevation, ResolvedGlassTokens, VisualQualityMode, edge_fade_style,
    glass_container_style, with_vertical_edge_fade,
};
use desktop_ui_controls::overlays::{BelowOverlay, PointBelowOverlay, SideOverlay};
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::tooltip::{tooltip_glass_style, tooltip_style};

use super::super::components::session_row::{
    SessionRowDetails, SessionRowStatus as WorkTaskStatus,
};
use super::super::components::sessions_panel::{
    self, SessionMenuProjectTarget, SessionMenuSpec, build_session_menu_with_spec,
};
use super::styles::{default_glass_tokens, work_surface_style};

pub mod events;
pub mod presentation;
use events::*;
use presentation::*;
mod rail;

pub const WORK_SIDEBAR_SCROLLBAR_WIDTH: u32 = 4;
pub const WORK_SIDEBAR_SCROLLBAR_GUTTER: f32 = 8.0;
pub const WORK_SIDEBAR_TOP_EDGE_FADE_PX: f32 = 12.0;
pub const WORK_SIDEBAR_DEFAULT_BOTTOM_EDGE_FADE_PX: f32 = 36.0;
pub const WORK_SIDEBAR_SCROLL_BOTTOM_PADDING: f32 = 24.0;
const WORK_NAVIGATION_ICON_COLUMN_WIDTH: f32 = 22.0;
const WORK_HEADER_ICON_SIZE: f32 = 16.0;
const WORK_HEADER_CONTROL_SIZE: f32 = 32.0;
const WORK_FILTER_CONTROL_SIZE: f32 = 30.0;
const MILLIS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;

mod model;
pub use model::{
    ModelInput, SpaceGroupKey, WorkSidebarModel, WorkSpaceGroup, WorkSpaceItem, WorkTaskGroup,
    WorkTaskItem, compare_sessions, header_icon_specs, model, more_menu_item_specs,
    navigation_specs, project_label,
};

#[derive(Clone, Default)]
pub struct SidebarGlassOptions<'a> {
    pub glass_tokens: Option<&'a ResolvedGlassTokens>,
    pub sidebar_bg: Option<iced::widget::image::Handle>,
}

pub fn effective_sidebar_fade_px(tokens: &ResolvedGlassTokens) -> f32 {
    if !tokens.sidebar_fade_px.is_finite() || tokens.sidebar_fade_px <= 0.0 {
        0.0
    } else {
        tokens.sidebar_fade_px.clamp(0.0, 48.0)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn expert_hub_message(section: ExpertHubSection) -> Message {
    Message::Batch(vec![
        Message::SkillHub(SkillHubMessage::Open),
        Message::SkillHub(SkillHubMessage::SelectSection(section)),
    ])
}

#[cfg(not(target_arch = "wasm32"))]
pub fn expert_hub_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[5];
    navigation_button_with_tokens(
        i18n,
        label,
        icon,
        Message::SkillHub(SkillHubMessage::Open),
        trailing,
        selected,
        None,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_apps_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[3];
    navigation_button_with_tokens(
        i18n,
        label,
        icon,
        Message::ShijuApps(ShijuAppsMessage::Open),
        trailing,
        selected,
        None,
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_skills_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[4];
    navigation_button_with_tokens(
        i18n,
        label,
        icon,
        Message::SkillHub(SkillHubMessage::OpenShijuSkills),
        trailing,
        selected,
        None,
    )
}

mod controls;
use controls::*;
pub use controls::{
    header_control_style_with_tokens, navigation_button_style_with_tokens,
    navigation_selection_style_with_tokens, sidebar_style, sidebar_style_with_tokens,
};

mod filters;
use filters::*;
pub use filters::{refresh_all_control, refresh_all_message, task_pool_control};

mod navigation;
use navigation::*;

pub struct TaskPresentation {
    pub wechat: bool,
    pub row: super::super::components::session_row::Input,
    pub thread_icon: Option<Element<'static, sessions_panel::Message>>,
    pub project_icon: Option<Element<'static, sessions_panel::Message>>,
    pub menu_anchor: Option<Point>,
}

fn muted_project_icon(
    icon: Element<'static, sessions_panel::Message>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, sessions_panel::Message> {
    let owned = tokens.cloned();
    let tint = container(Space::new()).width(Length::Fill).height(Length::Fill).style(
        move |theme: &Theme| {
            let bg = owned
                .as_ref()
                .map(|t| Background::Color(t.sidebar_bg.scale_alpha(0.45)))
                .or_else(|| work_surface_style(theme).background.map(|bg| bg.scale_alpha(0.5)));
            container::Style {
                background: bg,
                border: Border { radius: 5.0.into(), ..Default::default() },
                ..Default::default()
            }
        },
    );
    Stack::new().push(icon).push(tint).into()
}

fn task_button(
    app: &ViewInput<'_>,
    task: &WorkTaskItem,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let presentation = render(task);
    let open = task.message.clone();
    let content = super::super::components::session_row::session_row_with_project_icon_and_tokens(
        &presentation.row,
        &task.id,
        &task.details,
        task.status,
        sessions_panel::Message::Open,
        presentation.thread_icon.or_else(|| {
            presentation.project_icon.map(|icon| {
                if presentation.wechat { icon } else { muted_project_icon(icon, tokens) }
            })
        }),
        tokens,
        presentation.wechat,
    )
    .map(move |event| match event {
        sessions_panel::Message::Open => open.clone(),
        event => Message::Session(event),
    });
    if task.details.pending {
        return content;
    }
    let id = task.id.clone();
    let menu = presentation.menu_anchor.map(|anchor| {
        let projects = app
            .recent_projects
            .iter()
            .map(|candidate| SessionMenuProjectTarget {
                path: candidate.clone(),
                label: project_label(app.recent_projects, app.recent_projects_edits, candidate),
                is_current: candidate == &task.project_path,
            })
            .collect();
        (
            build_session_menu_with_spec(
                desktop_i18n::I18n::new(presentation.row.desktop_locale),
                SessionMenuSpec {
                    project_id: task.details.project_id().to_owned(),
                    session_id: task.id.clone(),
                    directory: task.details.directory.clone(),
                    pinned: presentation.row.pinned,
                    unread: task.status == WorkTaskStatus::Updated,
                    follow_up: app.custom_sections.menu_follow_up(
                        &task.id,
                        task.details.updated,
                        task.status,
                    ),
                    presets: app.custom_sections.snooze_presets.unwrap_or_default(),
                    compact: None,
                    projects,
                    custom_sections: &app.custom_sections.sections,
                    current_section_id: app.custom_sections.section_id_for_session(&task.id),
                },
            )
            .map(Message::Session),
            anchor,
        )
    });
    session_context_menu(
        content,
        move |position| {
            Message::Project(ProjectMessage::SessionRightClicked(
                id.clone(),
                position.x,
                position.y,
            ))
        },
        menu,
        Message::Project(ProjectMessage::SessionMenuClose),
    )
}

pub fn session_context_menu<'a, M: Clone + 'static>(
    content: Element<'a, M>,
    right_click: impl Fn(Point) -> M + 'a,
    menu: Option<(Element<'a, M>, Point)>,
    close: M,
) -> Element<'a, M> {
    let content: Element<'a, M> = RightClickArea::new(content, Box::new(right_click)).into();
    if let Some((menu, anchor)) = menu {
        PointBelowOverlay::new(content, menu)
            .show(true)
            .anchor(anchor)
            .within_window()
            .context_menu()
            .on_close(close)
            .into()
    } else {
        content
    }
}

mod lists;
use lists::*;
pub use lists::{project_create_message, project_navigation_message};

fn sidebar_tab_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    selected: bool,
    status: button::Status,
) -> button::Style {
    let (background, text_color) = if selected || status == button::Status::Pressed {
        (Some(tokens.sidebar_active_pill), tokens.text_primary)
    } else if status == button::Status::Hovered {
        (Some(tokens.sidebar_hover_pill), tokens.text_primary)
    } else {
        (None, tokens.text_muted)
    };
    let radius = tokens.radius_md.clamp(8.0, 10.0);
    button::Style {
        background: background.map(Background::Color),
        text_color,
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius.into() },
        ..Default::default()
    }
}

fn sidebar_tab(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    count: usize,
    tab: WorkSidebarTab,
    selected: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let count_tokens = tokens.cloned();
    let button_tokens = tokens.cloned();
    button(
        row![
            text(i18n.__(label)).size(13),
            text(format!("({count})")).size(11).style(move |theme: &Theme| text::Style {
                color: Some(resolve_tokens(count_tokens.as_ref(), theme).text_subtle),
            }),
        ]
        .spacing(5)
        .align_y(iced::Alignment::Center),
    )
    .on_press(Message::View(ViewMessage::WorkSidebarTabSelected(tab)))
    .padding([7, 10])
    .width(Length::Fill)
    .style(move |theme, status| {
        let resolved = resolve_tokens(button_tokens.as_ref(), theme);
        sidebar_tab_style_with_tokens(&resolved, selected, status)
    })
    .into()
}

fn tabs_with_tokens(
    i18n: desktop_i18n::I18n,
    model: &WorkSidebarModel,
    selected: WorkSidebarTab,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    row![
        sidebar_tab(
            i18n,
            i18n.__("任务"),
            model.task_total,
            WorkSidebarTab::Tasks,
            selected == WorkSidebarTab::Tasks,
            tokens,
        ),
        sidebar_tab(
            i18n,
            i18n.__("空间"),
            model.space_total,
            WorkSidebarTab::Spaces,
            selected == WorkSidebarTab::Spaces,
            tokens,
        ),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill)
    .into()
}

fn adaptive_edge_fade_strip<'a, M: 'a>(edge: FadeEdge, extent_px: f32) -> Element<'a, M> {
    if !extent_px.is_finite() || extent_px <= 0.0 {
        return Space::new().width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    }
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fixed(extent_px))
        .style(move |theme: &Theme| edge_fade_style(edge, default_glass_tokens(theme).sidebar_bg))
        .into()
}

fn sidebar_scroll_with_edge_fade<'a, M: 'a>(
    scroll: Element<'a, M>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, M> {
    if let Some(tokens) = tokens {
        let bottom_fade = effective_sidebar_fade_px(tokens);
        let top_fade = if bottom_fade > 0.0 { WORK_SIDEBAR_TOP_EDGE_FADE_PX } else { 0.0 };
        return with_vertical_edge_fade(scroll, tokens.sidebar_bg, top_fade, bottom_fade);
    }

    let overlay = column![
        adaptive_edge_fade_strip(FadeEdge::Top, WORK_SIDEBAR_TOP_EDGE_FADE_PX),
        Space::new().width(Length::Fill).height(Length::Fill),
        adaptive_edge_fade_strip(FadeEdge::Bottom, WORK_SIDEBAR_DEFAULT_BOTTOM_EDGE_FADE_PX),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    Stack::new().push(scroll).push(overlay).into()
}

pub fn view<'a, M: Clone + 'static>(
    app: &ViewInput<'_>,
    model: &WorkSidebarModel,
    current_project: Option<Element<'a, M>>,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    space_icon: &dyn Fn(&WorkSpaceItem) -> Element<'static, Message>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    view_with_glass(
        app,
        model,
        current_project,
        render,
        space_icon,
        SidebarGlassOptions::default(),
        map,
    )
}

pub fn view_with_glass<'a, M: Clone + 'static>(
    app: &ViewInput<'_>,
    model: &WorkSidebarModel,
    current_project: Option<Element<'a, M>>,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    space_icon: &dyn Fn(&WorkSpaceItem) -> Element<'static, Message>,
    glass: SidebarGlassOptions<'_>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    let tokens = glass.glass_tokens;
    let active_list = match app.work_sidebar_tab {
        WorkSidebarTab::Tasks => tasks_section_with_tokens(app, model, render, tokens),
        WorkSidebarTab::Spaces => {
            spaces_section_with_tokens(app, model, render, space_icon, tokens)
        }
    };
    let scroll = scrollable(active_list.map(map))
        .direction(Direction::Vertical(
            Scrollbar::new()
                .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
                .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH),
        ))
        .width(Length::Fill)
        .height(Length::Fill);
    let scroll_with_fade = sidebar_scroll_with_edge_fade(scroll.into(), tokens);

    let mut navigation = column![].spacing(9);
    if !app.work_sidebar_collapsed {
        navigation = navigation.push(expanded_header_with_tokens(app, tokens).map(map));
    }
    if let Some(card) = current_project {
        navigation = navigation.push(card);
    }
    let primary_navigation = if app.work_sidebar_collapsed {
        new_task_button_with_tokens(app, tokens)
    } else {
        navigation_section_with_tokens(app, tokens)
    };

    let reduced_transparency =
        tokens.is_some_and(|t| t.quality_mode == VisualQualityMode::ReducedTransparency);
    let sidebar_bg_handle = if reduced_transparency { None } else { glass.sidebar_bg };
    let has_bg_image = sidebar_bg_handle.is_some();
    let sidebar_tokens = tokens.cloned();
    let show_rail = app.work_sidebar_collapsed;

    let sidebar_container = container(
        column![
            navigation.push(primary_navigation.map(map)),
            tabs_with_tokens(
                desktop_i18n::I18n::new(app.desktop_locale),
                model,
                app.work_sidebar_tab,
                tokens,
            )
            .map(map),
            scroll_with_fade,
        ]
        .spacing(9)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(if has_bg_image { Length::Fill } else { Length::Fixed(app.work_sidebar_width) })
    .height(Length::Fill)
    .padding([10, 10])
    .style(move |theme| {
        let mut style = if let Some(tokens) = sidebar_tokens.as_ref() {
            sidebar_style_with_tokens(tokens)
        } else {
            sidebar_style(theme)
        };
        if show_rail {
            style.border = Border::default();
        }
        style
    });

    let sidebar: Element<'a, M> = if let Some(handle) = sidebar_bg_handle {
        let bg_image = container(
            iced::widget::Image::new(handle)
                .content_fit(iced::ContentFit::Cover)
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true);
        Stack::new()
            .push(bg_image)
            .push(sidebar_container)
            .width(Length::Fixed(app.work_sidebar_width))
            .height(Length::Fill)
            .into()
    } else {
        sidebar_container.into()
    };

    let rail = if show_rail {
        rail::view_with_tokens(app, tokens).map(map)
    } else {
        Space::new().into()
    };
    row![rail, sidebar].into()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NavigationPage {
    Home,
    Agents,
    Projects,
    Cron,
    DigitalEmployees,
    ShijuApps,
    ShijuSkills,
    ExpertHub,
    Knowledge,
}

pub struct ViewInput<'a> {
    pub navigation_page: Option<NavigationPage>,
    pub desktop_locale: config_ui::DesktopLocale,
    pub recent_projects: &'a [String],
    pub recent_projects_edits: &'a [String],
    pub project_sessions_loading: &'a std::collections::HashSet<String>,
    pub work_sidebar_collapsed: bool,
    pub work_sidebar_more_open: bool,
    pub work_sidebar_filter_open: bool,
    pub work_sidebar_project_nav_hovered: bool,
    pub work_sidebar_filter_scope: WorkSidebarFilterScope,
    pub work_sidebar_filter_status: WorkSidebarFilterStatus,
    pub work_sidebar_filter_time: WorkSidebarFilterTime,
    pub work_sidebar_tab: WorkSidebarTab,
    pub work_sidebar_width: f32,
    pub new_session_creating: bool,
    pub custom_sections: &'a CustomSectionsCatalog,
    pub custom_section_menu: Option<&'a CustomSectionMenuKey>,
    pub custom_section_drag: Option<&'a CustomSectionDragState>,
}

#[cfg(test)]
#[path = "work_sidebar/tests.rs"]
mod tests;
