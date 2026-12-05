// 验证预览顶层消息分派及弹出菜单的统一清理。

#[test]
fn test_module_is_wired() {
    let module = module_path!();

    assert!(module.ends_with("tests"));
}

// 宿主契约：核对 App 字段投影及 update 的消息/任务接线。
#[test]
fn update_routes_search_message_without_side_effects() {
    let mut app = crate::app::App::new().0;
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = super::update(&mut app, super::PreviewMessage::SearchNext);

    assert_eq!(app.navigation_tabs.active_preview_path.as_deref(), Some("/tmp/a.txt"));
}

// 宿主契约：核对 App 字段投影及 Select, update 的消息/任务接线。
#[test]
fn update_routes_tab_message_to_tab_handler() {
    let mut app = crate::app::App::new().0;
    app.navigation_tabs.active_preview_path = Some("/tmp/a.txt".to_string());

    let _ = super::update(&mut app, super::PreviewMessage::Select(String::new()));

    assert!(app.navigation_tabs.active_preview_path.is_none());
}

// 宿主契约：核对 App 字段投影及 update 的消息/任务接线。
#[test]
fn update_routes_editor_message_to_editor_handler() {
    let mut app = crate::app::App::new().0;
    app.preview_state.show_preview_fullscreen_overlay = false;

    let _ = super::update(&mut app, super::PreviewMessage::FullscreenOverlayEntered);

    assert!(app.preview_state.show_preview_fullscreen_overlay);
}

#[cfg(not(target_arch = "wasm32"))]
// 宿主契约：核对 App 字段投影及 update 的消息/任务接线。
#[test]
fn update_routes_editor_mouse_message_to_editor_handler() {
    let mut app = crate::app::App::new().0;
    app.navigation_tabs.active_preview_path = Some("/tmp/a.rs".to_string());
    app.preview_state.lsp_overlay_path = Some("/tmp/a.rs".to_string());
    app.preview_state.lsp_hover_hide_deadline = Some(std::time::Instant::now());

    let _ = super::update(&mut app, super::PreviewMessage::EditorMouseEntered);

    assert!(app.preview_state.lsp_hover_hide_deadline.is_none());
}

#[cfg(not(target_arch = "wasm32"))]
// 宿主契约：核对 App 字段投影及 update 的消息/任务接线。
#[test]
fn update_routes_lsp_message_to_editor_handler() {
    let mut app = crate::app::App::new().0;
    app.preview_state.lsp_overlay.all_completions = vec!["item".to_string()];
    app.preview_state.lsp_overlay.completion_items = vec!["item".to_string()];
    app.preview_state.lsp_overlay.completion_visible = true;

    let _ = super::update(&mut app, super::PreviewMessage::LspCompletionClosed);

    assert!(app.preview_state.lsp_overlay.all_completions.is_empty());
    assert!(app.preview_state.lsp_overlay.completion_items.is_empty());
    assert!(!app.preview_state.lsp_overlay.completion_visible);
}

#[cfg(not(target_arch = "wasm32"))]
// 宿主契约：核对 App 字段投影及 tick_lsp 的消息/任务接线。
#[test]
fn tick_lsp_routes_to_lsp_tick_when_disabled() {
    let mut app = crate::app::App::new().0;
    app.preview_state.lsp_disabled = true;
    let initial_spinner_frame = app.spinner_frame;

    let _ = super::tick_lsp(&mut app);

    assert_eq!(app.spinner_frame, initial_spinner_frame.wrapping_add(1));
}
