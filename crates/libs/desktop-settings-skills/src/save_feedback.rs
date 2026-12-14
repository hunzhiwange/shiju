pub fn skills_saved(state: &mut crate::update::state::State, error: Option<String>) {
    state.save_error = error;
}
