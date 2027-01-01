use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::{App, Message};
use iced::Length;
use iced::widget::{responsive, row};
mod board;
pub(in crate::app) use board::parked_display;
mod color_menu;
pub(in crate::app) mod comment_scroll;
mod common;
mod control;
mod detail;
mod drag;
mod drop_zone;
pub(in crate::app) use detail::attachments::{file_chip, upload_progress};
pub(in crate::app) use drop_zone::{paste_detail, wrap as attachment_drop_zone};
mod employees;
pub(in crate::app) mod modals;
pub(in crate::app) mod navigation;
mod panel;
mod phases;
mod project;
pub(in crate::app) use project::access::{
    is_open as project_access_open, with_dialog as with_project_access_dialog,
};
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::app) use project::create::with_dialog as with_new_project_dialog;
mod properties;
mod search;
mod style;
pub(in crate::app) mod title_color;
mod work_display;
mod work_filter_advanced;
mod work_filter_bar;
mod work_filter_date;
mod work_filter_picker;
mod work_filter_scope;
mod work_log;
mod work_sidebar;

pub(in crate::app) use board::{detailed_task_visible, detailed_tasks};
pub(in crate::app) use search::{SEARCH_INPUT_ID, with_search_modal};
pub(in crate::app) use work_display::{WORK_TABLE_COLUMNS_SEARCH_ID, WORK_VIEW_NAME_INPUT_ID};
pub(in crate::app) use work_filter_picker::{WORK_FILTER_SEARCH_INPUT_ID, inherited_filter_query};
pub(in crate::app) use work_filter_scope::configured_work_agent;
pub(in crate::app) const WORK_SIDEBAR_SCROLL_ID: &str = "work-task-sidebar";
pub(in crate::app) const LIST_BULK_INPUT_ID: &str = "task-list-bulk-picker-input";

fn agent_choices(
    app: &App,
    i18n: crate::app::i18n::I18n,
    agents: impl IntoIterator<Item = desktop_task_board::creation::AiAgent>,
    selected: &str,
    on_pick: impl Fn(String) -> Message,
) -> Vec<desktop_chat_tools::tool_selector::AgentChoice<Message>> {
    use desktop_chat_tools::tool_selector::{AgentChoice, agent_presentation};

    agents
        .into_iter()
        .filter(|agent| {
            desktop_ui_controls::shiju_cloud_enabled()
                || agent.id != desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE
        })
        .map(|agent| {
            let presentation = app
                .agents_settings
                .entries
                .iter()
                .find(|entry| entry.key == agent.id)
                .map(|entry| {
                    agent_presentation(
                        i18n,
                        entry,
                        true,
                        &app.acp_settings.installed,
                        &app.acp_settings.icons,
                    )
                })
                .unwrap_or_default();
            AgentChoice {
                selected: agent.id == selected,
                on_pick: Some(on_pick(agent.id.clone())),
                key: agent.id,
                label: i18n.__(&agent.label).to_owned(),
                presentation,
            }
        })
        .collect()
}

fn configure_composer_agent(close: Message) -> Message {
    Message::Batch(vec![
        close,
        Message::View(Box::new(crate::app::message::ViewMessage::OpenAgentManagement(None))),
    ])
}

pub fn view(app: &App) -> iced::Element<'_, Message> {
    let page = responsive(move |size| page(app, size.width)).into();
    let page = detail::with_field_modal(app, board::with_list_bulk_modal(app, page));
    crate::app::components::chat_panel::tools::with_tool_detail_dialog(app, page)
}

fn page(app: &App, width: f32) -> iced::Element<'_, Message> {
    let task = app.task_board.task_board_viewing_logs.as_ref();
    let full_detail = task.filter(|_| !app.task_board.work_detail_inline);
    let show_detail = task.is_some() && !app.task_board.task_board_worktree_pixel_office;
    let board_width = (width - navigation::WIDTH).max(0.0);
    let narrow = board_width < 550.0;
    let show_sidebar = app
        .task_board
        .work_sidebar_visible
        .unwrap_or(!narrow || task.is_some() && app.task_board.detail.locate_in_sidebar);
    let input = desktop_task_board::page::PageView {
        viewing_logs: !app.task_board.task_board_create_modal_open
            && show_detail
            && app.task_board.work_log.is_none()
            && app.task_board.task_board_detail_tab == TaskBoardDetailTab::Logs,
        task_board_settings_modal_open: app.task_board.task_board_settings_modal_open,
    };
    desktop_task_board::page::assemble(
        input,
        desktop_task_board::page::PageBuilders {
            navigation: Some(navigation::view(app, show_sidebar)),
            board: Box::new(move || {
                let sidebar = show_sidebar.then(|| work_sidebar::view(app, board_width));
                let content = if app.task_board.task_board_worktree_pixel_office {
                    employees::view(app, show_sidebar)
                } else if let Some(state) = &app.task_board.work_log {
                    work_log::view(app, state)
                } else if let Some(task) = full_detail {
                    detail::view(app, task)
                } else if let Some(project) = app.task_board.work_project.as_ref()
                    && let Some(path) = app.board_project().as_deref()
                {
                    project::view(app, path, project.tab, show_sidebar)
                } else {
                    work_display::view(app, narrow, show_sidebar)
                };
                row(sidebar.into_iter().chain([content]))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }),
            drag: Box::new(|| drag::build_drag_preview_layer(app)),
            detail: Box::new(move || detail::execution_sessions::view(app, width)),
            settings: Box::new(|| modals::build_task_settings_modal(app)),
            context_closed: Message::TaskBoard(Box::new(TaskBoardMessage::ContextMenuClosed)),
            close_logs: Message::TaskBoard(Box::new(if show_detail {
                TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Basic)
            } else {
                TaskBoardMessage::CloseTaskLogs
            })),
            close_settings: Message::TaskBoard(Box::new(TaskBoardMessage::CloseSettingsModal)),
        },
    )
}

pub(in crate::app) fn with_work_log_modal<'a>(
    app: &'a App,
    base: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    if app.task_board_active()
        && !app.navigation_panels.show_system_settings
        && !app.task_board.task_board_create_modal_open
        && !app.task_board.task_board_settings_modal_open
        && app.task_board.work_search.is_none()
        && let Some(state) = app.task_board.work_log.as_ref()
    {
        if let Some(deletion) = &state.deletion {
            use desktop_task_board::work_log::Event;
            return work_log::delete::modal(
                crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                deletion,
                TaskBoardMessage::WorkLog(Event::CancelDelete).into(),
                TaskBoardMessage::WorkLog(Event::ConfirmDelete).into(),
                base,
            );
        }
        if let Some(editor) = &state.editor {
            return work_log::editor::modal(app, editor, base);
        }
    }
    base
}

pub(in crate::app) fn with_create_modal<'a>(
    app: &'a App,
    base: iced::Element<'a, Message>,
) -> iced::Element<'a, Message> {
    if !app.task_board_active()
        || app.navigation_panels.show_system_settings
        || !app.task_board.task_board_create_modal_open
        || app.task_board.task_board_settings_modal_open
    {
        return base;
    }

    use desktop_task_board::creation::Event;
    use desktop_task_board::detail::{PromptContextMenuEvent, PromptEditorEvent};

    let create = &app.task_board.create;
    let close = if app.task_board.form_prompt.context_menu.menu.open {
        TaskBoardMessage::FormPrompt(PromptEditorEvent::ContextMenu(PromptContextMenuEvent::Close))
    } else if app.task_board.form_prompt.toolbar_menu.is_some() {
        TaskBoardMessage::FormPrompt(PromptEditorEvent::SetMenu(None))
    } else if create.editor.is_some() {
        TaskBoardMessage::Creation(Event::EditField(None))
    } else {
        TaskBoardMessage::CreateTaskCancelled
    };
    let modal = desktop_ui_controls::system_settings_common::settings_modal_overlay_with_escape(
        base,
        close.into(),
        panel::build_create_panel(app),
    );
    let modal = crate::app::components::system_settings::task_settings::releases::overlay(app, modal);
    if crate::app::views::workflow_manager::creation_handoff_path(app).is_some() {
        crate::app::views::workflow_manager::settings_overlay(app, modal)
    } else {
        modal
    }
}
