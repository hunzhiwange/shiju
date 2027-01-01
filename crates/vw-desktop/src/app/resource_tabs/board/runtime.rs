use super::{App, Message};
use crate::app::components::system_settings::task_settings;
use crate::app::message::{ViewMessage, task_board};
use crate::app::subagents::{Event as SubagentEvent, ReplySource};
use iced::Task;
use std::collections::HashMap;

// App exposes the selected board to existing controls. While a resource is
// selected its slot holds the main board, and all other slots hold their own data.
#[derive(Default)]
pub(crate) struct Runtime {
    mounted: Option<u64>,
    slots: HashMap<u64, Box<Slot>>,
    main_pending: Vec<Message>,
}

struct Slot {
    token: u64,
    project: Option<String>,
    pending: Vec<Message>,
    board: desktop_task_board::state::State,
    workflow: crate::app::views::workflow_manager::WorkflowManagerState,
    #[cfg(not(target_arch = "wasm32"))]
    quick: crate::app::message::task_quick_actions::State,
    labels: task_settings::labels::State,
    properties: task_settings::properties::State,
    releases: task_settings::releases::State,
    modules: task_settings::modules::State,
    settings_project: Option<String>,
    execution: Option<crate::app::subagents::execution::Selection>,
}

impl Slot {
    fn new(app: &App, project: String) -> Self {
        let mut board = desktop_task_board::state::State::new(
            &serde_json::Value::Null,
            crate::app::time::now_ms() as u64,
        );
        board.detail_sidebar = app.task_board.detail_sidebar.clone();
        board.detail_activity_newest_first = app.task_board.detail_activity_newest_first;
        board.subtask_display = app.task_board.subtask_display.clone();
        board.task_board_clear_prompt_after_create =
            app.task_board.task_board_clear_prompt_after_create;
        board.task_board_close_after_create = app.task_board.task_board_close_after_create;
        board.task_board_close_after_edit = app.task_board.task_board_close_after_edit;
        Self {
            token: task_board::next_agent_scheduler_status_generation(),
            project: Some(project),
            pending: Vec::new(),
            board,
            workflow: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            quick: Default::default(),
            labels: Default::default(),
            properties: Default::default(),
            releases: Default::default(),
            modules: Default::default(),
            settings_project: None,
            execution: None,
        }
    }
}

impl Runtime {
    pub(crate) fn project<'a>(
        &'a self,
        tabs: &'a desktop_navigation::panel::tabs::State,
    ) -> &'a Option<String> {
        self.mounted
            .and_then(|id| self.slots.get(&id))
            .map_or(&tabs.project_path, |slot| &slot.project)
    }

    pub(super) fn matches_project(&self, id: u64, path: &str) -> bool {
        self.slots.get(&id).and_then(|slot| slot.project.as_deref()) == Some(path)
    }

    pub(crate) fn workspace<'a>(
        &'a self,
        current: &'a desktop_task_board::state::State,
    ) -> &'a desktop_task_board::state::State {
        self.mounted.and_then(|id| self.slots.get(&id)).map_or(current, |slot| &slot.board)
    }

    pub(crate) fn workspace_mut<'a>(
        &'a mut self,
        current: &'a mut desktop_task_board::state::State,
    ) -> &'a mut desktop_task_board::state::State {
        if let Some(id) = self.mounted {
            return &mut self.slots.get_mut(&id).expect("mounted board").board;
        }
        current
    }

    pub(super) fn parked(&self, id: u64) -> Option<&desktop_task_board::state::State> {
        self.slots.get(&id).map(|slot| &slot.board)
    }

    pub(crate) fn mounted(&self) -> Option<u64> {
        self.mounted
    }

    fn token(&self) -> Option<u64> {
        self.mounted.and_then(|id| self.slots.get(&id)).map(|slot| slot.token)
    }
}

impl App {
    pub(crate) fn board_project(&self) -> &Option<String> {
        self.resource_tabs.boards.project(&self.navigation_tabs)
    }
}

fn exchange(app: &mut App, id: u64) {
    let slot = app.resource_tabs.boards.slots.get_mut(&id).expect("mounted board");
    std::mem::swap(&mut slot.board, &mut app.task_board);
    std::mem::swap(&mut slot.workflow, &mut app.workflow_manager);
    #[cfg(not(target_arch = "wasm32"))]
    std::mem::swap(&mut slot.quick, &mut app.task_quick_actions);
    std::mem::swap(&mut slot.labels, &mut app.task_label_settings);
    std::mem::swap(&mut slot.properties, &mut app.task_property_settings);
    std::mem::swap(&mut slot.releases, &mut app.task_release_settings);
    std::mem::swap(&mut slot.modules, &mut app.task_module_settings);
    std::mem::swap(&mut slot.settings_project, &mut app.task_settings_project);
    std::mem::swap(&mut slot.execution, &mut app.subagents.execution);
}

pub(crate) fn leave(app: &mut App) {
    if let Some(id) = app.resource_tabs.boards.mounted.take() {
        exchange(app, id);
    }
}

pub(crate) fn sync(app: &mut App) {
    let next = super::active_id(app).or_else(|| {
        (app.navigation_panels.show_system_settings && super::selected_behind_settings(app))
            .then_some(app.resource_tabs.boards.mounted)
            .flatten()
    });
    if next == app.resource_tabs.boards.mounted {
        return;
    }
    leave(app);
    let Some(id) = next else { return };
    if !app.resource_tabs.boards.slots.contains_key(&id) {
        let Some(project) = super::find(app, id)
            .and_then(|tab| tab.board_project.as_ref().or(tab.project.as_ref()))
            .cloned()
        else {
            return;
        };
        let slot = Box::new(Slot::new(app, project));
        app.resource_tabs.boards.slots.insert(id, slot);
    }
    exchange(app, id);
    app.resource_tabs.boards.mounted = Some(id);
    app.task_board.show_task_board = true;
}

pub(crate) fn remove(app: &mut App, id: u64) {
    if app.resource_tabs.boards.mounted == Some(id) {
        leave(app);
    }
    app.resource_tabs.boards.slots.remove(&id);
}

pub(super) fn change_project(app: &mut App, id: u64, path: &str) -> Task<Message> {
    let Some(tab) = super::super::find_mut(app, id) else { return Task::none() };
    tab.board_project = (tab.project.as_deref() != Some(path)).then(|| path.to_owned());
    super::super::mark_changed(app, id);
    remove(app, id);
    sync(app);
    let task = task_board::activate_tab(app, true);
    scope(app, task)
}

fn wrap(token: Option<u64>, message: Message) -> Message {
    match &message {
        Message::TaskBoard(_)
        | Message::TaskLabelSettings(_)
        | Message::TaskPropertySettings(_)
        | Message::TaskReleaseSettings(_)
        | Message::TaskModuleSettings(_)
        | Message::WorkflowManager(_) => return Message::ForTaskBoard(token, Box::new(message)),
        Message::View(view)
            if matches!(
                view.as_ref(),
                ViewMessage::Subagents(
                    SubagentEvent::ExecutionHistoryLoaded(..)
                        | SubagentEvent::ExecutionLive(..)
                        | SubagentEvent::ComposerFinished(_, _, _, ReplySource::Execution)
                )
            ) =>
        {
            return Message::ForTaskBoard(token, Box::new(message));
        }
        #[cfg(not(target_arch = "wasm32"))]
        Message::TaskQuickActions(_) => return Message::ForTaskBoard(token, Box::new(message)),
        _ => {}
    }
    match message {
        Message::Batch(items) => {
            Message::Batch(items.into_iter().map(|m| wrap(token, m)).collect())
        }
        other => other,
    }
}

pub(crate) fn scope(app: &App, task: Task<Message>) -> Task<Message> {
    let token = app.resource_tabs.boards.token();
    task.map(move |message| wrap(token, message))
}

// A restored split can be visible before the user ever selects its board.
// Request only its snapshot. Editors, dialogs and project actions stay unmounted.
fn restore_visible(app: &mut App) -> Task<Message> {
    let missing: Vec<_> = super::super::visible::resources(app)
        .filter(|id| !app.resource_tabs.boards.slots.contains_key(id))
        .filter_map(|id| {
            let tab = super::find(app, id)?;
            if !matches!(tab.kind, super::Kind::App(super::apps::Page::TaskBoard)) {
                return None;
            }
            Some((id, tab.board_project.as_ref().or(tab.project.as_ref())?.clone()))
        })
        .collect();
    Task::batch(missing.into_iter().map(|(id, path)| {
        let mut slot = Box::new(Slot::new(app, path.clone()));
        let token = slot.token;
        slot.board.task_board_loading = true;
        app.resource_tabs.boards.slots.insert(id, slot);
        task_board::sync_task_board_gateway_snapshot(path)
            .map(move |message| wrap(Some(token), message))
    }))
}

// Only seed an empty, loading board. The original response remains queued for
// normal reconciliation on focus, including viewer preferences and log updates.
fn seed_loading_board(
    board: &mut desktop_task_board::state::State,
    project: Option<&str>,
    message: &Message,
) {
    let Message::TaskBoard(board_msg) = message else {
        return;
    };
    let task_board::TaskBoardMessage::AgentSchedulerStatusLoaded {
        project_path,
        generation,
        result,
    } = board_msg.as_ref()
    else {
        return;
    };
    if !board.task_board_loading
        || !board.task_board_tasks.is_empty()
        || project != Some(project_path.as_str())
        || *generation < board.task_board_workflow_generation
    {
        return;
    }
    board.task_board_loading = false;
    let Ok(snapshot) = result else { return };
    board.task_board_settings.apply_workflow_snapshot(snapshot.read_model.workflow.clone());
    board.task_board_tasks = snapshot
        .tasks
        .iter()
        .chain(&snapshot.read_model.archived_tasks)
        .map(desktop_task_board::update::projection::task_from_agent_scheduler_snapshot)
        .collect();
}

pub(crate) fn receive(app: &mut App, token: Option<u64>, message: Message) -> Option<Message> {
    let boards = &mut app.resource_tabs.boards;
    if token == boards.token() {
        return Some(message);
    }
    if let Some(token) = token {
        let slot = boards.slots.values_mut().find(|slot| slot.token == token)?;
        seed_loading_board(&mut slot.board, slot.project.as_deref(), &message);
        slot.pending.push(message);
    } else {
        let board = boards.workspace_mut(&mut app.task_board);
        if let Some(project) = board.work_prefs_project.clone() {
            seed_loading_board(board, Some(&project), &message);
        }
        boards.main_pending.push(message);
    }
    None
}

pub(crate) fn resume(app: &mut App) -> Task<Message> {
    let restore = restore_visible(app);
    let boards = &mut app.resource_tabs.boards;
    let pending = match boards.mounted {
        Some(id) => &mut boards.slots.get_mut(&id).expect("mounted board").pending,
        None => &mut boards.main_pending,
    };
    if pending.is_empty() {
        return restore;
    }
    let messages = std::mem::take(pending);
    Task::batch([restore, scope(app, Task::batch(messages.into_iter().map(Task::done)))])
}

#[cfg(test)]
#[path = "runtime_tests.rs"]
mod tests;
