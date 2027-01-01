use super::{PreviewTab, LspHoverPending};
use iced::Task;
use iced::widget::operation::{focus, scroll_to};
use iced::widget::{Id, scrollable};
use iced_code_editor::{LspDocument, LspEvent, lsp_language_for_path};
use preview_content::path_to_file_uri;
use std::path::Path;
use std::time::Instant;

pub type Notifications = Vec<(&'static str, Vec<desktop_i18n::format::Argument>)>;
use desktop_i18n::editor::set_lsp_status;
pub fn lsp_root_uri_for_preview_path(
    project_path: Option<&str>,
    file_path: &Path,
) -> Option<String> {
    if let Some(project_root) =
        project_path.filter(|project_root| !project_root.trim().is_empty()).map(Path::new)
    {
        return Some(path_to_file_uri(project_root));
    }

    let standalone_root = if file_path.is_dir() { file_path } else { file_path.parent()? };
    Some(path_to_file_uri(standalone_root))
}

pub fn detach_lsp_for_tab(tab: &mut PreviewTab) {
    tab.editor.detach_lsp();

    tab.lsp_server_key = None;

    tab.lsp_uri = None;

    tab.lsp_language_id = None;
}

pub fn sync_lsp_for_path(
    lsp_disabled: &mut bool,
    lsp_manager: &mut Option<desktop_lsp::LspServiceManager>,
    lsp_status: &mut Option<String>,
    lsp_status_message: &mut Option<(String, desktop_i18n::format::Message)>,
    notifications: &mut Notifications,
    preview_tabs: &mut Vec<PreviewTab>,
    project_path: &mut Option<String>,
    path: &str,
) -> bool {
    if (*lsp_disabled) || preview_tabs.iter().any(|tab| tab.path == path && tab.read_only) {
        if let Some(tab) = preview_tabs.iter_mut().find(|tab| tab.path == path) {
            detach_lsp_for_tab(tab);
        }
        return false;
    }

    let path_obj = Path::new(path);

    let Some(tab_index) = preview_tabs.iter().position(|t| t.path == path) else {
        return false;
    };

    let Some(language) = lsp_language_for_path(path_obj) else {
        let tab = &mut (*preview_tabs)[tab_index];
        detach_lsp_for_tab(tab);
        return false;
    };

    let Some(root_uri) = lsp_root_uri_for_preview_path(project_path.as_deref(), path_obj)
    else {
        let tab = &mut (*preview_tabs)[tab_index];
        detach_lsp_for_tab(tab);
        return false;
    };

    let uri = path_to_file_uri(path_obj);

    let res = {
        let tab = &mut (*preview_tabs)[tab_index];
        if tab.lsp_server_key == Some(language.server_key) && tab.editor.has_lsp_attached() {
            tab.editor.lsp_open_document(LspDocument::new(uri.clone(), language.language_id));
            tab.lsp_uri = Some(uri.clone());
            tab.lsp_language_id = Some(language.language_id.to_string());
            true
        } else {
            false
        }
    };
    if res {
        return true;
    }

    let (notify, status, success) = {
        let tab = &mut (*preview_tabs)[tab_index];
        detach_lsp_for_tab(tab);

        let Some(manager) = lsp_manager.as_mut() else {
            return false;
        };
        // Only start the language service required by this editor.
        match manager.get_or_create(language.server_key, &root_uri) {
            Ok(client) => {
                tab.editor.attach_lsp(client, LspDocument::new(uri.clone(), language.language_id));
                tab.editor.set_lsp_auto_flush(true);
                tab.lsp_server_key = Some(language.server_key);
                tab.lsp_uri = Some(uri.clone());
                tab.lsp_language_id = Some(language.language_id.to_string());
                (None, Some(("%s 就绪", vec![language.server_key.into()])), true)
            }
            Err(err) => {
                tab.lsp_server_key = None;
                (Some(err.clone()), Some(("LSP 失败: %s", vec![err.into()])), false)
            }
        }
    };

    if let Some(message) = notify {
        notifications.push(("LSP 启动失败: %s", vec![message.into()]));
    }
    if let Some((source, arguments)) = status {
        set_lsp_status(lsp_status, lsp_status_message, source, arguments);
    } else {
        (*lsp_status) = None;
        (*lsp_status_message) = None;
    }
    success
}

pub fn disable_lsp(
    lsp_disabled: &mut bool,
    lsp_hover_anchor: &mut Option<(String, iced_code_editor::LspPosition)>,
    lsp_hover_hide_deadline: &mut Option<Instant>,
    lsp_hover_pending: &mut Option<super::LspHoverPending>,
    lsp_manager: &mut Option<desktop_lsp::LspServiceManager>,
    lsp_overlay: &mut iced_code_editor::LspOverlayState,
    lsp_overlay_path: &mut Option<String>,
    lsp_progress: &mut std::collections::HashMap<String, std::collections::HashMap<String, super::LspProgress>>,
    lsp_status: &mut Option<String>,
    lsp_status_message: &mut Option<(String, desktop_i18n::format::Message)>,
    preview_tabs: &mut Vec<PreviewTab>,
) {
    (*lsp_disabled) = true;
    clear_lsp_hover(lsp_hover_anchor, lsp_hover_hide_deadline, lsp_hover_pending, lsp_overlay, lsp_overlay_path);
    clear_lsp_completion(lsp_overlay, lsp_overlay_path, false);
    for tab in &mut (*preview_tabs) {
        detach_lsp_for_tab(tab);
    }
    lsp_progress.clear();
    set_lsp_status(lsp_status, lsp_status_message, "LSP 已禁用", vec![]);
    if let Some(manager) = lsp_manager.as_mut() {
        manager.shutdown_all();
    }
}

pub fn enable_lsp(
    active_preview_path: &mut Option<String>,
    lsp_disabled: &mut bool,
    lsp_manager: &mut Option<desktop_lsp::LspServiceManager>,
    lsp_status: &mut Option<String>,
    lsp_status_message: &mut Option<(String, desktop_i18n::format::Message)>,
    notifications: &mut Notifications,
    preview_tabs: &mut Vec<PreviewTab>,
    project_path: &mut Option<String>,
) {
    (*lsp_disabled) = false;
    set_lsp_status(lsp_status, lsp_status_message, "LSP 已启用", vec![]);
    if let Some(path) = active_preview_path.clone() {
        let _ = sync_lsp_for_path(lsp_disabled, lsp_manager, lsp_status, lsp_status_message, notifications, preview_tabs, project_path, &path);
    }
}

pub fn clear_lsp_completion(lsp_overlay: &mut iced_code_editor::LspOverlayState, lsp_overlay_path: &mut Option<String>, suppress: bool) {
    lsp_overlay.all_completions.clear();

    lsp_overlay.completion_items.clear();

    lsp_overlay.completion_filter.clear();

    lsp_overlay.completion_visible = false;

    lsp_overlay.completion_suppressed = suppress;

    lsp_overlay.completion_selected = 0;

    if !lsp_overlay.hover_visible {
        (*lsp_overlay_path) = None;
    }
}

pub fn filter_completions(lsp_overlay: &mut iced_code_editor::LspOverlayState) {
    let filter = lsp_overlay.completion_filter.to_lowercase();
    lsp_overlay.completion_filter = filter.to_lowercase();

    if filter.is_empty() {
        lsp_overlay.completion_items = lsp_overlay.all_completions.clone();
    } else {
        lsp_overlay.completion_items = lsp_overlay
            .all_completions
            .iter()
            .filter(|item| item.to_lowercase().contains(&filter))
            .cloned()
            .collect();
    }

    lsp_overlay.completion_visible = !lsp_overlay.completion_items.is_empty();

    if lsp_overlay.completion_selected >= lsp_overlay.completion_items.len() {
        lsp_overlay.completion_selected =
            lsp_overlay.completion_items.len().saturating_sub(1);
    }
}

pub fn find_word_start(line: &str, cursor_col: usize) -> usize {
    let chars: Vec<char> = line.chars().collect();

    let mut word_start = cursor_col;

    while word_start > 0 {
        let ch = chars.get(word_start - 1).copied().unwrap_or(' ');

        if !ch.is_alphanumeric() && ch != '_' {
            break;
        }

        word_start -= 1;
    }

    word_start
}

pub fn apply_completion(active_preview_path: &mut Option<String>, preview_tabs: &mut Vec<PreviewTab>, completion_text: &str) {
    let Some(path) = active_preview_path.clone() else {
        return;
    };

    if let Some(tab) = preview_tabs.iter_mut().find(|t| t.path.as_str() == path.as_str()) {
        let content = tab.editor.content();
        let (line, col) = tab.editor.cursor_position();

        let line_content = content.lines().nth(line).unwrap_or("");

        let word_start_col = find_word_start(line_content, col);

        let chars_to_delete = col.saturating_sub(word_start_col);

        for _ in 0..chars_to_delete {
            let _ = tab.editor.inner.update(&iced_code_editor::Message::Backspace);
        }

        for ch in completion_text.chars() {
            let _ = tab.editor.inner.update(&iced_code_editor::Message::CharacterInput(ch));
        }
    }
}

pub fn file_uri_to_path(uri: &str) -> Option<String> {
    uri.strip_prefix("file://").map(|path| path.replace("%20", " "))
}

/// Return deferred file jumps and whether the overlay or status changed.
pub fn drain_lsp_events(
    active_preview_path: &mut Option<String>,
    lsp_events: &mut Option<std::sync::mpsc::Receiver<LspEvent>>,
    lsp_hover_anchor: &mut Option<(String, iced_code_editor::LspPosition)>,
    lsp_hover_hide_deadline: &mut Option<Instant>,
    lsp_hover_pending: &mut Option<super::LspHoverPending>,
    lsp_overlay: &mut iced_code_editor::LspOverlayState,
    lsp_overlay_path: &mut Option<String>,
    lsp_progress: &mut std::collections::HashMap<String, std::collections::HashMap<String, super::LspProgress>>,
    lsp_status: &mut Option<String>,
    lsp_status_message: &mut Option<(String, desktop_i18n::format::Message)>,
    notifications: &mut Notifications,
    pending_preview_goto: &mut Option<(String, usize, usize)>,
    preview_tabs: &mut Vec<PreviewTab>,
) -> (Vec<String>, bool) {
    let Some(receiver) = lsp_events.take() else {
        return (Vec::new(), false);
    };

    let mut jump_tasks = Vec::new();
    let mut changed = false;

    loop {
        match receiver.try_recv() {
            Ok(event) => match event {
                LspEvent::Hover { text } => {
                    tracing::debug!(
                        "[LSP HOVER] received Hover event, text.len={}, hover_visible={}",
                        text.len(),
                        lsp_overlay.hover_visible
                    );
                    if text.trim().is_empty() {
                        changed |= lsp_overlay.hover_visible;
                        clear_lsp_hover(lsp_hover_anchor, lsp_hover_hide_deadline, lsp_hover_pending, lsp_overlay, lsp_overlay_path);
                    } else {
                        changed |= !lsp_overlay.hover_visible
                            || lsp_overlay.hover_text.as_ref() != Some(&text)
                            || lsp_overlay_path.as_deref() != active_preview_path.as_deref();
                        lsp_overlay.show_hover(text);
                        (*lsp_hover_hide_deadline) = None;
                        (*lsp_overlay_path) = active_preview_path.clone();
                        tracing::debug!(
                            "[LSP HOVER] show_hover called, hover_visible={}, hover_position={:?}",
                            lsp_overlay.hover_visible,
                            lsp_overlay.hover_position
                        );
                    }
                }
                LspEvent::Completion { items } => {
                    let position = (*active_preview_path)
                        .as_ref()
                        .and_then(|path| {
                            (*preview_tabs)
                                .iter()
                                .find(|t| &t.path == path)
                                .and_then(|tab| tab.editor.cursor_screen_position())
                        })
                        .unwrap_or(iced::Point::new(4.0, 4.0));

                    // A visible replacement may change server-supplied icons or details
                    // even when all displayed labels match.
                    let was_visible = lsp_overlay.completion_visible;
                    lsp_overlay.set_completion_items(items, position);
                    changed |= was_visible || lsp_overlay.completion_visible;

                    if let Some(path) = active_preview_path.clone()
                        && let Some(tab) =
                            preview_tabs.iter().find(|t| t.path.as_str() == path.as_str())
                    {
                        lsp_overlay.completion_position = tab.editor.cursor_screen_position();
                    }

                    if lsp_overlay.completion_visible {
                        (*lsp_overlay_path) = active_preview_path.clone();
                    }
                }
                LspEvent::Definition { uri, range } => {
                    if let Some(path) = file_uri_to_path(&uri) {
                        (*pending_preview_goto) = Some((
                            path.clone(),
                            range.start.line as usize,
                            range.start.character as usize,
                        ));
                        jump_tasks
                            .push(path.clone());
                    }
                }
                LspEvent::Formatting { .. } => {
                    notifications.push(("暂不支持 LSP 格式化", vec![]));
                }
                LspEvent::Diagnostics { .. } => {}
                LspEvent::Progress { token, server_key, title, message, percentage, done } => {
                    if done {
                        if let Some(map) = lsp_progress.get_mut(&server_key) {
                            changed |= map.remove(&token).is_some();
                            if map.is_empty() {
                                lsp_progress.remove(&server_key);
                            }
                        }
                        let previous_status = lsp_status.take();
                        set_lsp_status(
                            lsp_status, lsp_status_message,
                            "%s 就绪",
                            vec![server_key.into()],
                        );
                        changed |= *lsp_status != previous_status;
                    } else {
                        let status = format!("{} {}", server_key, title);
                        let entries = lsp_progress.entry(server_key).or_default();
                        changed |= lsp_status.as_ref() != Some(&status)
                            || entries.get(&token).is_none_or(|old| {
                                old.title != title
                                    || old.message != message
                                    || old.percentage != percentage
                            });
                        (*lsp_status_message) = None;
                        (*lsp_status) = Some(status);
                        entries.insert(token, super::LspProgress { title, message, percentage });
                    }
                }
                LspEvent::Log { server_key: _, message } => {
                    notifications.push(("LSP 日志: %s", vec![message.into()]));
                }
            },
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                (*lsp_events) = Some(receiver);
                break;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                (*lsp_events) = None;
                break;
            }
        }
    }

    (jump_tasks, changed)
}

pub fn focus_hover_overlay<Message: Send + 'static>() -> Task<Message> {
    focus(Id::new("preview_hover_overlay"))
}

pub fn completion_scroll_task<Message: Send + 'static>(selected: usize) -> Task<Message> {
    let scroll_y = selected as f32 * 20.0;

    scroll_to(
        Id::new("preview_completion_scrollable"),
        scrollable::AbsoluteOffset { x: 0.0, y: scroll_y },
    )
}

#[cfg(test)] #[path = "lsp_tests.rs"] mod lsp_tests;

mod hover;
pub use hover::{clear_lsp_hover, process_lsp_hover_timers, handle_lsp_hover_from_mouse};
