pub fn observability_saved(
    state: &mut crate::state::ObservabilitySettingsState,
    error: Option<String>,
) {
    state.save_error = error;
}

pub fn multimodal_saved(state: &mut crate::state::MultimodalSettingsState, error: Option<String>) {
    state.save_error = error;
}

pub fn hooks_saved(state: &mut crate::state::HooksSettingsState, error: Option<String>) {
    state.save_error = error;
}
