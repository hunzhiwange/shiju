use super::next_agent_scheduler_status_generation;
use crate::app::state::ToastKind;
use crate::app::{App, Message, Screen};
use chrono::{Datelike, Local, Months, NaiveDate};
use desktop_task_board::message::TaskBoardMessage;
use desktop_task_board::work_views::{
    WORK_PROJECT_LEAD_INPUT_ID, WorkProjectMember, WorkProjectPropertiesSnapshot,
    WorkProjectProperty, WorkProjectSidebarSection,
};
use gateway_project::GatewayProjectClient;
use iced::Task;
use vw_api_project::{ProjectScopeDto, ResolveProjectRequest, WorkProjectPropertyChange};

pub(in crate::app) fn project_lead_member(
    app: &App,
    endpoint: gateway_endpoint::GatewayEndpoint,
) -> impl std::future::Future<Output = Option<WorkProjectMember>> + use<> {
    let credential = app
        .account
        .active_account()
        .and_then(|account| account.skill_hub_credential().gateway_credential().ok());
    async move {
        let credential = credential?;
        let gateway = vw_gateway_client::GatewayClient::new(endpoint).ok()?;
        let client =
            gateway_shiju_account::GatewayShijuAccountClient::new(gateway.transport().clone());
        let member = client.shiju_account_me(&credential).await.ok()?;
        (member.status == "enabled" && !member.user_id.trim().is_empty())
            .then_some(WorkProjectMember { id: member.user_id, name: member.name })
    }
}

pub(super) fn load(app: &mut App) -> Task<Message> {
    if app.navigation_tabs.screen != Screen::TaskBoard {
        return Task::none();
    }
    let Some(path) = app.navigation_tabs.project_path.clone() else {
        return Task::none();
    };
    let Some(project) = &mut app.task_board.work_project else {
        return Task::none();
    };
    let state = &mut project.properties;
    if !project.sidebar_open
        || project.collapsed_sidebar_sections.contains(&WorkProjectSidebarSection::Properties)
        || state.request.is_some()
    {
        return Task::none();
    }
    let generation = next_agent_scheduler_status_generation();
    state.snapshot = None;
    state.editor = None;
    state.request = Some(generation);
    state.member = None;
    state.member_request = Some(generation);
    let endpoint = crate::app::config::gateway_client_endpoint();
    let member = Task::perform(project_lead_member(app, endpoint.clone()), move |member| {
        TaskBoardMessage::WorkProjectMemberLoaded(generation, member).into()
    });
    let properties = Task::perform(
        async move {
            let gateway_url = endpoint.base_url();
            let tenant = endpoint.tenant_scope().clone();
            let gateway = vw_gateway_client::GatewayClient::new(endpoint)?;
            let client = GatewayProjectClient::new(gateway.transport().clone());
            let resolved = client
                .project_resolve(
                    &tenant,
                    &ResolveProjectRequest { directory: path.clone(), create_if_missing: false },
                )
                .await?;
            let scope = ProjectScopeDto::new(tenant, resolved.project.id)
                .map_err(|error| error.to_string())?;
            let (value, access) = tokio::join!(
                client.project_work_properties(&scope),
                client.project_access(&scope),
            );
            Ok(WorkProjectPropertiesSnapshot {
                project_path: path, gateway_url, scope, value: value?, access: access.ok(),
            })
        },
        move |result| TaskBoardMessage::WorkProjectPropertiesLoaded { generation, result }.into(),
    );
    Task::batch([properties, member])
}

pub(super) fn member_loaded(app: &mut App, generation: u64, member: Option<WorkProjectMember>) {
    if let Some(project) = &mut app.task_board.work_project
        && project.properties.member_request == Some(generation)
    {
        project.properties.member_request = None;
        project.properties.member = member;
    }
}

pub(super) fn loaded(
    app: &mut App,
    generation: u64,
    result: Result<WorkProjectPropertiesSnapshot, String>,
) -> Task<Message> {
    let Some(project) = &mut app.task_board.work_project else {
        return Task::none();
    };
    let state = &mut project.properties;
    if state.request != Some(generation) {
        return Task::none();
    }
    state.request = None;
    match result {
        Ok(snapshot)
            if app.navigation_tabs.project_path.as_deref()
                == Some(snapshot.project_path.as_str()) =>
        {
            let endpoint = crate::app::config::gateway_client_endpoint();
            if endpoint.base_url() != snapshot.gateway_url
                || endpoint.tenant_scope() != snapshot.scope.tenant_scope()
            {
                return load(app);
            }
            state.snapshot = Some(snapshot);
        }
        Err(_) if state.snapshot.is_some() => {
            return app.show_localized_toast(ToastKind::Error, "保存项目属性失败", vec![]);
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn edit(app: &mut App, editor: Option<WorkProjectProperty>) -> Task<Message> {
    let Some(project) = &mut app.task_board.work_project else {
        return Task::none();
    };
    let state = &mut project.properties;
    if editor.is_some() && (state.request.is_some() || state.snapshot.is_none()) {
        return Task::none();
    }
    state.editor = editor;
    state.search.clear();
    state.calendar_month = state.snapshot.as_ref().and_then(|snapshot| match editor {
        Some(WorkProjectProperty::StartDate) => snapshot.value.start_date,
        Some(WorkProjectProperty::DueDate) => snapshot.value.due_date,
        _ => None,
    });
    if editor == Some(WorkProjectProperty::Lead) {
        iced::widget::operation::focus(WORK_PROJECT_LEAD_INPUT_ID)
    } else {
        Task::none()
    }
}

pub(super) fn search(app: &mut App, query: String) {
    if let Some(project) = &mut app.task_board.work_project
        && project.properties.editor == Some(WorkProjectProperty::Lead)
    {
        project.properties.search = query;
    }
}

pub(super) fn shift_calendar(app: &mut App, offset: i32) {
    if let Some(project) = &mut app.task_board.work_project
        && matches!(
            project.properties.editor,
            Some(WorkProjectProperty::StartDate | WorkProjectProperty::DueDate)
        )
    {
        let state = &mut project.properties;
        state.calendar_month = Some(shift_project_calendar_month(state.calendar_month, offset));
    }
}

pub(in crate::app) fn shift_project_calendar_month(
    date: Option<NaiveDate>,
    offset: i32,
) -> NaiveDate {
    let date = date.unwrap_or_else(|| Local::now().date_naive());
    let month = date.with_day(1).unwrap_or(date);
    let step = Months::new(offset.unsigned_abs());
    if offset < 0 { month.checked_sub_months(step) } else { month.checked_add_months(step) }
        .unwrap_or(month)
}

pub(super) fn save(app: &mut App, change: WorkProjectPropertyChange) -> Task<Message> {
    let Some(project) = &mut app.task_board.work_project else {
        return Task::none();
    };
    let state = &mut project.properties;
    let Some(snapshot) = state.snapshot.as_ref().filter(|_| state.request.is_none()) else {
        return Task::none();
    };
    let endpoint = crate::app::config::gateway_client_endpoint();
    if app.navigation_tabs.project_path.as_deref() != Some(snapshot.project_path.as_str())
        || endpoint.base_url() != snapshot.gateway_url
        || endpoint.tenant_scope() != snapshot.scope.tenant_scope()
    {
        state.editor = None;
        return load(app);
    }
    let Ok(updated) = snapshot.value.clone().apply(change.clone()) else {
        return app.show_localized_toast(ToastKind::Error, "截止日期不能早于开始日期", vec![]);
    };
    state.editor = None;
    if updated == snapshot.value {
        return Task::none();
    }
    let generation = next_agent_scheduler_status_generation();
    state.request = Some(generation);
    let mut snapshot = snapshot.clone();
    Task::perform(
        async move {
            let gateway = vw_gateway_client::GatewayClient::new(endpoint)?;
            let client = GatewayProjectClient::new(gateway.transport().clone());
            snapshot.value =
                client.project_update_work_properties(&snapshot.scope, &change).await?;
            Ok(snapshot)
        },
        move |result| TaskBoardMessage::WorkProjectPropertiesLoaded { generation, result }.into(),
    )
}
