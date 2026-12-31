use desktop_session::message::chat::input::editor_actions::handle_markdown_block_editor_action;
use iced::widget::text_editor;
#[test]
fn markdown_block_editor_ignores_edit_actions_and_applies_navigation_actions() {
    let mut editors = std::collections::HashMap::new();
    let block_key = desktop_chat_view::message_view::markdown::markdown_block_key(3, 4, 5);
    editors.insert(block_key, text_editor::Content::with_text("markdown block"));

    handle_markdown_block_editor_action(
        &mut editors,
        block_key,
        text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
            " changed".to_string(),
        ))),
    );
    assert_eq!(editors[&block_key].text(), "markdown block");

    handle_markdown_block_editor_action(&mut editors, block_key, text_editor::Action::SelectAll);
    assert_eq!(
        editors.get(&block_key).and_then(text_editor::Content::selection).as_deref(),
        Some("markdown block")
    );

    handle_markdown_block_editor_action(
        &mut editors,
        desktop_chat_view::message_view::markdown::markdown_block_key(9, 9, 9),
        text_editor::Action::SelectAll,
    );
}

#[test]
fn editor_actions_tests_module_is_wired() {
    assert!(module_path!().ends_with("editor_actions_tests"));
}

#[test]
fn agent_edit_ordinary_keystrokes_update_content_incrementally_without_rebuild() {
    use crate::input_panel::input_editor::AgentEdit;
    use crate::input_panel::input_editor::agent_tags::{
        content_rebuilds, reset_perf_counters, sync_content,
    };
    use iced::widget::text_editor::{Action, Edit, Motion};
    use session_ui_types::{CollaborationDraft, CollaborationDraftSnapshot};

    let mut draft = CollaborationDraft::default();
    let mut content = text_editor::Content::new();
    sync_content(&draft, &mut content);
    reset_perf_counters();

    for ch in ['h', 'e', 'l', 'l', 'o'] {
        AgentEdit::Action(Action::Edit(Edit::Insert(ch))).apply(&mut draft, &mut content).unwrap();
    }
    AgentEdit::Action(Action::Edit(Edit::Enter)).apply(&mut draft, &mut content).unwrap();
    AgentEdit::Action(Action::Edit(Edit::Paste(std::sync::Arc::new("world!".into()))))
        .apply(&mut draft, &mut content)
        .unwrap();
    AgentEdit::Action(Action::Edit(Edit::Backspace)).apply(&mut draft, &mut content).unwrap();
    AgentEdit::Action(Action::Move(Motion::Left)).apply(&mut draft, &mut content).unwrap();
    AgentEdit::Action(Action::Edit(Edit::Delete)).apply(&mut draft, &mut content).unwrap();

    assert_eq!(content.text(), "hello\nworl");
    assert_eq!(draft.body(), "hello\nworl");
    assert_eq!(
        content_rebuilds(),
        0,
        "ordinary typing/enter/paste/backspace/delete must preserve text_editor::Content shaping cache"
    );

    // Atomic mention deletion removes multiple chars at once and cleanly falls back to sync.
    let body = "看 @Neon 吧";
    let mut tagged = CollaborationDraft::restore(CollaborationDraftSnapshot {
        body: body.into(),
        mentions: serde_json::from_value(serde_json::json!([{
            "key": "reviewer", "label": "@Neon", "start": "看 ".len(), "end": "看 @Neon".len()
        }]))
        .unwrap(),
        selection: "看 @Neon".len().."看 @Neon".len(),
        workbench: Default::default(),
        unresolved: vec![],
    })
    .unwrap();
    let mut tagged_content = text_editor::Content::new();
    sync_content(&tagged, &mut tagged_content);
    reset_perf_counters();

    AgentEdit::Action(Action::Edit(Edit::Backspace))
        .apply(&mut tagged, &mut tagged_content)
        .unwrap();
    assert_eq!(tagged_content.text(), "看  吧");
    assert_eq!(tagged.body(), "看  吧");
    assert_eq!(content_rebuilds(), 1);
}

#[test]
fn model_catalog_paginates_large_provider_when_query_is_empty() {
    use crate::input_panel::model_views::{
        self, Action, ModelPopoverInput, reset_large_provider_limits,
    };
    use desktop_settings_providers::state::{
        ModelSettingsState, ModelSummary, ProviderModelsSummary,
    };
    use iced::advanced::widget::Tree;

    fn count_nodes(tree: &Tree) -> usize {
        1 + tree.children.iter().map(count_nodes).sum::<usize>()
    }

    reset_large_provider_limits();
    let models: Vec<ModelSummary> = (0..150)
        .map(|i| ModelSummary {
            id: format!("model-{i:03}"),
            name: format!("Model {i:03}"),
            enabled: true,
            toolcall: true,
            attachment: false,
            context_limit: 128_000,
            detail: serde_json::json!({}),
        })
        .collect();
    let mut settings = ModelSettingsState {
        providers: vec![ProviderModelsSummary {
            id: "openai".to_owned(),
            name: "OpenAI".to_owned(),
            models,
        }],
        ..ModelSettingsState::default()
    };

    let paginated = model_views::model_popover_content(
        ModelPopoverInput {
            settings: &settings,
            i18n: desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            cli_local: false,
            started: false,
            can_select: true,
            is_acp: false,
        },
        "",
        iced::widget::Space::new().into(),
        None,
        std::convert::identity::<Action>,
    );
    let paginated_nodes = count_nodes(&Tree::new(paginated.as_widget()));
    drop(paginated);

    // Query matching all 150 models bypasses pagination and mounts the full matched list.
    settings.query = "Model".to_owned();
    let full = model_views::model_popover_content(
        ModelPopoverInput {
            settings: &settings,
            i18n: desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
            cli_local: false,
            started: false,
            can_select: true,
            is_acp: false,
        },
        "",
        iced::widget::Space::new().into(),
        None,
        std::convert::identity::<Action>,
    );
    let full_nodes = count_nodes(&Tree::new(full.as_widget()));
    drop(full);

    assert!(
        paginated_nodes * 2 < full_nodes,
        "large provider with empty query must mount far fewer widgets ({paginated_nodes}) than all 150 models ({full_nodes})"
    );
}
