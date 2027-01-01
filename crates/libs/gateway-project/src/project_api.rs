use vw_api_transport::common::OperationAck;
use vw_api_project::{
    GetProjectResponse, ListProjectChangeRecordsResponse, ListProjectsRequest,
    ListProjectsResponse, ProjectDto, ProjectMetadata, ProjectMetadataResponse, ProjectScopeDto,
    RegisterWorkProjectRequest, ResolveProjectRequest, ResolveProjectResponse,
    ProjectAccessResponse, TenantScopeDto, UpdateProjectAccessRequest, UpdateProjectRequest, WorkProjectProperties, WorkProjectPropertyChange,
};
use vw_api_worktree::{
    CreateWorktreeRequest, CreateWorktreeResponse, DeleteWorktreeRequest, GetWorktreeResponse,
    ListWorktreesResponse, ResetWorktreeRequest, WorktreeDto,
};

use super::GatewayProjectClient;

impl GatewayProjectClient {
    pub async fn project_list(
        &self,
        scope: &TenantScopeDto,
        request: &ListProjectsRequest,
    ) -> Result<ListProjectsResponse, String> {
        self.ensure_tenant_scope(scope)?;
        let mut query = Vec::new();
        if let Some(cursor) = request.cursor.as_ref() {
            query.push(("cursor".to_string(), cursor.clone()));
        }
        if let Some(limit) = request.limit {
            query.push(("limit".to_string(), limit.to_string()));
        }
        if let Some(search) = request.query.as_ref() {
            query.push(("query".to_string(), search.clone()));
        }
        if let Some(status) = request.status.as_ref() {
            query.push(("status".to_string(), serde_json::to_string(status).unwrap_or_default()));
            if let Some((_, value)) = query.last_mut() {
                *value = value.trim_matches('"').to_string();
            }
        }
        self.transport.get_json("/v1/projects", &query).await
    }

    pub async fn project_list_all(&self, scope: &TenantScopeDto) -> Result<Vec<ProjectDto>, String> {
        let mut request = ListProjectsRequest { limit: Some(200), ..Default::default() };
        let mut projects = Vec::new();
        let mut cursors = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        loop {
            let page = self.project_list(scope, &request).await?;
            projects.extend(page.items.into_iter().filter(|project| seen.insert(project.id.clone())));
            let Some(cursor) = page.next_cursor.filter(|cursor| !cursor.is_empty()) else {
                return Ok(projects);
            };
            if !cursors.insert(cursor.clone()) {
                return Err("项目分页游标重复，请刷新。".into());
            }
            request.cursor = Some(cursor);
        }
    }

    pub async fn project_resolve(
        &self,
        scope: &TenantScopeDto,
        request: &ResolveProjectRequest,
    ) -> Result<ResolveProjectResponse, String> {
        self.ensure_tenant_scope(scope)?;
        self.transport.post_json("/v1/projects/resolve", &[], request).await
    }

    pub async fn resolve_project_metadata(
        &self,
        scope: &TenantScopeDto,
        request: &ResolveProjectRequest,
    ) -> Result<ProjectMetadata, String> {
        self.ensure_tenant_scope(scope)?;
        let response: ProjectMetadataResponse = self
            .transport
            .post_json("/v1/projects/resolve", &[("view".into(), "metadata".into())], request)
            .await?;
        Ok(response.project)
    }

    pub async fn project_metadata(
        &self,
        scope: &ProjectScopeDto,
    ) -> Result<ProjectMetadata, String> {
        let response: ProjectMetadataResponse = self
            .transport
            .get_json(&self.project_scope_path(scope)?, &[("view".into(), "metadata".into())])
            .await?;
        Ok(response.project)
    }

    pub async fn git_resolve(
        &self,
        scope: &TenantScopeDto,
        directory: &str,
    ) -> Result<vw_api_git::GitRepositoryContext, String> {
        self.ensure_tenant_scope(scope)?;
        let request =
            ResolveProjectRequest { directory: directory.to_owned(), create_if_missing: true };
        self.transport.post_json("/v1/git/resolve", &[], &request).await
    }

    pub async fn git_resolve_existing(
        &self,
        scope: &TenantScopeDto,
        directory: &str,
        project_id: Option<&vw_api_transport::ProjectId>,
    ) -> Result<vw_api_git::GitRepositoryContext, String> {
        self.ensure_tenant_scope(scope)?;
        let mut query = Vec::new();
        if let Some(id) = project_id {
            query.push(("project_id".to_owned(), id.0.clone()));
        }
        let request =
            ResolveProjectRequest { directory: directory.to_owned(), create_if_missing: false };
        let context: vw_api_git::GitRepositoryContext =
            self.transport.post_json("/v1/git/resolve", &query, &request).await?;
        if project_id.is_some_and(|id| id != &context.project_id) {
            return Err("worktree not found".to_owned());
        }
        Ok(context)
    }

    pub async fn project_resolve_workspace(
        &self,
        scope: &TenantScopeDto,
    ) -> Result<ResolveProjectResponse, String> {
        self.ensure_tenant_scope(scope)?;
        self.transport.post_json("/v1/projects/resolve-workspace", &[], &()).await
    }

    pub async fn project_register_work_project(
        &self,
        scope: &TenantScopeDto,
        request: &RegisterWorkProjectRequest,
    ) -> Result<ResolveProjectResponse, String> {
        self.ensure_tenant_scope(scope)?;
        self.transport.post_json("/v1/projects/register-work-project", &[], request).await
    }

    pub async fn project_get(&self, scope: &ProjectScopeDto) -> Result<GetProjectResponse, String> {
        self.transport.get_json(&self.project_scope_path(scope)?, &[]).await
    }

    pub async fn project_change_records(
        &self,
        scope: &ProjectScopeDto,
        directory: &str,
    ) -> Result<ListProjectChangeRecordsResponse, String> {
        self.transport.get_json(
            &format!("{}/change-records", self.project_scope_path(scope)?),
            &[("directory".to_string(), directory.to_string())],
        )
        .await
    }

    pub async fn project_update(
        &self,
        scope: &ProjectScopeDto,
        request: &UpdateProjectRequest,
    ) -> Result<GetProjectResponse, String> {
        self.transport.patch_json(&self.project_scope_path(scope)?, &[], request).await
    }

    pub async fn project_work_properties(
        &self,
        scope: &ProjectScopeDto,
    ) -> Result<WorkProjectProperties, String> {
        self.transport
            .get_json(&format!("{}/work-properties", self.project_scope_path(scope)?), &[])
            .await
    }

    pub async fn project_access(&self, scope: &ProjectScopeDto) -> Result<ProjectAccessResponse, String> {
        self.transport.get_json(&format!("{}/access", self.project_scope_path(scope)?), &[]).await
    }

    pub async fn project_update_access(
        &self,
        scope: &ProjectScopeDto,
        request: &UpdateProjectAccessRequest,
    ) -> Result<ProjectAccessResponse, String> {
        self.transport.put_json(&format!("{}/access", self.project_scope_path(scope)?), &[], request).await
    }

    pub async fn project_update_work_properties(
        &self,
        scope: &ProjectScopeDto,
        change: &WorkProjectPropertyChange,
    ) -> Result<WorkProjectProperties, String> {
        self.transport
            .patch_json(&format!("{}/work-properties", self.project_scope_path(scope)?), &[], change)
            .await
    }

    pub async fn project_worktrees(
        &self,
        scope: &ProjectScopeDto,
    ) -> Result<ListWorktreesResponse, String> {
        self.transport.get_json(&format!("{}/worktrees", self.project_scope_path(scope)?), &[]).await
    }

    pub async fn git_worktrees_for_directory(
        &self,
        tenant: &TenantScopeDto,
        directory: &str,
    ) -> Result<(String, Vec<WorktreeDto>), String> {
        let checkout = self.git_resolve(tenant, directory).await?;
        let scope = ProjectScopeDto::new(tenant.clone(), checkout.project_id)
            .map_err(|error| error.to_string())?;
        let list = self.project_worktrees(&scope).await?;
        // Older gateways omit the primary path and may sort linked worktrees first.
        let primary = match list.primary_directory {
            Some(path) => path,
            None if checkout.worktree_id.is_none() => directory.to_owned(),
            None => self.project_metadata(&scope).await?.directory,
        };
        Ok((primary, list.items))
    }

    pub async fn project_worktree_create(
        &self,
        scope: &ProjectScopeDto,
        request: &CreateWorktreeRequest,
    ) -> Result<CreateWorktreeResponse, String> {
        let path = format!("{}/worktrees", self.project_scope_path(scope)?);
        self.transport.post_json(&path, &[], request).await
    }

    pub async fn worktree_get(
        &self,
        scope: &ProjectScopeDto,
        worktree_id: &str,
    ) -> Result<GetWorktreeResponse, String> {
        self.transport.get_json(&self.worktree_path(scope, worktree_id)?, &[]).await
    }

    pub async fn remove_git_checkout(
        &self,
        scope: &ProjectScopeDto,
        worktree_id: &str,
    ) -> Result<OperationAck, String> {
        let path = format!(
            "{}/git-worktrees/{}",
            self.project_scope_path(scope)?,
            encode_path_segment(required_worktree_id(worktree_id)?),
        );
        self.transport.delete_json(&path, &[], &()).await
    }

    pub async fn worktree_delete(
        &self,
        scope: &ProjectScopeDto,
        worktree_id: &str,
        request: &DeleteWorktreeRequest,
    ) -> Result<OperationAck, String> {
        self.transport.delete_json(&self.worktree_path(scope, worktree_id)?, &[], request).await
    }

    pub async fn worktree_reset(
        &self,
        scope: &ProjectScopeDto,
        worktree_id: &str,
        request: &ResetWorktreeRequest,
    ) -> Result<OperationAck, String> {
        self.transport.post_json(&format!("{}/reset", self.worktree_path(scope, worktree_id)?), &[], request)
            .await
    }

    fn ensure_tenant_scope(&self, scope: &TenantScopeDto) -> Result<(), String> {
        if scope != self.transport.endpoint().tenant_scope() {
            return Err("tenant scope does not match gateway endpoint tenant scope".to_string());
        }
        Ok(())
    }

    pub(super) fn project_scope_path(&self, scope: &ProjectScopeDto) -> Result<String, String> {
        self.ensure_tenant_scope(scope.tenant_scope())?;
        Ok(format!("/v1/projects/{}", encode_path_segment(scope.project_id().as_ref())))
    }

    fn worktree_path(&self, scope: &ProjectScopeDto, worktree_id: &str) -> Result<String, String> {
        let worktree_id = required_worktree_id(worktree_id)?;
        Ok(format!(
            "{}/worktrees/{}",
            self.project_scope_path(scope)?,
            encode_path_segment(worktree_id)
        ))
    }
}

fn required_worktree_id(worktree_id: &str) -> Result<&str, String> {
    let worktree_id = worktree_id.trim();
    if worktree_id.is_empty() {
        return Err("worktree id must not be empty".to_string());
    }
    Ok(worktree_id)
}

pub fn encode_path_segment(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

#[cfg(test)]
#[path = "project_api_tests.rs"]
mod project_api_tests;
