use super::Session;
pub(crate) fn build_prompt_with_system(
    session: &Session,
    base_system: &str,
    extra_assistant: Option<&str>,
) -> String {
    session_engine::prompting::build_prompt(session, base_system, extra_assistant)
}

pub(crate) fn build_prompt(
    session: &Session,
    model: Option<&str>,
    root: Option<&str>,
    extra_assistant: Option<&str>,
) -> String {
    build_prompt_with_system(session, &crate::session::prompt::system(model, root), extra_assistant)
}
