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

    handle_input_editor_action(&mut app, text_editor::Action::Edit(text_editor::Edit::Backspace));
    assert_eq!(app.current_session_runtime().input_editor.text(), "@zebra.rs");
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
        key: "review-team".into(),
        display_name: "审查".into(),
        runtime: "native".into(),
        effective_model: Some("model".into()),
        model_source: vw_api_session::CollaborationModelSource::Default,
        unavailable_reason: None,
    }
}

#[test]
fn picker_hides_unsupported_subagents_and_keeps_model_feedback() {
    use vw_api_session::CollaborationError;

    let mut unsupported = reviewer();
    unsupported.runtime = "acp".into();
    unsupported.unavailable_reason = Some(CollaborationError::InsufficientCapability);
    let mut missing_model = reviewer();
    missing_model.key = "needs-model".into();
    missing_model.unavailable_reason = Some(CollaborationError::MissingModel);
    let mut supported = reviewer();
    supported.runtime = "acp".into();
    supported.key = "supported".into();
    let mut agents = vec![unsupported, missing_model.clone(), supported.clone()];
    super::file_search::retain_picker_agents(&mut agents);
    assert_eq!(agents, vec![supported, missing_model]);
}

fn pending(app: &App) -> MentionRequest {
    current_menu(app).unwrap().0.clone()
}

fn deliver(app: &mut App, request: MentionRequest) {
    handle_mention(app, MentionEvent::Loaded(request, MentionCatalog::Ready(vec![reviewer()])));
}

#[cfg(not(target_arch = "wasm32"))]
fn pick(app: &mut App, action: desktop_session::message::chat::input::popovers::MentionModelEvent) {
    let request = pending(app);
    let generation = app.input_suggestions.mention_picker.as_ref().unwrap().generation;
    handle_mention(app, MentionEvent::Model(request, generation, action));
}

fn confirm_project_agent(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use desktop_session::message::chat::input::popovers::MentionModelEvent as Model;
        let before = app.current_session_runtime().input_editor.text();
        pick(app, Model::Mode(0));
        pick(app, Model::Confirm);
        pick(app, Model::FixedModel);
        assert_eq!(app.current_session_runtime().input_editor.text(), before);
        pick(app, Model::Confirm);
    }
    assert!(app.input_suggestions.mention_picker.is_none());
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
    confirm_project_agent(&mut app);
    assert!(!app.input_suggestions.show_file_search);
    paste(&mut app, " 再让@".into());
    let request = pending(&app);
    deliver(&mut app, request);
    press(&mut app, Named::Enter);
    confirm_project_agent(&mut app);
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
    assert_eq!(snapshot.mentions[0].key, "review-team");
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
    confirm_project_agent(&mut second);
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
    confirm_project_agent(&mut app);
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
        MentionEvent::Choose(request, MentionChoice::Agent("review-team".into())),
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
    for suffix in ["", "后面的文字"] {
        app.current_session_runtime_mut().tool_selector.clear_manual_context_selection();
        set_input_text(&mut app, &format!("run {suffix}"));
        let position = text_editor::Position { line: 0, column: 4 };
        app.current_session_runtime_mut().input_editor.move_to(text_editor::Cursor {
            position,
            selection: None,
        });
        paste(&mut app, "@lint".into());
        let request = pending(&app);
        handle_mention(&mut app, MentionEvent::Loaded(request, MentionCatalog::Denied));
        press(&mut app, Named::Enter);
        let runtime = app.current_session_runtime_ref().unwrap();
        assert!(runtime.tool_selector.is_manual_skill_selected("lint"));
        assert_eq!(runtime.input_editor.text(), format!("run {suffix}"));
        assert_eq!(runtime.input_editor.cursor().position, position);
        assert_eq!(
            runtime.tool_selector.context_position(
                &desktop_chat_tools::state::ManualContextItem::Skill("lint".into())
            ),
            Some((4, 0)),
        );
        assert!(runtime.collaboration.mentions().is_empty());
    }
}

#[test]
fn mention_uses_role_icon_and_preserves_the_sentence_after_the_caret() {
    use desktop_assets::assets::Icon;
    use desktop_session::message::chat::input::popovers::MentionChoice;

    let mut app = collab_app();
    set_input_text(&mut app, "请检查这里");
    let position = text_editor::Position { line: 0, column: "请".len() };
    app.current_session_runtime_mut()
        .input_editor
        .move_to(text_editor::Cursor { position, selection: None });
    paste(&mut app, "@rev".into());
    let request = pending(&app);
    deliver(&mut app, request);
    let (_, catalog) = current_menu(&app).unwrap();
    let row = super::file_search::rows(&app, catalog)
        .into_iter()
        .find(|row| row.choice == Some(MentionChoice::Agent("review-team".into())))
        .unwrap();
    assert_eq!(row.icon, Some(Icon::Robot));
    assert!(row.label.starts_with("@审查"));
    press(&mut app, Named::Tab);
    confirm_project_agent(&mut app);
    let runtime = app.current_session_runtime_ref().unwrap();
    assert_eq!(runtime.input_editor.text(), "请@审查检查这里");
    assert_eq!(runtime.collaboration.mentions()[0].end, "请@审查".len());
}

#[test]
fn mention_menu_omits_unsupported_rows_even_for_an_unfiltered_catalog() {
    let app = collab_app();
    let mut agents = vec![reviewer()];
    for (key, runtime) in [
        ("acp-antigravity", "acp"),
        ("acp-claude", "acp"),
        ("acp-copilot", "acp"),
        ("acp-employee", "employee"),
    ] {
        agents.push(vw_api_session::CollaborationAgent {
            key: key.into(),
            runtime: runtime.into(),
            unavailable_reason: Some(vw_api_session::CollaborationError::InsufficientCapability),
            ..reviewer()
        });
    }
    let rows = super::file_search::rows(&app, &MentionCatalog::Ready(agents));
    let labels: Vec<_> = rows
        .iter()
        .skip(1)
        .take_while(|row| row.icon.is_some())
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(labels, ["@审查 · review-team"]);
}

#[test]
fn mention_menu_includes_authorized_builtin_workers_even_when_their_labels_change() {
    use desktop_session::message::chat::input::popovers::MentionChoice;
    let mut app = collab_app();
    paste(&mut app, "@".into());
    let request = pending(&app);
    let mut agents: Vec<_> = ["coder", "explore", "researcher", "reviewer"]
        .into_iter()
        .map(|key| vw_api_session::CollaborationAgent { key: key.into(), ..reviewer() })
        .collect();
    agents.push(reviewer());
    handle_mention(&mut app, MentionEvent::Loaded(request, MentionCatalog::Ready(agents)));
    let rows = super::file_search::rows(&app, current_menu(&app).unwrap().1);
    let keys: Vec<_> = rows
        .iter()
        .filter_map(|row| match &row.choice {
            Some(MentionChoice::Agent(key)) => Some(key.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(keys, ["coder", "explore", "researcher", "reviewer", "review-team"]);
    press(&mut app, Named::Enter);
    confirm_project_agent(&mut app);
    assert_eq!(app.current_session_runtime().collaboration.mentions()[0].key, "coder");
}

#[test]
fn disabled_office_agent_is_visible_but_cannot_be_inserted_from_settings() {
    use desktop_session::message::chat::input::popovers::MentionChoice;
    let mut app = collab_app();
    let entry = app.agents_settings.entries.iter_mut().find(|e| e.key == "office-ppt").unwrap();
    entry.enabled = false;
    paste(&mut app, "@office-ppt".into());
    let request = pending(&app);
    deliver(&mut app, request.clone());
    let rows = super::file_search::rows(&app, current_menu(&app).unwrap().1);
    let ppt =
        rows.iter().find(|row| row.label.contains("office-ppt") && row.icon.is_some()).unwrap();
    assert!(ppt.choice.is_none());
    handle_mention(
        &mut app,
        MentionEvent::Choose(request, MentionChoice::Agent("office-ppt".into())),
    );
    assert_eq!(app.current_session_runtime().input_editor.text(), "@office-ppt");
}

#[test]
fn mention_menu_uses_one_project_catalog_for_all_agent_runtimes() {
    use crate::app::subagents::collaboration::card;
    use desktop_session::message::chat::input::popovers::MentionChoice;
    use desktop_session::message::chat::lifecycle::{begin_request, prepare_request};
    use desktop_session::message::chat::send_input::{SendInputEffect, prepare_send_input};

    let mut app = collab_app();
    paste(&mut app, "@".into());
    let request = pending(&app);
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let loading = super::file_search::rows(&app, current_menu(&app).unwrap().1);
    assert!(loading.iter().any(|row| row.label == i18n.__("文件")));

    let acp = vw_api_session::CollaborationAgent {
        key: "nova".into(),
        display_name: "Nova".into(),
        runtime: "acp".into(),
        ..reviewer()
    };
    handle_mention(
        &mut app,
        MentionEvent::Loaded(request, MentionCatalog::Ready(vec![reviewer(), acp])),
    );
    let rows = super::file_search::rows(&app, current_menu(&app).unwrap().1);
    assert_eq!(rows[0].label, i18n.__("智能体"));
    for (row, key) in rows[1..3].iter().zip(["review-team", "nova"]) {
        assert_eq!(row.choice, Some(MentionChoice::Agent(key.into())));
        assert_eq!(row.detail.as_deref(), Some("model"));
    }
    assert!(rows[3..].iter().any(|row| row.label == i18n.__("文件")));
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::Enter);
    confirm_project_agent(&mut app);
    let state = app.current_session_runtime_ref().unwrap();
    assert_eq!(state.collaboration.mentions()[0].key, "nova");
    assert!(state.collaboration.workbench().is_empty());

    paste(&mut app, " 检查代码".into());
    let SendInputEffect::Send(item) = prepare_send_input(
        app.current_session_runtime_mut(),
        &mut vec![],
        Some("/workspace/tree".into()),
        None,
        false,
        crate::app::state::ChatSendBehavior::Queue,
        1,
    ) else {
        panic!("a single menu mention must start a main session turn");
    };
    let send = item.collaboration.as_ref().unwrap();
    assert_eq!(send.mode, vw_api_session::CollaborationMode::Plan);
    assert_eq!(send.draft.mentions[0].key, "nova");
    assert!(send.draft.workbench.is_empty());
    assert!(item.acp_agent.is_none());
    assert!(send.uses_main_session());
    let item = super::orchestration::main_turn(&app, item);
    assert!(item.collaboration.is_none());
    assert_eq!(item.agent.as_deref(), Some(crate::app::state::MAIN_AGENT_KEY));
    assert!(item.query.starts_with("@Nova 检查代码"));
    assert!(item.query.contains("AgentTool"));
    assert!(item.query.contains(r#""key":"nova""#));
    assert!(!item.query.contains("shiju-cli-workbench"));

    let mut chat = vec![];
    let mut ids = vec![];
    let runtime = app.current_session_runtime_mut();
    let prepared = prepare_request(runtime, item, &mut chat, &mut ids, 1);
    assert!(prepared.item.collaboration.is_none());
    begin_request(
        runtime,
        prepared.item,
        1,
        "local".into(),
        prepared.request_query,
        prepared.request_history,
        prepared.is_draft,
        1,
        false,
    );
    app.chat_view.chat = chat;
    app.chat_view.chat_message_ids = ids;
    assert!(card(&app, 0).is_none());
    assert!(card(&app, 1).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[path = "file_search/picker_tests.rs"]
mod picker_tests;

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn refreshing_mentions_preserves_existing_task_shortcut_targets() {
    use session_ui_types::{WorkbenchRuntime as Runtime, WorkbenchTarget};
    for runtime in [
        Runtime::ClientAcp { backend: "nova".into(), model: None },
        Runtime::NativeAcp { backend: "nova".into(), selection: None },
        Runtime::Tui,
    ] {
        let mut app = collab_app();
        let target = WorkbenchTarget {
            project: "project".into(),
            directory: "/workspace/tree".into(),
            runtime,
        };
        let state = app.current_session_runtime_mut();
        state.collaboration.insert_workbench("nova", "Nova", target.clone()).unwrap();
        desktop_chat_input::input_panel::input_editor::agent_tags::sync_content(
            &state.collaboration,
            &mut state.input_editor,
        );
        paste(&mut app, " 检查代码 @".into());
        let request = pending(&app);
        deliver(&mut app, request);
        let state = app.current_session_runtime_ref().unwrap();
        assert_eq!(state.collaboration.workbench().get(&0), Some(&target));
        assert!(state.collaboration.unresolved().is_empty());
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn workbench_mentions_start_one_main_turn_with_the_original_context() {
    use crate::app::message::{ChatMessage, chat::session};
    use session_ui_types::{WorkbenchRuntime, WorkbenchTarget};
    for mixed in [false, true] {
        let mut app = collab_app();
        app.workspace_state.project_id = Some("project".into());
        app.session_state.files = vec!["spec.md".into()];
        let state = app.current_session_runtime_mut();
        state.model = "vendor/parent".into();
        state.tool_selector.select_manual_skill("writing");
        let draft = &mut state.collaboration;
        draft
            .insert_workbench(
                "acp-codex",
                "Codex CLI",
                WorkbenchTarget {
                    project: "project".into(),
                    directory: "/workspace/tree".into(),
                    runtime: WorkbenchRuntime::ClientAcp {
                        backend: "codex".into(),
                        model: Some("vendor/writer".into()),
                    },
                },
            )
            .unwrap();
        draft.paste(" 写小说").unwrap();
        if mixed {
            draft.paste(" 再请").unwrap();
            draft.insert_agent(&reviewer()).unwrap();
            draft.paste(" 复核").unwrap();
        }
        desktop_chat_input::input_panel::input_editor::agent_tags::sync_content(
            draft,
            &mut state.input_editor,
        );
        let sequence = draft.begin_send_check();
        let draft = draft.snapshot();
        let scope = super::file_search::scope(&app, sequence);
        let checked = ChatMessage::CollaborationChecked {
            scope,
            draft: draft.clone(),
            files: app.session_state.files.clone(),
            result: Ok(()),
        };
        session::update(&mut app, checked);
        let state = app.current_session_runtime_ref().unwrap();
        let request = state.request_lifecycle.active_agent_request.as_ref().unwrap();
        assert_eq!(request.agent.as_deref(), Some(crate::app::state::MAIN_AGENT_KEY));
        assert_eq!(request.model.as_deref(), Some("vendor/parent"));
        assert!(request.acp_agent.is_none() && request.collaboration.is_none());
        assert!(request.query.starts_with(&draft.body));
        assert!(request.query.contains("shiju-cli-workbench"));
        assert!(request.query.contains("writing"));
        assert!(request.query.contains("vendor/writer"));
        assert!(request.query.contains("session-model"));
        assert_eq!(request.query.matches("acp-codex").count(), 1);
        assert_eq!(request.query.contains("review-team"), mixed);
        assert_eq!(request.query.matches("[DOCUMENT:spec.md]").count(), 1);
        assert_eq!(app.chat_view.chat.len(), 2);
        assert!(state.request_lifecycle.queue.is_empty());
    }
}

#[test]
fn only_explicit_collaboration_waits_for_a_gateway_run() {
    use crate::app::message::{ChatMessage, chat::session};
    use crate::app::subagents::collaboration::card;

    for explicit in [false, true] {
        let mut app = collab_app();
        app.workspace_state.project_id = Some("project".into());
        let state = app.current_session_runtime_mut();
        state.model = "vendor/parent".into();
        let draft = &mut state.collaboration;
        if explicit {
            draft.paste("/collab ").unwrap();
        }
        let role = vw_api_session::CollaborationAgent {
            key: "explore".into(),
            display_name: "代码探索".into(),
            ..reviewer()
        };
        draft.insert_agent(&role).unwrap();
        draft.paste("你是十二").unwrap();
        desktop_chat_input::input_panel::input_editor::agent_tags::sync_content(
            draft,
            &mut state.input_editor,
        );
        let sequence = draft.begin_send_check();
        let draft = draft.snapshot();
        let checked = ChatMessage::CollaborationChecked {
            scope: super::file_search::scope(&app, sequence),
            draft: draft.clone(),
            files: vec![],
            result: Ok(()),
        };
        session::update(&mut app, checked);
        let state = app.current_session_runtime_ref().unwrap();
        let request = state.request_lifecycle.active_agent_request.as_ref().unwrap();
        assert_eq!(request.collaboration.is_some(), explicit);
        assert_eq!(card(&app, 0).is_some(), explicit);
        assert!(request.query.starts_with(&draft.body));
        if let Some(send) = &request.collaboration {
            assert!(send.new_parent);
            assert!(send.intent().validate().is_ok());
        } else {
            assert!(request.query.contains("AgentTool"));
            assert!(request.query.contains(r#""key":"explore""#));
        }
    }
}

#[test]
fn stale_mention_confirmation_does_not_consume_the_edited_draft() {
    use crate::app::message::{ChatMessage, chat::session};
    let mut app = collab_app();
    let state = app.current_session_runtime_mut();
    state.model = "vendor/parent".into();
    state.collaboration.insert_agent(&reviewer()).unwrap();
    state.collaboration.paste(" 检查").unwrap();
    desktop_chat_input::input_panel::input_editor::agent_tags::sync_content(
        &state.collaboration,
        &mut state.input_editor,
    );
    let sequence = state.collaboration.begin_send_check();
    let draft = state.collaboration.snapshot();
    let scope = super::file_search::scope(&app, sequence);
    paste(&mut app, "第二版".into());
    session::update(
        &mut app,
        ChatMessage::CollaborationChecked { scope, draft, files: vec![], result: Ok(()) },
    );
    let state = app.current_session_runtime_ref().unwrap();
    assert_eq!(state.input_editor.text(), "@审查 检查第二版");
    assert_eq!(state.collaboration.mentions()[0].key, "review-team");
    assert!(!state.request_lifecycle.is_requesting);
}
