use crate::app::{App, Message, message};
use iced::Element;
#[cfg(test)]
pub(super) fn nav_popup_item_message(parent: &str, name: &str, is_dir: bool) -> Message {
    map_message(desktop_editor::components::preview_panel::view::menus::nav_popup_item_message(parent, name, is_dir), false, None)
}
pub fn build_menu_ui(app: &App) -> Element<'_, Message> {
    let resource = crate::app::resource_tabs::active_file_path(app).is_some();
    let editor = app.preview_state.preview_context_target.as_ref().and_then(|(path, ..)| {
        crate::app::message::preview::tab::documents(app).0.iter()
            .find(|tab| &tab.path == path).map(|tab| &tab.editor)
    });
    desktop_editor::components::preview_panel::view::menus::build_menu_ui(
        app.preview_state.show_preview_context_menu && app.preview_state.preview_context_target.is_some() && app.preview_state.preview_context_menu_pos.is_some(),
        editor.is_some(), desktop_i18n::I18n::new(app.general_settings.desktop_locale), app.preview_state.preview_nav_popup.as_ref(),
    ).map(move |action| map_message(action, resource, editor))
}
fn map_message(
    action: desktop_editor::components::preview_panel::view::MenuMessage,
    resource: bool,
    editor: Option<&desktop_editor::components::editor::Editor>,
) -> Message {
    use desktop_editor::components::preview_panel::view::MenuMessage as Action;
    match action {
        Action::AddNote(target) => {
            let close = Message::Preview(Box::new(message::PreviewMessage::ContextMenuClose));
            let Some(editor) = editor else { return close; };
            Message::Batch(vec![close, crate::app::resource_tabs::add_note(target, editor.note_text())])
        }
        Action::ContextMenuCopy => Message::Preview(Box::new(message::PreviewMessage::ContextMenuCopy)),
        Action::ContextMenuCut => Message::Preview(Box::new(message::PreviewMessage::ContextMenuCut)),
        Action::ContextMenuPaste => Message::Preview(Box::new(message::PreviewMessage::ContextMenuPaste)),
        Action::ContextMenuDelete => Message::Preview(Box::new(message::PreviewMessage::ContextMenuDelete)),
        Action::InsertSelected => Message::Chat(Box::new(message::ChatMessage::InsertSelected)),
        Action::InsertSelectionPositions => Message::Chat(Box::new(message::ChatMessage::InsertSelectionPositions)),
        Action::Navigate { full_path, is_dir } => Message::Batch(vec![
            Message::Preview(Box::new(message::PreviewMessage::CloseNavPopup)),
            if is_dir { Message::Project(Box::new(message::ProjectMessage::ToggleTreeDir(full_path))) }
            else if resource { crate::app::resource_tabs::message(crate::app::resource_tabs::Event::OpenEditorPath(full_path)) }
            else { Message::Preview(Box::new(message::PreviewMessage::Open(full_path))) },
        ]),
    }
}
