pub fn channels_config_saved(
    state: &mut crate::state::ChannelsSettingsState,
    error: Option<String>,
) {
    state.save_error = error;
}
