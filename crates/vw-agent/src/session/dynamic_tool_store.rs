use anyhow::Result;
pub use session_store::dynamic_tool_store::{
    PersistedDynamicTools, PersistentToolPolicy, interrupt_part, rebind,
};

pub(crate) fn load_scoped(
    project_id: &str,
    session_id: &str,
) -> Result<Option<PersistedDynamicTools>> {
    super::ui_store::with_dynamic_tool_store(project_id, |store, scope| {
        store.load_dynamic_tools(scope, session_id)
    })
}

pub(crate) fn copy_scoped(
    project_id: &str,
    source: &str,
    target: &super::session::Info,
) -> Result<()> {
    super::ui_store::with_dynamic_tool_store(project_id, |store, scope| {
        store.copy_dynamic_tools(scope, source, target)
    })
}
