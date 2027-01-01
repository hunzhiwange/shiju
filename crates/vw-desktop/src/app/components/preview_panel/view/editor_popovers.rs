use crate::app::{App, Message};
pub(super) fn tools<'a>(app: &'a App, pane: super::Pane<'a>) -> iced::Element<'a, Message> {
    let tab = pane.document();
    let popover = desktop_editor::components::preview_panel::view::editor_popovers::visible_popover(app.preview_state.editor_popover.filter(|_| pane.focused), app.preview_state.show_preview_context_menu, app.preview_state.show_preview_settings, app.preview_state.preview_nav_popup.is_some());
    let markdown_preview = tab
        .filter(|tab| {
            tab.editor.supports_markdown_preview()
                && pane.notice(app, &tab.path).is_none()
        })
        .map(|tab| tab.editor.markdown_preview().is_some());
    desktop_editor::components::preview_panel::view::editor_popovers::tools(
        tab.map(|tab| &tab.editor.inner), tab.is_none_or(|tab| tab.read_only),
        desktop_i18n::I18n::new(app.general_settings.desktop_locale), popover,
        markdown_preview,
        !pane.standalone
            && tab.is_some_and(|tab| !tab.read_only),
    ).map(super::map_editor_view_message)
}
