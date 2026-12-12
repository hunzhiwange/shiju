pub fn memory_saved(state: &mut crate::state::MemorySettingsState, error: Option<String>) {
    state.save_error = error;
}

pub fn storage_saved(state: &mut crate::state::StorageSettingsState, error: Option<String>) {
    state.save_error = error;
}
