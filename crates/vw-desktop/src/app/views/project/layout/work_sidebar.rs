#[cfg(test)]
use super::super::components::build_session_menu;
use super::super::components::running_draft_sessions;
#[cfg(test)]
use crate::app::message::ProjectMessage;
use crate::app::{App, Message};
pub(crate) use desktop_workspace::views::project::layout::work_sidebar as domain;
pub(crate) use domain::WorkSidebarModel;
#[cfg(test)]
pub(super) use domain::compare_sessions;
use iced::{Element, Point};
fn map(event: domain::events::Message) -> Message {
    use domain::events as e;
    match event {
        e::Message::Batch(events) => Message::Batch(events.into_iter().map(map).collect()),
        e::Message::Session(event) => super::super::components::sessions_panel::map(event),
        e::Message::Project(event) => Message::Project(Box::new(match event {
            e::ProjectMessage::CurrentProjectMenuToggled(v0) => {
                crate::app::message::ProjectMessage::CurrentProjectMenuToggled(v0)
            }
            e::ProjectMessage::OpenProjectSessionPressed(v0, v1) => {
                crate::app::message::ProjectMessage::OpenProjectSessionPressed(v0, v1)
            }
            e::ProjectMessage::ProjectEditOpened(v0) => {
                crate::app::message::ProjectMessage::ProjectEditOpened(v0)
            }
            e::ProjectMessage::ProjectLoadSessions(v0) => {
                crate::app::message::ProjectMessage::ProjectLoadSessions(v0)
            }
            e::ProjectMessage::ProjectToolsMenuClosed => {
                crate::app::message::ProjectMessage::ProjectToolsMenuClosed
            }
            e::ProjectMessage::ProjectToolsMenuToggled(v0) => {
                crate::app::message::ProjectMessage::ProjectToolsMenuToggled(v0)
            }
            e::ProjectMessage::RecentHovered(v0) => {
                crate::app::message::ProjectMessage::RecentHovered(v0)
            }
            e::ProjectMessage::RecentRemovePressed(v0) => {
                crate::app::message::ProjectMessage::RecentRemovePressed(v0)
            }
            e::ProjectMessage::RecentRevealPressed(v0) => {
                crate::app::message::ProjectMessage::RecentRevealPressed(v0)
            }
            e::ProjectMessage::SessionMenuClose => {
                crate::app::message::ProjectMessage::SessionMenuClose
            }
            e::ProjectMessage::SessionRightClicked(v0, v1, v2) => {
                crate::app::message::ProjectMessage::SessionRightClicked(v0, v1, v2)
            }
            e::ProjectMessage::SwitchWorkSpacePressed(v0) => {
                crate::app::message::ProjectMessage::SwitchWorkSpacePressed(v0)
            }
        })),
        e::Message::View(event) => Message::View(Box::new(match event {
            e::ViewMessage::OpenApps => crate::app::message::ViewMessage::OpenApps,
            e::ViewMessage::OpenKnowledge => crate::app::message::ViewMessage::OpenKnowledge,
            e::ViewMessage::OpenCron => crate::app::message::ViewMessage::OpenCron,
            e::ViewMessage::OpenProjects => crate::app::message::ViewMessage::OpenProjects,
            e::ViewMessage::OpenAgentManagement => {
                crate::app::message::ViewMessage::OpenAgentManagement(None)
            }
            e::ViewMessage::OpenWorkflowTool => crate::app::message::ViewMessage::OpenWorkflowTool,
            e::ViewMessage::ProjectFileNewProject => {
                crate::app::message::ViewMessage::ProjectFileNewProject
            }
            e::ViewMessage::ProjectFileNewSession => {
                crate::app::message::ViewMessage::ProjectFileNewSession
            }
            e::ViewMessage::ToggleWebLinksMenu => {
                crate::app::message::ViewMessage::ToggleWebLinksMenu
            }
            e::ViewMessage::WorkProjectHome => crate::app::message::ViewMessage::WorkProjectHome,
            e::ViewMessage::WorkSidebarFilterClosed => {
                crate::app::message::ViewMessage::WorkSidebarFilterClosed
            }
            e::ViewMessage::WorkSidebarFilterReset => {
                crate::app::message::ViewMessage::WorkSidebarFilterReset
            }
            e::ViewMessage::WorkSidebarFilterScopeSelected(v0) => {
                crate::app::message::ViewMessage::WorkSidebarFilterScopeSelected(v0)
            }
            e::ViewMessage::WorkSidebarFilterStatusSelected(v0) => {
                crate::app::message::ViewMessage::WorkSidebarFilterStatusSelected(v0)
            }
            e::ViewMessage::WorkSidebarFilterTimeSelected(v0) => {
                crate::app::message::ViewMessage::WorkSidebarFilterTimeSelected(v0)
            }
            e::ViewMessage::WorkSidebarFilterToggled => {
                crate::app::message::ViewMessage::WorkSidebarFilterToggled
            }
            e::ViewMessage::WorkSidebarLoadMorePressed => {
                crate::app::message::ViewMessage::WorkSidebarLoadMorePressed
            }
            e::ViewMessage::WorkSidebarMoreClosed => {
                crate::app::message::ViewMessage::WorkSidebarMoreClosed
            }
            e::ViewMessage::WorkSidebarMoreOpened => {
                crate::app::message::ViewMessage::WorkSidebarMoreOpened
            }
            e::ViewMessage::WorkSidebarProjectNavHovered(v0) => {
                crate::app::message::ViewMessage::WorkSidebarProjectNavHovered(v0)
            }
            e::ViewMessage::WorkSidebarSpaceTasksLoadMorePressed(v0) => {
                crate::app::message::ViewMessage::WorkSidebarSpaceTasksLoadMorePressed(v0)
            }
            e::ViewMessage::WorkSidebarTabSelected(v0) => {
                crate::app::message::ViewMessage::WorkSidebarTabSelected(v0)
            }
            e::ViewMessage::WorkSidebarToggled => {
                crate::app::message::ViewMessage::WorkSidebarToggled
            }
            e::ViewMessage::WorkSpaceToggled(v0) => {
                crate::app::message::ViewMessage::WorkSpaceToggled(v0)
            }
            e::ViewMessage::WorkTaskGroupToggled(v0) => {
                crate::app::message::ViewMessage::WorkTaskGroupToggled(v0)
            }
            e::ViewMessage::WorkSpaceTaskGroupToggled(v0, v1) => {
                crate::app::message::ViewMessage::WorkSpaceTaskGroupToggled(v0, v1)
            }
            e::ViewMessage::WorkCustomSectionToggled(v0) => {
                crate::app::message::ViewMessage::WorkCustomSectionToggled(v0)
            }
            e::ViewMessage::WorkSpaceSectionToggled(v0) => {
                crate::app::message::ViewMessage::WorkSpaceSectionToggled(v0)
            }
            e::ViewMessage::WorkSpaceInnerCustomSectionToggled(v0, v1) => {
                crate::app::message::ViewMessage::WorkSpaceInnerCustomSectionToggled(v0, v1)
            }
            e::ViewMessage::CustomSectionMenuToggled(v0) => {
                crate::app::message::ViewMessage::CustomSectionMenuToggled(v0)
            }
            e::ViewMessage::CustomSectionMenuClosed => {
                crate::app::message::ViewMessage::CustomSectionMenuClosed
            }
            e::ViewMessage::OpenCreateCustomSectionModal => {
                crate::app::message::ViewMessage::OpenCreateCustomSectionModal(None)
            }
            e::ViewMessage::OpenRenameCustomSectionModal(v0) => {
                crate::app::message::ViewMessage::OpenRenameCustomSectionModal(v0)
            }
            e::ViewMessage::DeleteCustomSection(v0) => {
                crate::app::message::ViewMessage::DeleteCustomSection(v0)
            }
            e::ViewMessage::SetCustomSectionSortMode(id, mode) => {
                crate::app::message::ViewMessage::SetCustomSectionSortMode(id, mode)
            }
            e::ViewMessage::MarkCustomSectionAllRead { section_id, project_path } => {
                crate::app::message::ViewMessage::MarkCustomSectionAllRead {
                    section_id,
                    project_path,
                }
            }
            e::ViewMessage::ArchiveCustomSectionChats { section_id, project_path } => {
                crate::app::message::ViewMessage::ArchiveCustomSectionChats {
                    section_id,
                    project_path,
                }
            }
            e::ViewMessage::CreateNewChatInSection { placement, project_path } => {
                crate::app::message::ViewMessage::CreateNewChatInSection { placement, project_path }
            }
            e::ViewMessage::CustomSectionDrag { scope, section_id, kind, visible, event } => {
                crate::app::message::ViewMessage::CustomSectionDrag {
                    scope,
                    section_id,
                    kind,
                    visible,
                    event,
                }
            }
            e::ViewMessage::CreateCustomSectionForProject(path) => {
                crate::app::message::ViewMessage::OpenCreateCustomSectionModal(Some(
                    crate::app::state::CustomSectionTarget::Project { path },
                ))
            }
            e::ViewMessage::AssignProjectCustomSection(path, section_id) => {
                crate::app::message::ViewMessage::AssignProjectCustomSection { path, section_id }
            }
        })),
        #[cfg(not(target_arch = "wasm32"))]
        e::Message::SkillHub(event) => Message::SkillHub(Box::new(match event {
            e::SkillHubMessage::Open => crate::app::message::SkillHubMessage::Open,
            e::SkillHubMessage::OpenShijuSkills => {
                crate::app::message::SkillHubMessage::OpenShijuSkills
            }
            e::SkillHubMessage::SelectSection(v0) => {
                crate::app::message::SkillHubMessage::SelectSection(match v0 {
                    e::ExpertHubSection::Experts => {
                        crate::app::skill_hub::ExpertHubSection::Experts
                    }
                    e::ExpertHubSection::Knowledge => {
                        crate::app::skill_hub::ExpertHubSection::Knowledge
                    }
                })
            }
        })),
        #[cfg(not(target_arch = "wasm32"))]
        e::Message::ShijuApps(event) => Message::ShijuApps(Box::new(match event {
            e::ShijuAppsMessage::Open => crate::app::message::ShijuAppsMessage::Open,
        })),
        #[cfg(not(target_arch = "wasm32"))]
        e::Message::DigitalEmployees => {
            Message::DigitalEmployees(Box::new(crate::app::digital_employees::Event::Open))
        }
        e::Message::Search(event) => Message::Search(match event {
            e::SearchMessage::Open => crate::app::message::SearchMessage::Open,
        }),
        e::Message::TaskBoard(event) => Message::TaskBoard(Box::new(match event {
            e::TaskBoardMessage::ToggleBoard => crate::app::message::TaskBoardMessage::OpenBoardTab,
        })),
    }
}
pub(super) fn cached_model(app: &App) -> std::sync::Arc<WorkSidebarModel> {
    let mut cache = app.session_ui_projection.sidebar.borrow_mut();
    cache.get_or_insert_with(|| std::sync::Arc::new(model(app))).clone()
}
pub(super) fn model(app: &App) -> WorkSidebarModel {
    let drafts = running_draft_sessions(app).collect::<Vec<_>>();
    let activity = |id: &str| {
        let runtime = app.session_state.session_runtime_states.get(id);
        (
            runtime.is_some_and(|r| r.request_lifecycle.is_requesting),
            runtime.is_some_and(|r| !r.request_lifecycle.queue.is_empty()),
            super::super::components::session_row::status_for_session(app, id),
        )
    };
    domain::model(&domain::ModelInput {
        project_order: app.project_order.order(),
        recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits,
        project_path: &app.navigation_tabs.project_path,
        project_sessions: &app.workspace_state.project_sessions,
        work_expanded_spaces: &app.navigation_workspace.work_expanded_spaces,
        work_sidebar_space_task_visible: &app.navigation_sidebar.work_sidebar_space_task_visible,
        work_task_collapsed_groups: &app.navigation_sidebar.work_task_collapsed_groups,
        work_space_collapsed_groups: &app.navigation_sidebar.work_space_collapsed_groups,
        custom_sections: &app.navigation_sidebar.custom_sections,
        hovered_recent_project: &app.workspace_state.hovered_recent_project,
        project_tools_menu_path: &app.workspace_state.project_tools_menu_path,
        work_sidebar_filter_scope: app.navigation_sidebar.work_sidebar_filter_scope,
        work_sidebar_filter_status: app.navigation_sidebar.work_sidebar_filter_status,
        work_sidebar_filter_time: app.navigation_sidebar.work_sidebar_filter_time,
        work_sidebar_visible_tasks: app.navigation_sidebar.work_sidebar_visible_tasks,
        work_sidebar_visible_spaces: app.navigation_sidebar.work_sidebar_visible_spaces,
        pinned: &app.session_ui_projection.pinned,
        drafts: &drafts,
        activity: &activity,
    })
}
fn input(app: &App) -> domain::ViewInput<'_> {
    use crate::app::Screen;
    use domain::NavigationPage;

    let navigation_page = match app.navigation_tabs.screen {
        Screen::Home => Some(NavigationPage::Home),
        Screen::Project
            if app.navigation_tabs.project_path.is_some()
                && app.session_state.active_session_id.is_none() =>
        {
            Some(NavigationPage::Home)
        }
        Screen::Projects => Some(NavigationPage::Projects),
        Screen::Cron => Some(NavigationPage::Cron),
        Screen::AgentManagement(_) => Some(NavigationPage::Agents),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::DigitalEmployees => Some(NavigationPage::DigitalEmployees),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuApps => Some(NavigationPage::ShijuApps),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ShijuSkills => Some(NavigationPage::ShijuSkills),
        #[cfg(not(target_arch = "wasm32"))]
        Screen::ExpertHub => Some(match app.expert_hub.section {
            crate::app::skill_hub::ExpertHubSection::Knowledge => NavigationPage::Knowledge,
            _ => NavigationPage::ExpertHub,
        }),
        _ => None,
    };
    domain::ViewInput {
        navigation_page,
        recent_projects: &app.workspace_state.recent_projects,
        recent_projects_edits: &app.workspace_state.recent_projects_edits,
        project_sessions_loading: &app.workspace_state.project_sessions_loading,
        desktop_locale: app.general_settings.desktop_locale,
        work_sidebar_collapsed: app.navigation_sidebar.work_sidebar_collapsed,
        work_sidebar_more_open: app.navigation_sidebar.work_sidebar_more_open,
        work_sidebar_filter_open: app.navigation_sidebar.work_sidebar_filter_open,
        work_sidebar_project_nav_hovered: app.navigation_sidebar.work_sidebar_project_nav_hovered,
        work_sidebar_filter_scope: app.navigation_sidebar.work_sidebar_filter_scope,
        work_sidebar_filter_status: app.navigation_sidebar.work_sidebar_filter_status,
        work_sidebar_filter_time: app.navigation_sidebar.work_sidebar_filter_time,
        work_sidebar_tab: app.navigation_sidebar.work_sidebar_tab,
        work_sidebar_width: app.layout_drag.work_sidebar_width,
        new_session_creating: app.workspace_state.new_session_creating,
        custom_sections: &app.navigation_sidebar.custom_sections,
        custom_section_menu: app.navigation_sidebar.custom_section_menu.as_ref(),
        custom_section_drag: app.navigation_sidebar.custom_section_drag.as_ref(),
    }
}
pub(super) fn view(app: &App) -> Element<'_, Message> {
    let model = cached_model(app);
    let sidebar_theme = super::sidebar::wechat_sidebar_theme(app);
    let wechat = sidebar_theme.is_some();
    let sidebar_tokens = sidebar_theme.as_ref().map(|theme| {
        let mut tokens = desktop_ui_controls::glass::resolve_glass_tokens(
            theme,
            None,
            app.appearance.glass_tokens.quality_mode,
            false,
            false,
        );
        tokens.sidebar_bg = iced::color!(0x393939);
        tokens.sidebar_active_pill = iced::color!(0x505050);
        tokens.sidebar_hover_pill = iced::color!(0x444444);
        tokens.sidebar_fade_px = 0.0;
        tokens.text_subtle = iced::color!(0xb3b3b3);
        tokens
    });
    let card = app.navigation_tabs.project_path.as_deref().map(|path| {
        let title = domain::project_label(
            &app.workspace_state.recent_projects,
            &app.workspace_state.recent_projects_edits,
            path,
        );
        let header = super::super::components::sessions_panel::workspace_project_header(
            app,
            title,
            path,
            crate::app::message::ProjectMessage::CurrentProjectMenuToggled(path.to_owned()),
            app.navigation_mode.work_current_project_menu.as_deref() == Some(path),
            app.workspace_state.project_sessions_loading.contains(path),
        );
        iced::widget::container(header).padding([6, 10]).into()
    });
    use desktop_chat_view::message_view::thread_card;
    let states = thread_card::sidebar_states(&app.chat_view.chat_render_cache);
    let render = |task: &domain::WorkTaskItem| {
        let thread_icon = task
            .thread_parent
            .as_deref()
            .filter(|parent| Some(*parent) == app.session_state.active_session_id.as_deref())
            .and_then(|_| states.get(task.id.as_str()))
            .map(|(_, state)| thread_card::sidebar_icon(state, &app.theme()));
        let mut row = super::super::components::session_row::row_input(
            app,
            &task.id,
            task.details.title(),
            task.details.updated,
        );
        row.pinned = app
            .session_ui_projection
            .pinned
            .contains(&(task.details.project_id().to_owned(), task.id.clone()));
        let menu_anchor = (app.workspace_state.session_menu_id.as_ref() == Some(&task.id))
            .then(|| app.workspace_state.session_menu_anchor.unwrap_or(Point::ORIGIN));
        let project_icon = task
            .project_icon_path
            .as_deref()
            .or_else(|| wechat.then_some(task.project_path.as_str()))
            .filter(|_| thread_icon.is_none())
            .map(|path| {
                crate::app::components::system_settings_projects::project_avatar_for_path(
                    app,
                    &task.details.project,
                    path,
                    if wechat { 38.0 } else { 14.0 },
                )
            });
        domain::TaskPresentation { wechat, row, thread_icon, project_icon, menu_anchor }
    };
    let space_icon = |space: &domain::WorkSpaceItem| {
        crate::app::components::system_settings_projects::project_avatar_for_path(
            app,
            &space.label,
            space.path(),
            20.0,
        )
    };
    let sidebar = domain::view_with_glass(
        &input(app),
        &model,
        card,
        &render,
        &space_icon,
        domain::SidebarGlassOptions {
            glass_tokens: Some(sidebar_tokens.as_ref().unwrap_or(&app.appearance.glass_tokens)),
            sidebar_bg: if wechat { None } else { app.appearance.sidebar_bg_handle.clone() },
        },
        map,
    );
    if wechat {
        iced::widget::themer(sidebar_theme, sidebar).into()
    } else {
        sidebar
    }
}
#[cfg(test)]
pub(super) fn refresh_all_message(app: &App) -> Message {
    map(domain::refresh_all_message(&input(app)))
}
#[cfg(test)]
pub(super) fn project_navigation_message() -> Message {
    map(domain::project_navigation_message())
}
#[cfg(test)]
pub(super) fn project_create_message() -> Message {
    map(domain::project_create_message())
}
#[cfg(test)]
pub(super) fn refresh_all_control(app: &App) -> Element<'static, Message> {
    domain::refresh_all_control(&input(app)).map(map)
}
#[cfg(test)]
pub(super) fn task_pool_control(app: &App) -> Element<'static, Message> {
    domain::task_pool_control(&input(app)).map(map)
}
#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(super) fn expert_hub_button(i18n: crate::app::i18n::I18n) -> Element<'static, Message> {
    domain::expert_hub_button(i18n, false).map(map)
}
#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(super) fn shiju_apps_button(i18n: crate::app::i18n::I18n) -> Element<'static, Message> {
    domain::shiju_apps_button(i18n, false).map(map)
}
#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(super) fn shiju_skills_button(i18n: crate::app::i18n::I18n) -> Element<'static, Message> {
    domain::shiju_skills_button(i18n, false).map(map)
}
#[cfg(test)]
pub(super) fn task_session_context_menu(
    app: &App,
    id: String,
    content: Element<'static, Message>,
) -> Element<'static, Message> {
    let menu = (app.workspace_state.session_menu_id.as_ref() == Some(&id)).then(|| {
        (
            build_session_menu(
                crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                id.clone(),
            ),
            app.workspace_state.session_menu_anchor.unwrap_or(Point::ORIGIN),
        )
    });
    domain::session_context_menu(
        content,
        move |position| {
            Message::Project(Box::new(ProjectMessage::SessionRightClicked(
                id.clone(),
                position.x,
                position.y,
            )))
        },
        menu,
        Message::Project(Box::new(ProjectMessage::SessionMenuClose)),
    )
}
