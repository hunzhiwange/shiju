//! 预览编辑器的跨域命令与局部任务映射。
use super::PreviewMessage;
use crate::app::{App, FocusArea, Message};
use iced::Task;
use desktop_editor::preview::editor::{self as domain, Effect};

pub(super) fn toggle_markdown_preview(app: &mut App) -> Task<Message> {
    let Some(path) = app.navigation_tabs.active_preview_path.as_deref() else {
        return Task::none();
    };
    if app.preview_state.preview_messages.contains_key(path) {
        return Task::none();
    }
    let Some(tab) = app.navigation_tabs.preview_tabs.iter_mut().find(|tab| tab.path == path) else {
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
 if let PreviewMessage::EditorEvent(event) = &message
   && let Some(tab) = app.navigation_tabs.preview_tabs.iter_mut().find(|tab| {
      Some(&tab.path) == app.navigation_tabs.active_preview_path.as_ref()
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
   let Some(path) = app.navigation_tabs.active_preview_path.clone() else { return Task::none(); };
   return super::tab::update(app, PreviewMessage::SaveFilePath { path, notify: true });
 }
 if let PreviewMessage::EditorEvent(ref evt) = message {
   if matches!(evt, iced_code_editor::Message::CustomContextMenuAction(_) | iced_code_editor::Message::RevealInFileManager)
       && app.preview_state.editor_popover == Some(crate::app::message::editor::EditorPopover::Actions) {
       app.preview_state.editor_popover = None;
   }
   if let iced_code_editor::Message::CustomContextMenuAction(id) = evt {
     return match id.as_str() {
       desktop_editor::components::editor::APP_CONTEXT_MENU_INSERT_SELECTION => Task::done(Message::Chat(crate::app::message::ChatMessage::InsertSelected)),
       desktop_editor::components::editor::APP_CONTEXT_MENU_INSERT_SELECTION_POSITIONS => Task::done(Message::Chat(crate::app::message::ChatMessage::InsertSelectionPositions)),
       unknown => { tracing::warn!(action_id = unknown, "忽略未知的编辑器自定义右键菜单动作"); Task::none() }
     };
   }
   if matches!(evt, iced_code_editor::Message::RevealInFileManager) {
     if app.navigation_tabs.active_preview_path.as_ref().is_some_and(|path| app.navigation_tabs.preview_tabs.iter().any(|tab| tab.path == *path && tab.read_only)) { return Task::none(); }
     return match app.navigation_tabs.active_preview_path.clone() {
       Some(path) => Task::done(Message::View(crate::app::message::ViewMessage::OpenPathInFinder(path))),
       None => app.show_localized_toast(crate::app::state::ToastKind::Error, "无法在文件管理器中显示：没有活动文件", vec![]),
     };
   }
 }
 if matches!(message, PreviewMessage::ContextMenuOpenForActiveEditor(..)) && app.navigation_tabs.active_preview_path.is_some() {
   super::dismiss_preview_popup_menus(app);
   app.git.git_diff_context_menu = None;
 }
 #[cfg(not(target_arch = "wasm32"))]
 if matches!(message, PreviewMessage::LspToggleDisabled(_)) { app.note_startup_setting_edit("lsp_enabled"); }
 let mut focus_preview = false;
 #[cfg(not(target_arch = "wasm32"))] let mut persist_lsp = None;
 #[cfg(not(target_arch = "wasm32"))] let mut notifications = Vec::new();
 let task = domain::update(
    &mut app.navigation_tabs.active_preview_path,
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
    &mut app.navigation_tabs.preview_tabs,
    #[cfg(not(target_arch = "wasm32"))]
    &mut app.navigation_tabs.project_path,
    &mut app.preview_state.show_preview_context_menu,
    &mut app.preview_state.show_preview_fullscreen_overlay,
    &mut focus_preview,
    #[cfg(not(target_arch = "wasm32"))] &mut persist_lsp,
    message,
 );
 if focus_preview { app.focus_area = FocusArea::Preview; }
 #[cfg(not(target_arch = "wasm32"))]
 for (source, arguments) in notifications { app.push_localized_notification(source, arguments); }
 let project_path = app.navigation_tabs.project_path.clone();
 let task = task.then(move |effect| match effect {
   Effect::Preview(message) => Task::done(Message::Preview(message)),
   Effect::Editor(message) => Task::done(Message::Editor(message)),
   Effect::AutoSave { tab_id, revision } => crate::app::message::after(
     std::time::Duration::from_millis(700),
     Message::PreviewAutoSaveDue { project_path: project_path.clone(), tab_id, revision },
   ),
 });
 #[cfg(not(target_arch = "wasm32"))]
 if let Some(enabled) = persist_lsp {
   return Task::batch([task, crate::app::config::update_system_settings_config_async(move |system| { system.lsp_enabled = enabled; })]);
 }
 task
}
#[cfg(test)] #[path = "editor_tests.rs"] mod editor_tests;
