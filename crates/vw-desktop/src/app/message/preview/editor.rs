use super::PreviewMessage;
use crate::app::{App, FocusArea, Message};
use iced::Task;
use desktop_editor::preview::editor::{self as domain, Effect};
use super::tab::{current_project, document_slots, documents};
#[cfg(not(target_arch = "wasm32"))]
use super::tab::active_document;

pub(super) fn toggle_markdown_preview(app: &mut App) -> Task<Message> {
    let Some(path) = documents(app).1 else {
        return Task::none();
    };
    if super::tab::notice(app, path).is_some() {
        return Task::none();
    }
    let resource = crate::app::resource_tabs::active_file_path(app).map(str::to_owned);
    let (tabs, active) = document_slots(&mut app.navigation_tabs, resource.as_deref());
    let Some(tab) = tabs.iter_mut().find(|tab| Some(&tab.path) == active.as_ref()) else {
        return Task::none();
    };
    if tab.editor.supports_markdown_preview() {
        tab.editor.toggle_markdown_preview();
        if app.focus_area == FocusArea::Preview && tab.editor.markdown_preview().is_some() {
            app.focus_area = FocusArea::None;
        }
        app.preview_state.editor_popover = None;
        super::dismiss_preview_popup_menus(app);
    }
    Task::none()
}

pub fn update(app: &mut App, message: PreviewMessage) -> Task<Message> {
 let resource = crate::app::resource_tabs::active_file_path(app).map(str::to_owned);
 #[cfg(not(target_arch = "wasm32"))]
 let mut editor_root = active_document(app).and_then(|tab| tab.standalone_project_root.clone())
    .or_else(|| app.navigation_tabs.project_path.clone());
 let project_path = current_project(app).map(str::to_owned);
 let (tabs, active) = document_slots(&mut app.navigation_tabs, resource.as_deref());
 if let PreviewMessage::EditorEvent(event) = &message
   && let Some(tab) = tabs.iter_mut().find(|tab| {
      Some(&tab.path) == active.as_ref()
         && tab.editor.markdown_preview().is_some()
   })
 {
   if matches!(
      event,
      iced_code_editor::Message::GotoPosition(..) | iced_code_editor::Message::OpenGotoLine
   ) {
      tab.editor.close_markdown_preview();
   } else {
      return Task::none();
   }
 }
 if matches!(&message, PreviewMessage::EditorEvent(iced_code_editor::Message::Paste(text)) if text.is_empty()) {
   return super::super::editor::update(app, super::super::editor::EditorMessage::Paste);
 }
 if matches!(&message, PreviewMessage::EditorEvent(iced_code_editor::Message::WriteRequested)) {
   let Some(path) = active.clone() else { return Task::none(); };
   return super::tab::update(app, PreviewMessage::SaveFilePath { path, notify: true });
 }
 if let PreviewMessage::EditorEvent(ref evt) = message {
   if matches!(evt, iced_code_editor::Message::CustomContextMenuAction(_) | iced_code_editor::Message::RevealInFileManager)
       && app.preview_state.editor_popover == Some(crate::app::message::editor::EditorPopover::Actions) {
       app.preview_state.editor_popover = None;
   }
   if let iced_code_editor::Message::CustomContextMenuAction(id) = evt {
     if let Some(target) = desktop_ui_controls::text_editor_context_menu::NoteTarget::from_editor_action(id) {
       let Some(tab) = tabs.iter().find(|tab| Some(&tab.path) == active.as_ref()) else {
         return Task::none();
       };
       return Task::done(crate::app::resource_tabs::add_note(target, tab.editor.note_text()));
     }
     return match id.as_str() {
       desktop_editor::components::editor::APP_CONTEXT_MENU_INSERT_SELECTION => Task::done(Message::Chat(Box::new(crate::app::message::ChatMessage::InsertSelected))),
       desktop_editor::components::editor::APP_CONTEXT_MENU_INSERT_SELECTION_POSITIONS => Task::done(Message::Chat(Box::new(crate::app::message::ChatMessage::InsertSelectionPositions))),
       unknown => { tracing::warn!(action_id = unknown, "忽略未知的编辑器自定义右键菜单动作"); Task::none() }
     };
   }
   if matches!(evt, iced_code_editor::Message::RevealInFileManager) {
     if active.as_ref().is_some_and(|path| tabs.iter().any(|tab| tab.path == *path && tab.read_only)) { return Task::none(); }
     return match active.clone() {
       Some(path) => Task::done(Message::View(Box::new(crate::app::message::ViewMessage::OpenPathInFinder(path)))),
       None => app.show_localized_toast(crate::app::state::ToastKind::Error, "无法在文件管理器中显示：没有活动文件", vec![]),
     };
   }
 }
 if matches!(message, PreviewMessage::ContextMenuOpenForActiveEditor(..)) && active.is_some() {
   super::dismiss_preview_popup_menus(app);
   app.git.git_diff_context_menu = None;
 }
 #[cfg(not(target_arch = "wasm32"))]
 if matches!(message, PreviewMessage::LspToggleDisabled(_)) { app.note_startup_setting_edit("lsp_enabled"); }
 let mut focus_preview = false;
 #[cfg(not(target_arch = "wasm32"))] let mut persist_lsp = None;
 #[cfg(not(target_arch = "wasm32"))] let mut notifications = Vec::new();
 let (tabs, active) = document_slots(&mut app.navigation_tabs, resource.as_deref());
 let task = domain::update(
    active,
    &mut app.cursor_position,
    &mut app.preview_state.editor_popover,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_applying_completion,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_disabled,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_hover_anchor,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_hover_hide_deadline,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_hover_pending,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.lsp_manager,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_overlay,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_overlay_path,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_progress,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_status,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.lsp_status_message,
    #[cfg(not(target_arch = "wasm32"))]
    &mut notifications,
    &mut app.preview_state.preview_auto_save_mode,
    &mut app.preview_state.preview_context_menu_pos,
    &mut app.preview_state.preview_context_target,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.preview_state.preview_nav_popup,
    tabs,
    #[cfg(not(target_arch = "wasm32"))]
    &mut editor_root,
    &mut app.preview_state.show_preview_context_menu,
    &mut app.preview_state.show_preview_fullscreen_overlay,
    &mut focus_preview,
    #[cfg(not(target_arch = "wasm32"))] &mut persist_lsp,
    message,
 );
 if focus_preview { app.focus_area = FocusArea::Preview; }
 #[cfg(not(target_arch = "wasm32"))]
 for (source, arguments) in notifications { app.push_localized_notification(source, arguments); }
 let task = task.then(move |effect| match effect {
   Effect::Preview(message) => Task::done(Message::Preview(Box::new(message))),
   Effect::Editor(message) => Task::done(Message::Editor(Box::new(message))),
   Effect::AutoSave { tab_id, revision } => crate::app::message::after(
     std::time::Duration::from_millis(700),
     Message::PreviewAutoSaveDue { project_path: project_path.clone(), tab_id: Box::new(tab_id), revision },
   ),
 });
 #[cfg(not(target_arch = "wasm32"))]
 if let Some(enabled) = persist_lsp {
   return Task::batch([task, crate::app::config::update_system_settings_config_async(move |system| { system.lsp_enabled = enabled; })]);
 }
 task
}
#[cfg(test)] #[path = "editor_tests.rs"] mod editor_tests;
