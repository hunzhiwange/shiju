use crate::app::{App, Message};
use crate::app::message::TaskBoardMessage;
use desktop_task_board::board::{BoardView, BoardSlots, DisplayView};
use std::rc::Rc;
impl From<TaskBoardMessage> for Message { fn from(message: TaskBoardMessage) -> Self { Self::TaskBoard(message) } }
fn view(app: &App) -> BoardView<'_, Message> {
    BoardView {
        task_visible: Some(Rc::new(move |task| app.task_board.work_task_visible(
            app.navigation_tabs.project_path.as_deref().unwrap_or(""),
            task,
            super::configured_work_agent(app, task),
        ))),
        task_board_settings: &app.task_board.task_board_settings,
        task_labels: &app.task_board.task_labels,
        task_releases: &app.task_board.task_releases,
        task_modules: &app.task_board.task_modules,
        task_board_tasks: &app.task_board.task_board_tasks,
        task_board_selected_tasks: &app.task_board.task_board_selected_tasks,
        task_board_bulk_active_status: app.task_board.task_board_bulk_active_status,
        task_board_bulk_priority_input: &app.task_board.task_board_bulk_priority_input,
        task_board_bulk_acp_agent: &app.task_board.task_board_bulk_acp_agent,
        task_board_bulk_reasoning_effort: app.task_board.task_board_bulk_reasoning_effort,
        task_board_dragging: &app.task_board.task_board_dragging,
        cursor_position: app.cursor_position,
        task_board_context_menu: &app.task_board.task_board_context_menu,
        task_board_column_has_vertical_scrollbar: &app.task_board.task_board_column_has_vertical_scrollbar,
        desktop_locale: app.general_settings.desktop_locale,
        slots: BoardSlots {
            model: Rc::new(move || super::panel::build_bulk_model_selector(app)),
            agent: Rc::new(move || super::panel::build_bulk_agent_selector(app)),
            executor: Rc::new(move || super::panel::build_bulk_executor_selector(app)),
            reasoning_effort: Rc::new(move || super::panel::build_bulk_reasoning_effort_selector(app)),
            bulk_catalog: Rc::new(move |status| bulk_catalog(app, status)),
            context_menu: Rc::new(move |task| super::modals::build_context_menu(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), task)),
        },
    }
}
pub fn build_work_display(app: &App) -> iced::Element<'_, Message> {
    let board = &app.task_board;
    if board.task_board_loading && board.task_board_tasks.is_empty() {
        let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
        return iced::widget::container(iced::widget::text(i18n.__("正在加载任务…")).size(13))
            .center_x(iced::Length::Fill)
            .padding(24)
            .into();
    }
    let options = board.work_display_options();
    desktop_task_board::board::build_work_display(&view(app), DisplayView {
        mode: board.work_display_mode(),
        options,
        collapsed: &board.collapsed_work_groups,
        agent_labels: app.agents_settings.entries.iter()
            .map(|entry| (entry.key.as_str(), entry.label.as_str()))
            .collect(),
        allow_legacy_reorder: options.sort == Default::default() && !options.ascending,
    })
}

#[cfg(test)]
fn build_kanban_board(app: &App) -> iced::Element<'_, Message> {
    build_work_display(app)
}

#[cfg(test)]
#[path = "board_adapter_tests.rs"]
mod board_adapter_tests;

fn bulk_catalog(app: &App, status: desktop_task_model::TaskStatus) -> iced::Element<'_, Message> {
    use crate::app::components::system_settings_common::*;
    use crate::app::i18n::I18n;
    use iced::{Alignment, Element};
    use iced::widget::{button, column, row, text};
    use super::detail::property_rows as ui;
    use desktop_task_board::{bulk::CatalogField, work_views::TaskFlag};
    use desktop_task_model::TaskVersionField;
    use vw_api_agent_scheduler::AgentSchedulerTaskLabelDto;

    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let path = app.navigation_tabs.project_path.as_deref().unwrap_or_default();
    let selected = board.task_board_tasks.iter()
        .filter(|task| task.status == status
            && board.task_board_selected_tasks.contains(&task.id)
            && board.work_task_visible(path, task, super::configured_work_agent(app, task)))
        .collect::<Vec<_>>();
    let flag_enabled = !selected.is_empty() && board.bulk_catalog_pending.is_none();
    let mut controls = row(TaskFlag::ALL.into_iter().map(|flag| {
        let common = desktop_task_board::detail::subtasks::shared(&selected, |task| flag.value(task));
        ui::task_flag_select(i18n, flag, common, flag_enabled, move |value| {
            TaskBoardMessage::SetBulkTaskFlag { status, flag, value }.into()
        }).width(100).into()
    })).spacing(6).align_y(Alignment::Center);
    let selected = selected.into_iter().filter(|task| !task.archived).collect::<Vec<_>>();
    if selected.is_empty() {
        return controls.wrap().into();
    }
    for field in [
        CatalogField::Labels,
        CatalogField::Versions(TaskVersionField::Affected),
        CatalogField::Versions(TaskVersionField::Release),
        CatalogField::Modules,
    ] {
        let open = board.bulk_catalog_open == Some(field);
        let (label, prompt, definitions): (_, _, Vec<&AgentSchedulerTaskLabelDto>) = match field {
            CatalogField::Labels => ("标签", "添加或移除标签…", board.task_labels.iter().collect()),
            CatalogField::Versions(version) => (
                version.label(),
                if version == TaskVersionField::Affected { "添加或移除影响版本…" } else { "添加或移除发布版本…" },
                board.task_releases.iter().filter(|release| release.status == board.bulk_release_status)
                    .map(|release| &release.definition).collect()),
            CatalogField::Modules => ("模块", "添加或移除模块…",
                board.task_modules.iter().map(|module| &module.definition).collect()),
        };
        let enabled = board.bulk_catalog_pending.is_none();
        let toggle = TaskBoardMessage::ShowBulkCatalog((!open).then_some(field));
        let trigger: Element<'_, Message> = button(text(i18n.__(label)).size(12))
            .padding([5, 8])
            .style(rounded_action_btn_style)
            .on_press(toggle.into())
            .into();
        let control = if open {
            let common = selected.first().map_or_else(Vec::new, |first| {
                field.task_ids(first).iter()
                    .filter(|id| selected.iter().all(|task| field.task_ids(task).contains(id)))
                    .cloned()
                    .collect()
            });
            let input = &board.bulk_catalog_query;
            let choices = ui::label_choices(i18n, definitions, &common, input, None, |id, selected| {
                enabled.then(|| TaskBoardMessage::SetBulkCatalogEntry { status, field, id, selected }.into())
            });
            let mut body = column![settings_text_input(i18n.__(prompt), input)
                .on_input(|value| TaskBoardMessage::SearchBulkCatalog(value).into())].spacing(5);
            if let CatalogField::Versions(version) = field {
                body = body.push(desktop_task_board::board::release_tabs(i18n, version, board.bulk_release_status, |status| {
                    TaskBoardMessage::PickBulkReleaseStatus(status).into()
                }));
            }
            let body = body.push(settings_divider()).push(ui::options(choices, 245.0));
            ui::picker_popup(trigger, body, 245.0, TaskBoardMessage::ShowBulkCatalog(None).into(), true)
        } else {
            trigger
        };
        controls = controls.push(control);
    }
    controls.wrap().into()
}
