use crate::session_io::{SessionIo, CreateInput};
use session_info::{Info, Error};
use agent_storage as storage;
use ordered_id as id;
use agent_project::instance;
use session_store::ui_store;
use std::sync::LazyLock;
fn instance_directory_opt() -> Option<String> { let d = instance::directory(); if d.is_empty() {None} else {Some(d)} }
fn checkpoint_scope() -> String { crate::compaction_checkpoint::scope_for_directory(&ui_store::current_tenant_scope(), &instance::directory()) }
pub fn forked_title(title: &str) -> String {
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"^(.+) \(fork #(\d+)\)$").unwrap());
    if let Some(caps) = RE.captures(title) {
        let base = caps.get(1).map(|m| m.as_str()).unwrap_or(title);
        let num = caps.get(2).and_then(|m| m.as_str().parse::<u64>().ok()).unwrap_or(0);
        return format!("{} (fork #{})", base, num + 1);
    }
    format!("{} (fork #1)", title)
}

pub async fn fork_with_parent<H: SessionIo>(
    session_id: &str,
    message_id: Option<&str>,
    parent_id: Option<String>,
) -> Result<Info, Error> {
    let original = H::get(session_id).await?;
    let binding =
        crate::binding_store::load_scoped(H::home(), ui_store::current_tenant_scope(), &original.project_id, session_id).await?;
    let title = forked_title(&original.title);
    let directory = instance_directory_opt().unwrap_or_else(|| original.directory.clone());
    let mut msgs = crate::message::messages(session_id, None).await?;
    if let Some(until) = message_id
        && !msgs.iter().any(|msg| msg.info.id() == until) {
            return Err(Error::Storage(storage::Error::NotFound(storage::NotFoundError {
                message: format!("message {until} not found in source thread"),
            })));
        }
    let created = H::create_next(CreateInput {
        parent_id,
        title: Some(title),
        directory,
        permission: original.permission.clone(),
    })
    .await?;
    let _history = crate::message::lock_history(&created.id).await;

    if let Some(binding) = binding {
        crate::binding_store::save_scoped(H::home(), ui_store::current_tenant_scope(), &created.project_id, &created.id, &binding)
            .await?;
    }
    #[cfg(not(target_arch = "wasm32"))]
    ui_store::with_dynamic_tool_store(&original.project_id, |store, scope| store.copy_dynamic_tools(scope, session_id, &created))
        .map_err(Error::Runtime)?;
    msgs.sort_by(|a, b| a.info.id().cmp(b.info.id()));
    let mut id_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    for msg in msgs {
        let reached_target = message_id.is_some_and(|until| msg.info.id() == until);

        let new_id = id::ascending(id::Prefix::Message, None)?;
        id_map.insert(msg.info.id().to_string(), new_id.clone());

        let parent_id = match &msg.info {
            crate::message::Info::Assistant(a) => id_map.get(&a.parent_id).cloned(),
            _ => None,
        };

        let mut cloned_info = msg.info.clone();
        cloned_info.set_session_id(&created.id);
        cloned_info.set_id(&new_id);
        if let Some(parent_id) = parent_id {
            cloned_info.set_parent_id(&parent_id);
        }
        crate::message::update_message(&cloned_info).await?;

        for part in msg.parts {
            let mut new_part = part.clone();
            #[cfg(not(target_arch = "wasm32"))]
            session_store::dynamic_tool_store::interrupt_part(&mut new_part);
            new_part.set_session_id(&created.id);
            new_part.set_message_id(&new_id);
            new_part.set_id(&id::ascending(id::Prefix::Part, None)?);
            crate::message::update_part(&new_part).await?;
        }

        if reached_target {
            break;
        }
    }

    let source_checkpoint_scope = crate::compaction_checkpoint::scope_for_directory(
        &ui_store::current_tenant_scope(),
        &original.directory,
    );
    crate::compaction_checkpoint::copy_scoped(
        &source_checkpoint_scope,
        &checkpoint_scope(),
        session_id,
        &created.id,
        None,
    )
    .await
    .map_err(|error| Error::Runtime(anyhow::anyhow!(error)))?;

    if message_id.is_none() {
        let tenant = ui_store::current_tenant_scope();
        let src_project = original.project_id.clone();
        let dst_project = created.project_id.clone();
        let src_id = session_id.to_owned();
        let dst_id = created.id.clone();
        let dst_title = created.title.clone();
        let dst_created = created.time.created;
        let dst_updated = created.time.updated;
        agent_database::run_isolated(move || -> anyhow::Result<()> {
            if let Some(mut ui_snapshot) = ui_store::load_session_scoped_for_tenant_fallible(
                &tenant,
                &src_id,
                Some(&src_project),
            )? {
                ui_snapshot.id = dst_id;
                ui_snapshot.title = dst_title;
                ui_snapshot.created_ms = dst_created;
                ui_snapshot.updated_ms = dst_updated;
                for mid in &mut ui_snapshot.message_ids {
                    if let Some(old_mid) = mid.as_deref()
                        && let Some(new_mid) = id_map.get(old_mid)
                    {
                        *mid = Some(new_mid.clone());
                    }
                }
                ui_store::save_session_ui_scoped_for_tenant(
                    &tenant,
                    &ui_snapshot,
                    Some(&dst_project),
                    false,
                )?;
            }
            Ok(())
        })
        .await
        .map_err(Error::Runtime)?
        .map_err(Error::Runtime)?;
    }

    Ok(created)
}
