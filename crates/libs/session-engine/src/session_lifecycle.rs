use agent_bus as bus;
use ordered_id as id;

use agent_project::instance;
use agent_storage as storage;
use agent_log as log;
use std::sync::LazyLock;

use serde_json::{Map, Value, json};

pub use crate::session_memory::{Session, Message, Role};

static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    let mut tags = Map::new();
    tags.insert("service".to_string(), Value::String("session".to_string()));
    log::create(Some(tags))
});

pub mod event {
    use agent_bus as bus;

    pub const CREATED: bus::Definition = bus::Definition { r#type: "session.created" };
    pub const UPDATED: bus::Definition = bus::Definition { r#type: "session.updated" };
    pub const DELETED: bus::Definition = bus::Definition { r#type: "session.deleted" };
    pub const DIFF: bus::Definition = bus::Definition { r#type: "session.diff" };
    pub const ERROR: bus::Definition = bus::Definition { r#type: "session.error" };
}

pub use session_info::Error;

pub use session_info::{Info, RevertInfo, ShareInfo, Summary, TimeInfo};
pub use session_text::{create_slug, is_default_title};

pub use crate::session_io::CreateInput;

pub fn now_ms() -> u64 {
    web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

const PARENT_TITLE_PREFIX: &str = "New session - ";
const CHILD_TITLE_PREFIX: &str = "Child session - ";

fn create_default_title(is_child: bool) -> String {
    let prefix = if is_child { CHILD_TITLE_PREFIX } else { PARENT_TITLE_PREFIX };
    let dt = time::OffsetDateTime::from_unix_timestamp_nanos((now_ms() as i128) * 1_000_000)
        .unwrap_or(time::OffsetDateTime::UNIX_EPOCH)
        .to_offset(time::UtcOffset::UTC);
    let s = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second(),
        dt.millisecond()
    );
    format!("{}{}", prefix, s)
}

#[cfg(test)]
fn forked_title(title: &str) -> String { crate::session_fork::forked_title(title) }

pub(crate) fn project_id() -> Result<String, Error> {
    let Some(project) = instance::project() else {
        return Err(Error::NoProjectContext);
    };
    if project.id.is_empty() {
        return Err(Error::NoProjectContext);
    }
    Ok(project.id)
}

fn instance_directory_opt() -> Option<String> {
    let d = instance::directory();
    if d.is_empty() { None } else { Some(d) }
}

pub async fn create_next<H: LifecycleHost>(input: CreateInput) -> Result<Info, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    let _worktree_use =
        worktree_core::registry::use_lease(std::path::Path::new(&input.directory))
            .map_err(|error| Error::Runtime(anyhow::Error::new(error)))?;
    let info = new_info::<H>(input)?;

    LOGGER.info(
        "created",
        Some(extra([
            ("id", Value::String(info.id.clone())),
            ("projectID", Value::String(info.project_id.clone())),
            ("directory", Value::String(info.directory.clone())),
        ])),
    );

    persist_info(&info).await?;

    let _ = bus::publish(event::CREATED, json!({ "info": info }), instance_directory_opt());
    get::<H>(&info.id).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn reserve_next<H: LifecycleHost>(input: CreateInput) -> Result<Info, Error> {
    reserve_info(new_info::<H>(input)?).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn reserve_visible_task<H: LifecycleHost>(input: CreateInput) -> Result<Info, Error> {
    let mut info = new_info::<H>(input)?;
    info.slug = Info::visible_task_slug(&info.slug);
    reserve_info(info).await
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn reserve_child_agent<H: LifecycleHost>(input: CreateInput) -> Result<Info, Error> {
    let mut info = new_info::<H>(input)?;
    info.mark_agent_tool();
    reserve_info(info).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn reserve_info(info: Info) -> Result<Info, Error> {
    let _worktree_use = worktree_core::registry::use_lease(std::path::Path::new(&info.directory))
        .map_err(|error| Error::Runtime(anyhow::Error::new(error)))?;
    let tenant = session_store::ui_store::current_tenant_scope();
    let _metadata = lock_metadata_writes(&tenant).await;
    validate_parent(&tenant, &info).await?;
    Ok(agent_database::run_isolated(move || {
        session_store::ui_store::reserve_pending_session(&tenant, &info)
    })
    .await??)
}

pub(crate) fn new_info<H: LifecycleHost>(input: CreateInput) -> Result<Info, Error> {
    #[cfg(not(target_arch = "wasm32"))]
    worktree_core::environment::ensure_ready(&input.directory)
        .map_err(|error| Error::Runtime(anyhow::Error::new(error)))?;
    let now = now_ms();
    let project_id = project_id()?;
    let title = input.title.unwrap_or_else(|| create_default_title(input.parent_id.is_some()));
    Ok(Info {
        id: id::descending(id::Prefix::Session, None)?,
        slug: create_slug(),
        project_id,
        directory: input.directory,
        parent_id: input.parent_id,
        summary: None,
        share: None,
        title,
        version: H::version(),
        time: TimeInfo { created: now, updated: now, compacting: None, archived: None },
        permission: input.permission,
        fork_execution_started: None,
        revert: None,
    })
}

pub(crate) async fn persist_info(info: &Info) -> Result<(), Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let _metadata = lock_metadata_writes(&tenant).await;
    validate_parent(&tenant, info).await?;
    let save_info = info.clone();
    agent_database::run_isolated(move || {
        session_store::ui_store::save_agent_session_scoped_for_tenant(
            &tenant,
            &save_info,
            Some(&save_info.project_id),
        )
    })
    .await?
    .ok_or_else(|| {
        Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("failed to persist session: {}", info.id),
        }))
    })?;

    Ok(())
}

pub async fn lock_metadata_writes(
    tenant: &vw_api_transport::TenantScope,
) -> tokio::sync::OwnedMutexGuard<()> {
    super::message::lock_history(&format!("session-metadata/{}", json!(tenant))).await
}

async fn validate_parent(tenant: &vw_api_transport::TenantScope, info: &Info) -> Result<(), Error> {
    let Some(parent_id) = info.parent_id.clone() else {
        return Ok(());
    };
    let tenant = tenant.clone();
    let project_id = info.project_id.clone();
    let parent = agent_database::run_isolated(move || {
        session_store::ui_store::load_agent_session_strict(&tenant, &project_id, &parent_id)
    })
    .await??
    .ok_or_else(|| anyhow::anyhow!("parent session no longer exists"))?;
    let canonical = |directory: &str| {
        std::fs::canonicalize(directory).unwrap_or_else(|_| std::path::PathBuf::from(directory))
    };
    if canonical(&parent.directory) != canonical(&info.directory) {
        return Err(anyhow::anyhow!("parent session belongs to another directory").into());
    }
    Ok(())
}

pub async fn get<H: LifecycleHost>(session_id: &str) -> Result<Info, Error> {
    let project_id = project_id()?;
    let tenant = session_store::ui_store::current_tenant_scope();
    let session_id = session_id.to_string();
    let mut info = agent_database::run_isolated({
        let session_id = session_id.clone();
        move || {
            session_store::ui_store::load_agent_session_scoped_for_tenant(
                &tenant,
                &session_id,
                Some(&project_id),
            )
        }
    })
    .await?
    .ok_or_else(|| {
        Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {}", session_id),
        }))
    })?;
    project_fork::<H>(&mut info).await?;
    Ok(info)
}

pub async fn touch<H: LifecycleHost>(session_id: &str) -> Result<Info, Error> {
    update::<H>(session_id, |draft| {
        draft.time.updated = now_ms();
    })
    .await
}

pub async fn update<H: LifecycleHost>(session_id: &str, f: impl FnOnce(&mut Info)) -> Result<Info, Error> {
    let project_id = project_id()?;
    let tenant = session_store::ui_store::current_tenant_scope();
    let session_id = session_id.to_string();
    let result = agent_database::run_isolated({
        let tenant = tenant.clone();
        let project_id = project_id.clone();
        let session_id = session_id.clone();
        move || {
            session_store::ui_store::load_agent_session_scoped_for_tenant(
                &tenant,
                &session_id,
                Some(&project_id),
            )
        }
    })
    .await?
    .ok_or_else(|| {
        Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {}", session_id),
        }))
    })?;
    apply_update::<H>(tenant, result, f).await
}

pub async fn list<H: LifecycleHost>() -> Result<Vec<Info>, Error> {
    let project_id = project_id()?;
    list_for_project::<H>(project_id).await
}

pub async fn list_for_project<H: LifecycleHost>(project_id: String) -> Result<Vec<Info>, Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let mut out = agent_database::run_isolated(move || {
        session_store::ui_store::load_agent_sessions_strict(&tenant, &project_id)
    })
    .await??;
    for info in &mut out {
        project_fork::<H>(info).await?;
    }
    out.sort_by_key(|entry| std::cmp::Reverse(entry.time.updated));
    Ok(out)
}

pub async fn children(parent_id: &str) -> Result<Vec<Info>, Error> {
    let mut children = children_including_pending(parent_id).await?;
    children.retain(|info| !info.is_first_response_pending());
    Ok(children)
}

pub async fn children_including_pending(parent_id: &str) -> Result<Vec<Info>, Error> {
    let project_id = project_id()?;
    let tenant = session_store::ui_store::current_tenant_scope();
    let parent_id = parent_id.to_owned();
    Ok(agent_database::run_isolated(move || {
        session_store::ui_store::load_agent_children(&tenant, &project_id, &parent_id)
    })
    .await??)
}

pub async fn list_all<H: LifecycleHost>() -> Result<Vec<Info>, Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let mut out = agent_database::run_isolated(move || {
        session_store::ui_store::load_agent_sessions_all_strict(&tenant)
    })
    .await??;
    for info in &mut out {
        project_fork::<H>(info).await?;
    }
    out.sort_by_key(|entry| std::cmp::Reverse(entry.time.updated));
    Ok(out)
}

pub async fn get_any<H: LifecycleHost>(session_id: &str) -> Result<Info, Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let session_id = session_id.to_string();
    let Some(mut info) = agent_database::run_isolated({
        let session_id = session_id.clone();
        move || session_store::ui_store::load_agent_session_any_for_tenant(&tenant, &session_id)
    })
    .await?
    else {
        return Err(Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {}", session_id),
        })));
    };
    project_fork::<H>(&mut info).await?;
    Ok(info)
}

pub async fn update_any<H: LifecycleHost>(session_id: &str, f: impl FnOnce(&mut Info)) -> Result<Info, Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    let session_id = session_id.to_string();
    let Some(result) = agent_database::run_isolated({
        let tenant = tenant.clone();
        let session_id = session_id.clone();
        move || session_store::ui_store::load_agent_session_any_for_tenant(&tenant, &session_id)
    })
    .await?
    else {
        return Err(Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {}", session_id),
        })));
    };
    apply_update::<H>(tenant, result, f).await
}

pub async fn move_to_project<H: LifecycleHost>(
    session_id: &str,
    target_project_id: &str,
    target_directory: &str,
) -> Result<Info, Error> {
    let target_project_id = target_project_id.trim().to_owned();
    let target_directory = target_directory.trim().to_owned();
    if target_project_id.is_empty() || target_directory.is_empty() {
        return Err(anyhow::anyhow!("target project and directory must not be empty").into());
    }
    let tenant = session_store::ui_store::current_tenant_scope();
    let _history = super::message::lock_history(session_id).await;
    let metadata = lock_metadata_writes(&tenant).await;

    let session_id_owned = session_id.to_owned();
    let Some(current) = agent_database::run_isolated({
        let tenant = tenant.clone();
        let session_id = session_id_owned.clone();
        move || session_store::ui_store::load_agent_session_any_for_tenant(&tenant, &session_id)
    })
    .await?
    else {
        return Err(Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {session_id}"),
        })));
    };

    if current.parent_id.as_deref().is_some_and(|pid| !pid.trim().is_empty()) {
        return Err(anyhow::anyhow!("cannot move a child session across projects").into());
    }

    let old_project_id = current.project_id.clone();
    let old_directory = current.directory.clone();
    if old_project_id == target_project_id && old_directory == target_directory {
        return Ok(current);
    }

    H::close_hooks(&current.id, std::path::Path::new(&old_directory)).await;
    H::close_mcp(&current.id, std::path::Path::new(&old_directory));

    let mut moved = current;
    moved.project_id = target_project_id.clone();
    moved.directory = target_directory.clone();
    moved.time.updated = now_ms();

    if old_project_id == target_project_id {
        let updated = agent_database::run_isolated({
            let tenant = tenant.clone();
            let moved = moved.clone();
            move || session_store::ui_store::update_agent_session(&tenant, moved, false)
        })
        .await??
        .ok_or_else(|| {
            Error::Storage(storage::Error::NotFound(storage::NotFoundError {
                message: format!("session not found: {session_id}"),
            }))
        })?;
        let old_cp = crate::compaction_checkpoint::scope_for_directory(&tenant, &old_directory);
        let new_cp = crate::compaction_checkpoint::scope_for_directory(&tenant, &target_directory);
        if old_cp != new_cp {
            let _ = crate::compaction_checkpoint::copy_scoped(
                &old_cp,
                &new_cp,
                session_id,
                session_id,
                None,
            )
            .await;
            let _ = crate::compaction_checkpoint::remove(&old_cp, session_id).await;
        }
        drop(metadata);
        return Ok(updated);
    }

    let settings = crate::binding_store::SessionSettings::load(
        H::home(),
        tenant.clone(),
        &old_project_id,
        session_id,
    )
    .await?;

    #[cfg(not(target_arch = "wasm32"))]
    let _ = session_store::ui_store::with_dynamic_tool_store(&old_project_id, |store, scope| {
        store.copy_dynamic_tools(scope, session_id, &moved)
    });

    settings
        .save(H::home(), tenant.clone(), &target_project_id, session_id)
        .await?;

    let old_cp = crate::compaction_checkpoint::scope_for_directory(&tenant, &old_directory);
    let new_cp = crate::compaction_checkpoint::scope_for_directory(&tenant, &target_directory);
    if old_cp != new_cp {
        let _ = crate::compaction_checkpoint::copy_scoped(
            &old_cp,
            &new_cp,
            session_id,
            session_id,
            None,
        )
        .await;
    }

    agent_database::run_isolated({
        let tenant = tenant.clone();
        let old_project = old_project_id.clone();
        let new_project = target_project_id.clone();
        let sid = session_id_owned.clone();
        let moved_info = moved.clone();
        move || -> anyhow::Result<()> {
            let ui_snapshot = session_store::ui_store::load_session_scoped_for_tenant_fallible(
                &tenant,
                &sid,
                Some(&old_project),
            )?;
            if session_store::ui_store::save_agent_session_scoped_for_tenant(
                &tenant,
                &moved_info,
                Some(&new_project),
            )
            .is_none()
            {
                anyhow::bail!("failed to save moved agent session into target project");
            }
            if let Some(snapshot) = ui_snapshot {
                session_store::ui_store::save_session_ui_scoped_for_tenant(
                    &tenant,
                    &snapshot,
                    Some(&new_project),
                    true,
                )?;
            }
            session_store::ui_store::with_tenant_scope_sync(tenant.clone(), || {
                session_store::ui_store::delete_session_scoped(&sid, Some(&old_project));
                session_store::ui_store::delete_agent_session_scoped_for_tenant(
                    &tenant,
                    &sid,
                    Some(&old_project),
                );
            });
            Ok(())
        }
    })
    .await??;

    let _ = settings.remove(H::home(), tenant, &old_project_id, session_id).await;
    if old_cp != new_cp {
        let _ = crate::compaction_checkpoint::remove(&old_cp, session_id).await;
    }

    drop(metadata);
    if !moved.is_first_response_pending() {
        let _ = bus::publish(
            event::UPDATED,
            json!({ "info": moved.clone() }),
            Some(target_directory),
        );
    }
    Ok(moved)
}

async fn apply_update<H: LifecycleHost>(
    tenant: vw_api_transport::TenantScope,
    info: Info,
    update: impl FnOnce(&mut Info),
) -> Result<Info, Error> {
    let metadata = lock_metadata_writes(&tenant).await;
    let mut info = agent_database::run_isolated({
        let tenant = tenant.clone();
        move || session_store::ui_store::load_agent_session_strict(&tenant, &info.project_id, &info.id)
    })
    .await??
    .ok_or_else(|| anyhow::anyhow!("session no longer exists"))?;
    let session_id = info.id.clone();
    let project_id = info.project_id.clone();
    let previous_title = info.title.clone();
    let previous_parent = info.parent_id.clone();
    let previous_directory = info.directory.clone();
    update(&mut info);
    if info.id != session_id || info.project_id != project_id {
        return Err(anyhow::anyhow!("session identity cannot change during an update").into());
    }
    if info.parent_id != previous_parent || info.directory != previous_directory {
        validate_parent(&tenant, &info).await?;
    }
    let explicit_title = info.title != previous_title;
    info.time.updated = now_ms();
    let result = agent_database::run_isolated(move || {
        session_store::ui_store::update_agent_session(&tenant, info, explicit_title)
    })
    .await??
    .ok_or_else(|| {
        Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {session_id}"),
        }))
    })?;
    drop(metadata);
    if result.time.archived.is_some() {
        H::close_hooks(&result.id, std::path::Path::new(&result.directory)).await;
        H::close_mcp(
            &result.id,
            std::path::Path::new(&result.directory),
        );
    }
    LOGGER.info(
        "updated",
        Some(extra([
            ("id", Value::String(result.id.clone())),
            ("projectID", Value::String(result.project_id.clone())),
        ])),
    );
    if !result.is_first_response_pending() {
        let _ = bus::publish(
            event::UPDATED,
            json!({ "info": result.clone() }),
            instance_directory_opt(),
        );
    }
    Ok(result)
}

pub async fn remove<H: LifecycleHost>(session_id: &str) -> Result<(), Error> {
    let _history = super::message::lock_history(session_id).await;
    let project_id = project_id()?;
    let tenant = session_store::ui_store::current_tenant_scope();
    let info = get::<H>(session_id).await?;
    H::close_hooks(&info.id, std::path::Path::new(&info.directory)).await;
    H::close_mcp(&info.id, std::path::Path::new(&info.directory));
    #[cfg(not(target_arch = "wasm32"))]
    tool_shell::shell::processes::cancel_session(
        &serde_json::to_string(&tenant).expect("tenant serialization"),
        std::path::Path::new(&info.directory),
        &info.id,
    )
    .map_err(Error::Runtime)?;
    let session_id = session_id.to_string();
    agent_database::run_isolated({
        let tenant = tenant.clone();
        let project_id = project_id.clone();
        let session_id = session_id.clone();
        move || {
            session_store::ui_store::delete_agent_session_scoped_for_tenant(
                &tenant,
                &session_id,
                Some(&project_id),
            )
        }
    })
    .await?;
    crate::turn_history::remove_history(&tenant, &info.project_id, &info.directory, &info.id)?;
    crate::compaction_checkpoint::remove(&checkpoint_scope(&info.directory), &session_id)
        .await
        .map_err(|error| Error::Runtime(anyhow::anyhow!(error)))?;
    storage::remove(&["share", &session_id]).await.ok();
    remove_messages_and_parts(&session_id).await.ok();
    LOGGER.info(
        "deleted",
        Some(extra([
            ("id", Value::String(info.id.clone())),
            ("projectID", Value::String(info.project_id.clone())),
        ])),
    );
    let _ = bus::publish(event::DELETED, json!({ "info": info }), instance_directory_opt());
    Ok(())
}

pub async fn remove_any<H: LifecycleHost>(session_id: &str) -> Result<(), Error> {
    let _history = super::message::lock_history(session_id).await;
    let tenant = session_store::ui_store::current_tenant_scope();
    let session_id = session_id.to_string();
    let Some(info) = agent_database::run_isolated({
        let tenant = tenant.clone();
        let session_id = session_id.clone();
        move || session_store::ui_store::load_agent_session_any_for_tenant(&tenant, &session_id)
    })
    .await?
    else {
        return Err(Error::Storage(storage::Error::NotFound(storage::NotFoundError {
            message: format!("session not found: {}", session_id),
        })));
    };
    let project_id = info.project_id.clone();
    H::close_hooks(&info.id, std::path::Path::new(&info.directory)).await;
    H::close_mcp(&info.id, std::path::Path::new(&info.directory));
    #[cfg(not(target_arch = "wasm32"))]
    tool_shell::shell::processes::cancel_session(
        &serde_json::to_string(&tenant).expect("tenant serialization"),
        std::path::Path::new(&info.directory),
        &info.id,
    )
    .map_err(Error::Runtime)?;
    agent_database::run_isolated({
        let tenant = tenant.clone();
        let project_id = project_id.clone();
        let session_id = session_id.clone();
        move || {
            session_store::ui_store::delete_agent_session_scoped_for_tenant(
                &tenant,
                &session_id,
                Some(&project_id),
            )
        }
    })
    .await?;
    crate::turn_history::remove_history(&tenant, &info.project_id, &info.directory, &info.id)?;
    crate::compaction_checkpoint::remove(&checkpoint_scope(&info.directory), &session_id)
        .await
        .map_err(|error| Error::Runtime(anyhow::anyhow!(error)))?;
    storage::remove(&["share", &session_id]).await.ok();
    remove_messages_and_parts(&session_id).await.ok();
    LOGGER.info(
        "deleted",
        Some(extra([
            ("id", Value::String(info.id.clone())),
            ("projectID", Value::String(info.project_id.clone())),
        ])),
    );
    let _ = bus::publish(event::DELETED, json!({ "info": info }), instance_directory_opt());
    Ok(())
}

pub async fn remove_archived_locked<H: LifecycleHost>(info: Info) -> Result<(), Error> {
    let tenant = session_store::ui_store::current_tenant_scope();
    H::close_hooks(&info.id, std::path::Path::new(&info.directory)).await;
    H::close_mcp(&info.id, std::path::Path::new(&info.directory));
    #[cfg(not(target_arch = "wasm32"))]
    tool_shell::shell::processes::cancel_session(
        &serde_json::to_string(&tenant).expect("tenant serialization"),
        std::path::Path::new(&info.directory),
        &info.id,
    )
    .map_err(Error::Runtime)?;
    crate::turn_history::remove_history(&tenant, &info.project_id, &info.directory, &info.id)?;
    crate::compaction_checkpoint::remove_strict(&checkpoint_scope(&info.directory), &info.id)
        .await
        .map_err(|error| Error::Runtime(anyhow::anyhow!(error)))?;
    storage::remove(&["share", &info.id]).await?;
    remove_messages_and_parts_strict(&info.id).await?;
    let deleted = agent_database::run_isolated({
        let info = info.clone();
        move || session_store::ui_store::delete_agent_session_strict(&tenant, &info.project_id, &info.id)
    })
    .await??;
    if !deleted {
        return Err(anyhow::anyhow!("session disappeared during archived deletion").into());
    }
    let _ = bus::publish(event::DELETED, json!({ "info": info }), instance_directory_opt());
    Ok(())
}

async fn remove_messages_and_parts_strict(session_id: &str) -> Result<(), Error> {
    for key in storage::list_strict(&["message", session_id]).await? {
        if let Some(message_id) = key.get(2) {
            for prefix in
                [vec!["part", message_id.as_str()], vec!["part", session_id, message_id.as_str()]]
            {
                for part_key in storage::list_strict(&prefix).await? {
                    let refs = part_key.iter().map(String::as_str).collect::<Vec<_>>();
                    storage::remove(&refs).await?;
                }
            }
            super::message::remove_message(session_id, message_id).await?;
        }
    }
    Ok(())
}

async fn remove_messages_and_parts(session_id: &str) -> Result<(), Error> {
    let mut msg_keys = storage::list(&["message", session_id]).await?;
    msg_keys.sort();
    for key in msg_keys {
        if key.len() < 3 {
            continue;
        }
        let message_id = key[2].clone();
        let part_keys = storage::list(&["part", &message_id]).await?;
        for pkey in part_keys {
            if pkey.len() < 3 {
                continue;
            }
            let part_id = pkey[2].clone();
            super::message::remove_part(session_id, &message_id, &part_id).await.ok();
        }
        super::message::remove_message(session_id, &message_id).await.ok();
    }
    Ok(())
}

fn extra<const N: usize>(pairs: [(&'static str, Value); N]) -> Map<String, Value> {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    m
}

pub trait LifecycleHost: Send + Sync + 'static {
    fn home() -> std::path::PathBuf;
    fn version() -> String;
    fn close_hooks(id: &str, directory: &std::path::Path) -> impl std::future::Future<Output = ()> + Send;
    fn close_mcp(id: &str, directory: &std::path::Path);
}
fn checkpoint_scope(directory: &str) -> String {
    crate::compaction_checkpoint::scope_for_directory(&session_store::ui_store::current_tenant_scope(), directory)
}
async fn project_fork<H: LifecycleHost>(info: &mut Info) -> anyhow::Result<()> {
    info.fork_execution_started = if info.source_slug().starts_with("turn-fork-") {
        crate::fork_execution::load_scoped(H::home(), session_store::ui_store::current_tenant_scope(), &info.project_id, &info.id).await?.map(|state| state.started)
    } else { None };
    Ok(())
}

#[cfg(test)]
#[path = "session_lifecycle_tests.rs"]
mod session_lifecycle_tests;
