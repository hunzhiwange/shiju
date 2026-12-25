use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{
    Space, Stack, button, column, container, mouse_area, row, scrollable, svg, text,
};
use iced::{Background, Border, Element, Length, Point, Shadow, Theme, Vector};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::overlays::{BelowOverlay, PointBelowOverlay, SideOverlay};
use desktop_ui_controls::right_click_area::RightClickArea;
use super::super::components::session_row::{SessionRowDetails, SessionRowStatus as WorkTaskStatus};
use super::super::components::sessions_panel::{
    self, SessionMenuProjectTarget, SessionMenuSpec, build_session_menu_with_spec,
};
use super::styles::work_surface_style;
pub mod presentation;
pub mod events;
use events::*;
use presentation::*;
mod rail;
pub const WORK_SIDEBAR_SCROLLBAR_WIDTH: u32 = 4;
pub const WORK_SIDEBAR_SCROLLBAR_GUTTER: f32 = 8.0;
const WORK_SIDEBAR_BORDER_OVERLAP: f32 = 1.0;
const WORK_NAVIGATION_ICON_COLUMN_WIDTH: f32 = 22.0;
const WORK_HEADER_ICON_SIZE: f32 = 16.0;
const WORK_HEADER_CONTROL_SIZE: f32 = 32.0;
const WORK_FILTER_CONTROL_SIZE: f32 = 30.0;
const MILLIS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;

mod model;
pub use model::{WorkTaskItem, WorkTaskGroup, SpaceGroupKey, WorkSpaceGroup, WorkSpaceItem, WorkSidebarModel, ModelInput, model, compare_sessions, project_label, navigation_specs, more_menu_item_specs, header_icon_specs};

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
    navigation_button(i18n, label, icon, Message::SkillHub(SkillHubMessage::Open), trailing, selected)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_apps_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[3];
    navigation_button(i18n, label, icon, Message::ShijuApps(ShijuAppsMessage::Open), trailing, selected)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn shiju_skills_button(i18n: desktop_i18n::I18n, selected: bool) -> Element<'static, Message> {
    let (label, icon, trailing) = navigation_specs()[4];
    navigation_button(
        i18n,
        label,
        icon,
        Message::SkillHub(SkillHubMessage::OpenShijuSkills),
        trailing,
        selected,
    )
}

mod controls;
use controls::*;
pub use controls::sidebar_style;

mod filters;
use filters::*;
pub use filters::{refresh_all_message, refresh_all_control, task_pool_control};

mod navigation;
use navigation::*;

pub struct TaskPresentation {
    pub row: super::super::components::session_row::Input,
    pub thread_icon: Option<Element<'static, sessions_panel::Message>>,
    pub project_icon: Option<Element<'static, sessions_panel::Message>>,
    pub menu_anchor: Option<Point>,
}

fn muted_project_icon(
    icon: Element<'static, sessions_panel::Message>,
) -> Element<'static, sessions_panel::Message> {
    let tint = container(Space::new()).width(Length::Fill).height(Length::Fill).style(
        |theme: &Theme| container::Style {
            background: work_surface_style(theme).background.map(|bg| bg.scale_alpha(0.5)),
            border: Border { radius: 5.0.into(), ..Default::default() },
            ..Default::default()
        },
    );
    Stack::new().push(icon).push(tint).into()
}

fn task_button(
    app: &ViewInput<'_>,
    task: &WorkTaskItem,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
) -> Element<'static, Message> {
    let presentation = render(task);
    let open = task.message.clone();
    let content = super::super::components::session_row::session_row_with_project_icon(
        &presentation.row, &task.id, &task.details, task.status, sessions_panel::Message::Open,
        presentation.thread_icon.or_else(|| presentation.project_icon.map(muted_project_icon)),
    ).map(move |event| match event {
        sessions_panel::Message::Open => open.clone(),
        event => Message::Session(event),
    });
    if task.details.pending { return content; }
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
                    projects,
                    custom_sections: &app.custom_sections.sections,
                    current_section_id: app.custom_sections.section_id_for_session(&task.id),
                },
            )
            .map(Message::Session),
            anchor,
        )
    });
    session_context_menu(content, move |position| Message::Project(ProjectMessage::SessionRightClicked(id.clone(), position.x, position.y)), menu, Message::Project(ProjectMessage::SessionMenuClose))
}

pub fn session_context_menu<'a, M: Clone + 'static>(
    content: Element<'a, M>, right_click: impl Fn(Point) -> M + 'a,
    menu: Option<(Element<'a, M>, Point)>, close: M,
) -> Element<'a, M> {
    let content: Element<'a, M> = RightClickArea::new(content, Box::new(right_click)).into();
    if let Some((menu, anchor)) = menu {
        PointBelowOverlay::new(content, menu)
            .show(true)
            .anchor(anchor)
            .within_window()
            .capture_keyboard()
            .on_close(close)
            .into()
    } else { content }
}

mod lists;
use lists::*;
pub use lists::{project_navigation_message, project_create_message};

fn sidebar_tab_style(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |theme, status| {
        let palette = theme.extended_palette();
        let background = if selected {
            Some(palette.background.strong.color.scale_alpha(0.72))
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(palette.background.strong.color.scale_alpha(0.42))
        } else {
            None
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: if selected {
                theme.palette().text
            } else {
                theme.palette().text.scale_alpha(0.62)
            },
            border: Border { radius: 8.0.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

fn sidebar_tab(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    count: usize,
    tab: WorkSidebarTab,
    selected: bool,
) -> Element<'static, Message> {
    button(
        row![text(i18n.__(label)).size(13), text(format!("({count})")).size(11)]
            .spacing(5)
            .align_y(iced::Alignment::Center),
    )
    .on_press(Message::View(ViewMessage::WorkSidebarTabSelected(tab)))
    .padding([7, 10])
    .width(Length::Fill)
    .style(sidebar_tab_style(selected))
    .into()
}

fn tabs(
    i18n: desktop_i18n::I18n,
    model: &WorkSidebarModel,
    selected: WorkSidebarTab,
) -> Element<'static, Message> {
    row![
        sidebar_tab(
            i18n,
            i18n.__("任务"),
            model.task_total,
            WorkSidebarTab::Tasks,
            selected == WorkSidebarTab::Tasks,
        ),
        sidebar_tab(
            i18n,
            i18n.__("空间"),
            model.space_total,
            WorkSidebarTab::Spaces,
            selected == WorkSidebarTab::Spaces,
        ),
        header_icon_button_sized(
            i18n,
            header_icon(Icon::Plus),
            i18n.__("新建分区"),
            Message::View(ViewMessage::OpenCreateCustomSectionModal),
            false,
            WORK_HEADER_CONTROL_SIZE,
        ),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill)
    .into()
}

pub fn view<'a, M: Clone + 'static>(
    app: &ViewInput<'_>,
    model: &WorkSidebarModel,
    current_project: Option<Element<'a, M>>,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    space_icon: &dyn Fn(&WorkSpaceItem) -> Element<'static, Message>,
    map: fn(Message) -> M,
) -> Element<'a, M> {
    let active_list = match app.work_sidebar_tab {
        WorkSidebarTab::Tasks => tasks_section(app, model, render),
        WorkSidebarTab::Spaces => spaces_section(app, model, render, space_icon),
    };
    let scroll = scrollable(
        container(active_list.map(map))
            .width(Length::Fill)
            .padding(iced::Padding::default().right(WORK_SIDEBAR_SCROLLBAR_GUTTER)),
    )
    .direction(Direction::Vertical(
        Scrollbar::new()
            .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH),
    ))
    .width(Length::Fill)
    .height(Length::Fill);

    let mut navigation = column![].spacing(9);
    if !app.work_sidebar_collapsed {
        navigation = navigation.push(expanded_header(app).map(map));
    }
    if let Some(card) = current_project {
        navigation = navigation.push(card);
    }
    let primary_navigation = if app.work_sidebar_collapsed {
        new_task_button(app)
    } else {
        navigation_section(app)
    };
    let sidebar = container(
        column![
            navigation.push(primary_navigation.map(map)),
            tabs(desktop_i18n::I18n::new(app.desktop_locale), model, app.work_sidebar_tab).map(map),
            scroll,
        ]
        .spacing(9)
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(app.work_sidebar_width))
    .height(Length::Fill)
    .padding([10, 10])
    .style(sidebar_style);

    let (rail, spacing) = if app.work_sidebar_collapsed {
        (rail::view(app).map(map), -WORK_SIDEBAR_BORDER_OVERLAP)
    } else {
        (Space::new().into(), 0.0)
    };
    row![rail, sidebar].spacing(spacing).into()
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
