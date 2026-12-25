use crate::app::{App, Message};
pub(crate) fn render_shared_tool_view<'a>(
    app: &'a App,
    m: usize,
    t: usize,
    raw: &str,
) -> Option<iced::Element<'a, Message>> {
    let input = desktop_chat_tools::tools::tool_renderer::ViewInput {
        card: super::card_adapter::input(app),
        result: desktop_chat_tools::tools::result_input::ResultInput {
            i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            hovered: app.chat_interaction.chat_tool_hovered_idx,
            question_request: app
                .session_state
                .active_session_id
                .as_deref()
                .and_then(|active_id| {
                    app.session_state
                        .question_modal_requests
                        .iter()
                        .find(|req| req.session_id == active_id)
                })
                .or(app.session_state.question_modal_request.as_ref()),
            message_ids: &app.chat_view.chat_message_ids,
        },
        file_filter: &app.input_suggestions.tool_files_filter,
        file_hovered: app.chat_interaction.chat_tool_file_hovered.as_deref(),
    };
    desktop_chat_tools::tools::tool_renderer::view(
        &input,
        m,
        t,
        raw,
        &|title, path, before, after| {
            super::git_diff_view::render_git_diff_content(app, m, t, title, path, before, after)
        },
        || crate::app::components::input_panel::todo_panel::read_todos_for_panel(app),
        super::card_adapter::map,
        super::card_adapter::map_card,
        super::advanced_view::map_message,
    )
}
