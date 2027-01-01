use super::{page, project_name, project_path, saving_catalog};
use crate::app::components::sidebar_divider::with_sidebar_divider;
use crate::app::components::system_settings_common::{icon_btn, settings_divider};
use crate::app::components::workbench_sidebar::{
    project_avatar_row, project_header, project_query, sidebar_note, sidebar_section,
    sidebar_surface,
};
use crate::app::project_order::{self, ProjectList};
use crate::app::workbench_projects::Event;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_settings_shell::SystemTab;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::settings_divider_style;
use desktop_ui_controls::tooltip::project_tooltip;
use iced::widget::{column, container, pane_grid, responsive, row, tooltip};
use iced::{Alignment, Element, Length};

const MIN_SIDEBAR_WIDTH: f32 = 80.0;
const MIN_SETTINGS_WIDTH: f32 = 360.0;

pub(in crate::app) struct Layout {
    panes: pane_grid::State<bool>,
    pub(crate) collapsed: bool,
}

impl Default for Layout {
    fn default() -> Self {
        use pane_grid::{Axis, Configuration, State};
        Self {
            panes: State::with_configuration(Configuration::Split {
                axis: Axis::Vertical,
                ratio: 0.135,
                a: Box::new(Configuration::Pane(false)),
                b: Box::new(Configuration::Pane(true)),
            }),
            collapsed: false,
        }
    }
}

impl Layout {
    pub(crate) fn resize(&mut self, event: pane_grid::ResizeEvent) {
        if event.ratio.is_finite() {
            self.panes.resize(event.split, event.ratio.clamp(0.10, 0.50));
        }
    }
}

pub(super) fn header_control<'a>(app: &'a App) -> Option<Element<'a, Message>> {
    let collapsed = app.task_settings_sidebar.collapsed;
    let (icon, label) = if collapsed {
        (Icon::LayoutSidebarReverse, "展开侧边栏")
    } else {
        (Icon::LayoutSidebar, "收起侧边栏")
    };
    let toggle: Option<Element<'a, Message>> = (!super::on_board(app)).then(|| {
        icon_btn(
            icon,
            I18n::new(app.general_settings.desktop_locale).__(label),
            Some(Message::WorkbenchProjects(Box::new(Event::ToggleTaskSettingsSidebar))),
        )
    });
    if collapsed && let Some(path) = project_path(app) {
        let name = project_name(app, path);
        let name_label =
            container(SingleLineLabel::new(name.to_owned(), 13.0).shrink()).max_width(140);
        let current = project_tooltip(name_label, name, path, tooltip::Position::Bottom);
        return Some(row(toggle).push(current).spacing(6).align_y(Alignment::Center).into());
    }
    toggle
}

pub(super) fn view(app: &App, tab: SystemTab) -> Element<'_, Message> {
    let settings = move || page(app, tab);
    if app.task_settings_sidebar.collapsed {
        return settings();
    }

    responsive(move |size| {
        if size.width < MIN_SETTINGS_WIDTH * 2.0 + 1.0 {
            let sidebar_height = (size.height * 0.30).min(154.0);
            return column![
                container(projects(app, tooltip::Position::Bottom)).height(sidebar_height),
                settings_divider(),
                settings(),
            ]
            .height(Length::Fill)
            .into();
        }

        let grid =
            pane_grid::PaneGrid::new(&app.task_settings_sidebar.panes, |_, is_settings, _| {
                let pane = if *is_settings {
                    container(settings()).style(sidebar_surface).into()
                } else {
                    projects(app, tooltip::Position::Right)
                };
                pane_grid::Content::new(pane)
            })
            .min_size(MIN_SIDEBAR_WIDTH);
        let grid = with_sidebar_divider(grid, |event| {
            Message::WorkbenchProjects(Box::new(Event::ResizeTaskSettingsSidebar(event)))
        });
        container(grid).style(settings_divider_style).into()
    })
    .into()
}

fn projects(app: &App, tooltip_position: tooltip::Position) -> Element<'_, Message> {
    let list = ProjectList::TaskSettings;
    let state = &app.workbench_projects;
    let enabled = !saving_catalog(app);
    let refresh = (enabled && !state.catalog_loading)
        .then_some(Message::WorkbenchProjects(Box::new(Event::RefreshTaskSettings)));
    let header = project_header(app, list, refresh);
    let entries = project_order::ordered_projects(app, list, true);
    let selected = project_path(app);
    let mut rows = column![].spacing(3);
    if entries.is_empty() {
        let label = if state.catalog_loading {
            "正在读取项目…"
        } else if project_query(app, list).is_empty() {
            "暂无项目"
        } else {
            "未找到匹配的项目"
        };
        rows = rows.push(sidebar_note(I18n::new(app.general_settings.desktop_locale).__(label)));
    }
    let catalog = state.catalog();
    for (path, name) in entries {
        let id = catalog.and_then(|catalog| catalog.get(path)).map(|project| project.id.as_str());
        rows = rows.push(project_avatar_row(
            app,
            list,
            name.to_owned(),
            path,
            id,
            selected == Some(path),
            enabled.then(|| Message::TaskSettingsProjectSelected(path.to_owned())),
            tooltip_position,
        ));
    }
    sidebar_section(header, rows)
}
