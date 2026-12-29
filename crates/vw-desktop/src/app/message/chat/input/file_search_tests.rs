#![allow(unused_must_use)]

use super::file_search::{
    handle_file_search_navigate_down, handle_file_search_navigate_up,
    handle_file_search_select_current, handle_input_area_drag_drop, handle_input_editor_action,
    handle_remove_file_reference,
};
use crate::app::{App, FocusArea};
use iced::widget::text_editor;
use std::sync::Arc;

fn paste(app: &mut App, value: String) -> iced::Task<crate::app::Message> {
    handle_input_editor_action(
        app,
        text_editor::Action::Edit(text_editor::Edit::Paste(Arc::new(value))),
    )
}

fn test_app() -> App {
    App::new().0
}

fn set_input_text(app: &mut App, text: &str) {
    let runtime = app.current_session_runtime_mut();
    runtime.input_editor = text_editor::Content::with_text(text);
    runtime.input_editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
}

#[test]
fn app_ranked_file_search_results_use_refreshed_cache() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.input_suggestions.file_search_query = "main".to_string();
    app.set_file_index("/workspace", vec!["src/main.rs".to_string(), "src/lib.rs".to_string()]);

    let entries = app.cached_file_search_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "src/main.rs");
}

#[test]
fn accepting_while_search_is_waiting_uses_the_current_query() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.set_file_index("/workspace", vec!["apple.rs".into(), "zebra.rs".into()]);

    paste(&mut app, "@zebra".into());
    assert!(app.input_suggestions.file_search_waiting());
    assert_eq!(app.cached_file_search_entries()[0].path, "apple.rs");

    handle_file_search_select_current(&mut app);

    assert_eq!(app.current_session_runtime().input_editor.text(), "@zebra.rs ");
    assert!(!app.input_suggestions.show_file_search);
}







#[test]
fn file_search_navigation_clamps_to_available_results() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.input_suggestions.file_search_query = "src".to_string();
    app.set_file_index(
        "/workspace",
        vec!["src/a.rs".to_string(), "src/b.rs".to_string(), "src/c.rs".to_string()],
    );

    handle_file_search_navigate_down(&mut app);
    handle_file_search_navigate_down(&mut app);
    assert_eq!(app.input_suggestions.file_search_selected_index, 2);

    handle_file_search_navigate_down(&mut app);
    assert_eq!(app.input_suggestions.file_search_selected_index, 3);

    handle_file_search_navigate_up(&mut app);
    assert_eq!(app.input_suggestions.file_search_selected_index, 2);

    app.input_suggestions.file_search_query = "missing".to_string();
    app.refresh_file_search_cache();
    app.input_suggestions.file_search_selected_index = 0;
    handle_file_search_navigate_down(&mut app);
    handle_file_search_navigate_up(&mut app);
    assert_eq!(app.input_suggestions.file_search_selected_index, 0);
}







#[test]
fn selecting_current_file_search_result_uses_selected_index() {
    let mut app = test_app();
    app.navigation_tabs.project_path = Some("/workspace".to_string());
    app.input_suggestions.file_search_query = "src".to_string();
    app.set_file_index("/workspace", vec!["src/a.rs".to_string(), "src/b.rs".to_string()]);
    set_input_text(&mut app, "@s");
    app.input_suggestions.file_search_selected_index = 1;

    handle_file_search_select_current(&mut app);

    assert!(app.current_session_runtime().input_editor.text().starts_with("@src/"));

    app.input_suggestions.file_search_selected_index = 999;
    let previous = app.current_session_runtime().input_editor.text();
    handle_file_search_select_current(&mut app);
    assert_eq!(app.current_session_runtime().input_editor.text(), previous);
}





#[test]
fn input_area_drag_drop_inserts_mentions_and_clears_state() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file_path = temp.path().join("main.rs");
    std::fs::write(&file_path, "fn main() {}").expect("write temp file");

    let mut app = test_app();
    app.navigation_tabs.project_path = Some(temp.path().to_string_lossy().to_string());
    app.file_tree_interaction.pending_drop_file_paths = vec![file_path.to_string_lossy().to_string()];
    app.file_tree_interaction.pending_drop_file_position = Some((9, 2));
    app.file_tree_interaction.input_drop_hovered = true;

    handle_input_area_drag_drop(&mut app);

    assert_eq!(app.current_session_runtime().input_editor.text(), "@main.rs:9:2 ");
    assert!(app.file_tree_interaction.pending_drop_file_paths.is_empty());
    assert_eq!(app.file_tree_interaction.pending_drop_file_position, None);
    assert!(!app.file_tree_interaction.input_drop_hovered);
    assert_eq!(app.focus_area, FocusArea::None);
}

#[test]
fn input_area_drag_drop_clears_empty_pending_drop_without_inserting() {
    let mut app = test_app();
    app.file_tree_interaction.pending_drop_file_paths.clear();
    app.file_tree_interaction.pending_drop_file_position = Some((1, 1));
    app.file_tree_interaction.input_drop_hovered = true;

    handle_input_area_drag_drop(&mut app);

    assert_eq!(app.current_session_runtime().input_editor.text(), "");
    assert_eq!(app.file_tree_interaction.pending_drop_file_position, None);
    assert!(!app.file_tree_interaction.input_drop_hovered);
}

#[test]
fn input_area_drag_drop_prefers_active_drag_paths_over_pending_paths() {
    let mut app = test_app();
    app.file_tree_interaction.dragging_file_paths = vec!["dragged.rs".to_string()];
    app.file_tree_interaction.dragging_file_position = Some((3, 7));
    app.file_tree_interaction.pending_drop_file_paths = vec!["pending.rs".to_string()];
    app.file_tree_interaction.pending_drop_file_position = Some((8, 9));

    handle_input_area_drag_drop(&mut app);

    assert_eq!(app.current_session_runtime().input_editor.text(), "@dragged.rs:3:7 ");
    assert!(app.file_tree_interaction.dragging_file_paths.is_empty());
    assert_eq!(app.file_tree_interaction.dragging_file_position, None);
    assert!(app.file_tree_interaction.pending_drop_file_paths.is_empty());
    assert_eq!(app.file_tree_interaction.pending_drop_file_position, None);
}

#[test]
fn input_area_drag_drop_ignores_single_position_for_multiple_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let file_path = temp.path().join("main.rs");
    let directory_path = temp.path().join("assets");
    std::fs::write(&file_path, "fn main() {}").expect("write temp file");
    std::fs::create_dir(&directory_path).expect("create temp directory");

    let mut app = test_app();
    app.navigation_tabs.project_path = Some(temp.path().to_string_lossy().to_string());
    app.file_tree_interaction.pending_drop_file_paths =
        vec![file_path.to_string_lossy().to_string(), directory_path.to_string_lossy().to_string()];
    app.file_tree_interaction.pending_drop_file_position = Some((9, 2));

    handle_input_area_drag_drop(&mut app);

    assert_eq!(app.current_session_runtime().input_editor.text(), "@main.rs @assets/ ");
    assert!(app.file_tree_interaction.pending_drop_file_paths.is_empty());
    assert_eq!(app.file_tree_interaction.pending_drop_file_position, None);
}



#[test]
fn remove_file_reference_clears_host_hover() {
    let mut app = test_app();
    set_input_text(&mut app, "read @src/main.rs and @tests/input.rs");
    app.input_suggestions.file_ref_hovered_index = Some(2);
    handle_remove_file_reference(&mut app, "src/main.rs".to_string());
    assert_eq!(app.input_suggestions.file_ref_hovered_index, None);
}

#[test]
fn editor_actions_clear_host_focus() {
    let mut app = test_app();
    paste(&mut app, "@src".into());
    assert_eq!(app.focus_area, FocusArea::None);
}

use super::file_search::{current_menu, handle_mention};
use desktop_session::message::chat::input::popovers::{
    MentionCatalog, MentionEvent, MentionRequest,
};
use iced::keyboard::key::Named;

fn collab_app() -> App {
    let mut app = test_app();
    app.main_window_id = Some(iced::window::Id::unique());
    app.navigation_tabs.project_path = Some("/workspace".into());
    app.current_session_runtime_mut().open_draft("/workspace".into(), "/workspace/tree".into());
    app.set_file_index("/workspace", vec!["审查".into()]);
    app
}

fn reviewer() -> vw_api_session::CollaborationAgent {
    vw_api_session::CollaborationAgent {
        key: "reviewer".into(),
        display_name: "审查".into(),
        runtime: "native".into(),
        effective_model: Some("model".into()),
        model_source: vw_api_session::CollaborationModelSource::Default,
        unavailable_reason: None,
    }
}

fn pending(app: &App) -> MentionRequest {
    current_menu(app).unwrap().0.clone()
}

fn deliver(app: &mut App, request: MentionRequest) {
    handle_mention(app, MentionEvent::Loaded(request, MentionCatalog::Ready(vec![reviewer()])));
}

fn press(app: &mut App, named: Named) {
    use desktop_chat_input::input_panel::{
        input_editor::{EditorState, binding_from_key_press},
        slice_message::Message as Local,
    };
    use iced::keyboard::{
        Key, Modifiers,
        key::{Code, Physical},
    };
    let state = EditorState {
        show_slash_palette: false,
        show_file_search: app.input_suggestions.show_file_search,
        input_editor_id: app.session_state.input_editor_id.clone(),
        i18n: desktop_i18n::I18n::new(app.general_settings.desktop_locale),
        placeholder: "",
        context_menu_position: None,
        context_menu_open: false,
    };
    let key = Key::Named(named);
    let binding = binding_from_key_press(
        &state,
        text_editor::KeyPress {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Code(Code::KeyA),
            modifiers: Modifiers::empty(),
            text: None,
            status: text_editor::Status::Focused { is_hovered: false },
        },
    );
    use super::ChatMessage;
    let msg = match binding {
        Some(text_editor::Binding::Custom(Local::FileSearchInputChanged(s))) => {
            ChatMessage::FileSearchInputChanged(s)
        }
        Some(text_editor::Binding::Custom(Local::FileSearchSelectCurrent)) => {
            ChatMessage::FileSearchSelectCurrent
        }
        Some(text_editor::Binding::Custom(Local::FileSearchNavigateDown)) => {
            ChatMessage::FileSearchNavigateDown
        }
        _ => panic!("menu key escaped to the chat editor"),
    };
    super::super::update(app, msg);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert!(!runtime.request_lifecycle.is_requesting);
    assert!(runtime.request_lifecycle.queue.is_empty());
    assert_eq!(runtime.request_lifecycle.submit_anim, 0);
}

#[test]
fn collab_21_ime_commit_and_keyboard_distinguish_same_name_file_and_agent() {
    let mut app = collab_app();
    paste(&mut app, "让@".into());
    let request = pending(&app);
    assert_eq!(request.directory, "/workspace/tree");
    deliver(&mut app, request);
    // The tagged editor emits one Paste for an IME commit.
    paste(&mut app, "审查".into());
    assert!(app.current_session_runtime().collaboration.mentions().is_empty());
    press(&mut app, Named::Tab);
    assert!(!app.input_suggestions.show_file_search);
    paste(&mut app, " 再让@".into());
    let request = pending(&app);
    deliver(&mut app, request);
    press(&mut app, Named::Enter);
    paste(&mut app, " @审查".into());
    let request = pending(&app);
    deliver(&mut app, request);
    app.refresh_file_search_cache();
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::Enter);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.input_editor.text(), "让@审查 再让@审查 @审查 ");
    let snapshot = runtime.draft.unwrap().collaboration;
    assert_eq!(snapshot.mentions.len(), 2);
    assert_eq!(snapshot.mentions[0].key, "reviewer");
    assert!(snapshot.mentions[0].end < snapshot.mentions[1].start);
    handle_remove_file_reference(&mut app, "审查".into());
    assert_eq!(app.current_session_runtime().input_editor.text(), "让@审查 再让@审查 ");
}

#[test]
fn collab_21_escape_retry_and_stale_results_are_scoped() {
    let mut first = collab_app();
    let mut second = collab_app();
    paste(&mut first, "@".into());
    paste(&mut second, "@".into());
    let old = pending(&first);
    let other = pending(&second);
    deliver(&mut second, MentionRequest { sequence: other.sequence, ..old.clone() });
    assert!(matches!(current_menu(&second).unwrap().1, MentionCatalog::Loading));
    press(&mut first, Named::Escape);
    deliver(&mut first, old.clone());
    assert!(current_menu(&first).is_none());
    assert_eq!(first.current_session_runtime().input_editor.text(), "@");
    paste(&mut first, "审".into());
    let latest = pending(&first);
    deliver(&mut first, old);
    for changed in [
        MentionRequest { account: latest.account + 1, ..latest.clone() },
        MentionRequest { project: Some("other".into()), ..latest.clone() },
        MentionRequest { session: Some("other".into()), ..latest.clone() },
        MentionRequest { directory: "/other".into(), ..latest.clone() },
    ] {
        deliver(&mut first, changed);
        assert!(matches!(current_menu(&first).unwrap().1, MentionCatalog::Loading));
    }
    handle_mention(&mut first, MentionEvent::Loaded(latest.clone(), MentionCatalog::Failed));
    press(&mut first, Named::Enter);
    assert_ne!(pending(&first).sequence, latest.sequence);
    deliver(&mut first, latest);
    assert!(matches!(current_menu(&first).unwrap().1, MentionCatalog::Loading));
    deliver(&mut second, other);
    press(&mut second, Named::Enter);
    assert_eq!(second.current_session_runtime().collaboration.mentions().len(), 1);
    assert!(first.current_session_runtime().collaboration.mentions().is_empty());
}

#[test]
fn collab_21_switch_restores_binding_and_revocation_requires_reselection() {
    let mut app = collab_app();
    paste(&mut app, "@".into());
    let request = pending(&app);
    deliver(&mut app, request);
    press(&mut app, Named::Enter);
    app.session_state.active_session_id = Some("other".into());
    paste(&mut app, "@审查".into());
    assert!(app.current_session_runtime().collaboration.mentions().is_empty());
    press(&mut app, Named::Escape);
    app.session_state.active_session_id = None;
    assert_eq!(app.current_session_runtime().collaboration.mentions().len(), 1);
    paste(&mut app, " @".into());
    let request = pending(&app);
    handle_mention(&mut app, MentionEvent::Loaded(request, MentionCatalog::Ready(vec![])));
    let runtime = app.current_session_runtime();
    assert!(runtime.collaboration.mentions().is_empty());
    assert_eq!(runtime.collaboration.unresolved(), &[0.."@审查".len()]);
    assert_eq!(runtime.input_editor.text(), "@审查 @");
}

#[test]
fn collab_21_disabled_agent_cannot_be_selected_and_file_stays_available() {
    use desktop_session::message::chat::input::popovers::MentionChoice;
    let mut app = collab_app();
    paste(&mut app, "@".into());
    let request = pending(&app);
    let mut agent = reviewer();
    agent.unavailable_reason = Some(vw_api_session::CollaborationError::Denied);
    handle_mention(
        &mut app,
        MentionEvent::Loaded(request.clone(), MentionCatalog::Ready(vec![agent])),
    );
    handle_mention(
        &mut app,
        MentionEvent::Choose(request, MentionChoice::Agent("reviewer".into())),
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "@");
    press(&mut app, Named::Enter);
    let runtime = app.current_session_runtime();
    assert_eq!(runtime.input_editor.text(), "@审查 ");
    assert!(runtime.collaboration.mentions().is_empty());
}

#[test]
fn collab_21_skill_uses_manual_selection_without_binding_or_send() {
    use crate::app::state::{SkillsCatalogItem, SkillsCatalogKind};
    let mut app = collab_app();
    app.skills_settings.catalog = vec![SkillsCatalogItem {
        id: "lint".into(),
        title: "Lint".into(),
        description: String::new(),
        kind: SkillsCatalogKind::Personal,
        resource_count: 0,
        installed: true,
        enabled: true,
        source: "test".into(),
        source_path: None,
    }];
    paste(&mut app, "run @lint".into());
    let request = pending(&app);
    handle_mention(&mut app, MentionEvent::Loaded(request, MentionCatalog::Denied));
    press(&mut app, Named::Enter);
    let runtime = app.current_session_runtime();
    assert!(runtime.tool_selector.is_manual_skill_selected("lint"));
    assert_eq!(runtime.input_editor.text(), "run ");
    assert!(runtime.collaboration.mentions().is_empty());
}
