use super::next_agent_scheduler_status_generation;
use crate::app::{App, Message};
use desktop_task_board::message::{TaskBoardMessage, WorkProjectAccessEvent as Event};
use desktop_task_board::work_views::{
    WORK_PROJECT_ACCESS_MEMBER_INPUT_ID, WorkProjectAccessEditor, WorkProjectPropertiesState,
};
use gateway_project::GatewayProjectClient;
use iced::Task;
use vw_api_project::{ProjectAccessResponse, ProjectVisibility, UpdateProjectAccessRequest};
use vw_api_transport::{DEFAULT_USER_ID, UserId};

pub(super) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Open => {
            let Some(state) = state(app) else { return Task::none() };
            if state.snapshot.is_none() || state.access_editor.is_some() {
                return Task::none();
            }
            state.editor = None;
            let mut editor = WorkProjectAccessEditor::default();
            if let Some(access) =
                state.snapshot.as_ref().and_then(|snapshot| snapshot.access.as_ref())
            {
                editor.visibility = access.access.visibility;
                editor.members.clone_from(&access.access.members);
            }
            state.access_editor = Some(editor);
            request(app, false)
        }
        Event::Reload => request(app, false),
        Event::Save => request(app, true),
        Event::Loaded(generation, result) => {
            loaded(app, generation, result);
            Task::none()
        }
        Event::Close => {
            if let Some(state) = state(app)
                && state.access_editor.as_ref().is_some_and(|editor| !editor.saving)
            {
                state.access_editor = None;
            }
            Task::none()
        }
        Event::Select(visibility) => {
            if let Some((editor, _)) = editable(app) {
                editor.visibility = visibility;
                editor.error = None;
                if visibility == ProjectVisibility::Members {
                    return iced::widget::operation::focus(WORK_PROJECT_ACCESS_MEMBER_INPUT_ID);
                }
                editor.input.clear();
            }
            Task::none()
        }
        Event::MemberInput(input) => {
            if let Some((editor, _)) = editable(app) {
                editor.input = input;
                editor.error = None;
            }
            Task::none()
        }
        Event::AddMember => {
            if let Some((editor, access)) = editable(app) {
                add_member(editor, &access.user);
            }
            Task::none()
        }
        Event::RemoveMember(id) => {
            if let Some((editor, _)) = editable(app) {
                editor.members.retain(|member| member != &id);
                editor.error = None;
            }
            Task::none()
        }
    }
}

fn state(app: &mut App) -> Option<&mut WorkProjectPropertiesState> {
    app.task_board.work_project.as_mut().map(|project| &mut project.properties)
}

fn editable(app: &mut App) -> Option<(&mut WorkProjectAccessEditor, &ProjectAccessResponse)> {
    let state = state(app)?;
    let access = state.snapshot.as_ref()?.access.as_ref().filter(|access| access.can_manage)?;
    let editor = state.access_editor.as_mut().filter(|editor| editor.request.is_none())?;
    Some((editor, access))
}

fn add_member(editor: &mut WorkProjectAccessEditor, owner: &UserId) -> bool {
    let raw = editor.input.trim();
    if raw.is_empty() {
        return true;
    }
    let Ok(id) = UserId::new(raw) else { return false };
    if raw == DEFAULT_USER_ID || raw.chars().any(char::is_control) {
        editor.error = Some("请输入有效的网关用户 ID");
        return false;
    }
    if &id != owner && !editor.members.contains(&id) {
        editor.members.push(id);
    }
    editor.input.clear();
    editor.error = None;
    true
}

fn request(app: &mut App, save: bool) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    let active_path = app.resource_tabs.boards.project(&app.navigation_tabs).clone();
    let Some(state) = state(app) else { return Task::none() };
    let (Some(editor), Some(snapshot)) = (&mut state.access_editor, &mut state.snapshot) else {
        return Task::none();
    };
    if editor.request.is_some()
        || endpoint.base_url() != snapshot.gateway_url
        || endpoint.tenant_scope() != snapshot.scope.tenant_scope()
        || active_path.as_deref() != Some(snapshot.project_path.as_str())
    {
        return Task::none();
    }
    let change = if save {
        let Some(access) = snapshot.access.as_ref().filter(|access| access.can_manage) else {
            return Task::none();
        };
        if !add_member(editor, &access.user) {
            return Task::none();
        }
        if editor.visibility == access.access.visibility && editor.members == access.access.members
        {
            state.access_editor = None;
            return Task::none();
        }
        Some(UpdateProjectAccessRequest {
            expected: access.access.clone(),
            visibility: editor.visibility,
            members: editor.members.clone(),
        })
    } else {
        None
    };
    editor.saving = save;
    editor.error = None;
    let generation = next_agent_scheduler_status_generation();
    editor.request = Some(generation);
    let scope = snapshot.scope.clone();
    Task::perform(
        async move {
            let gateway = vw_gateway_client::GatewayClient::new(endpoint)?;
            let client = GatewayProjectClient::new(gateway.transport().clone());
            match change {
                Some(change) => client.project_update_access(&scope, &change).await,
                None => client.project_access(&scope).await,
            }
        },
        move |result| TaskBoardMessage::WorkProjectAccess(Event::Loaded(generation, result)).into(),
    )
}

fn loaded(app: &mut App, generation: u64, result: Result<ProjectAccessResponse, String>) {
    let Some(state) = state(app) else { return };
    let Some(editor) =
        state.access_editor.as_mut().filter(|editor| editor.request == Some(generation))
    else {
        return;
    };
    editor.request = None;
    let saving = std::mem::take(&mut editor.saving);
    match result {
        Ok(access) => {
            editor.visibility = access.access.visibility;
            editor.members.clone_from(&access.access.members);
            editor.input.clear();
            if let Some(snapshot) = &mut state.snapshot {
                snapshot.access = Some(access);
            }
            if saving {
                state.access_editor = None;
            }
        }
        Err(error) => {
            editor.error = Some(if !saving {
                "加载项目访问权限失败"
            } else if error.starts_with("gateway request failed: 409 ") {
                "项目访问权限已变更，请刷新后重试"
            } else {
                "保存项目访问权限失败"
            });
        }
    }
}
