#[allow(unused_imports)]
pub(crate) use desktop_chat_tools::tools::git_diff_view::*;
pub(crate) fn render_git_diff_content<'a>(
    app: &'a crate::app::App,
    message: usize,
    tool: usize,
    title: String,
    path: Option<String>,
    before: String,
    after: String,
) -> iced::Element<'a, crate::app::Message> {
    let preview = desktop_git_ui::state::TextDiffPreview::Chat {
        session: app.session_state.active_session_id.clone(),
        message,
        tool,
        file: path.as_ref().unwrap_or(&title).clone(),
    };
    desktop_chat_tools::tools::git_diff_view::render_git_diff_content(
        crate::app::components::git_panel::embedded_custom_text_diff_view(
            app, title, path, before, after, None, preview,
        ),
    )
}
