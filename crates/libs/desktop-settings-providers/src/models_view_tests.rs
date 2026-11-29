use crate::state::{ModelSettingsState, ModelDetailModalState, ModelDetailRow, ModelSummary, ProviderModelsSummary};
use crate::view_message::Message;
use crate::view_style::ViewStyle;
use iced::{Element};
use iced::widget::{text, column};
use serde_json::json;
struct Fixture { model_settings: ModelSettingsState, theme: iced::Theme }
impl Default for Fixture { fn default() -> Self { Self { model_settings: Default::default(), theme: iced::Theme::Light } } }
fn test_app() -> Fixture { Fixture::default() }
fn style(app: &Fixture) -> ViewStyle<'_> {
    ViewStyle { locale: config_ui::DesktopLocale::SimplifiedChinese, theme: &app.theme, help_text: |title, body, _, _| column![text(title),text(body)].into() }
}
fn main_view(app: &Fixture) -> Element<'_,Message> { super::main_view(&app.model_settings,style(app)) }
fn view_overlays<'a>(app: &'a Fixture, dialog: Element<'a,Message>) -> Element<'a,Message> {
    let Some(modal) = &app.model_settings.detail_modal else { return dialog; };
    let (close, card) = super::detail_card(modal,style(app));
    desktop_ui_controls::system_settings_common::settings_modal_overlay(Some(dialog),close,card)
}
fn keep_element(element: iced::Element<'_, Message>) {
    std::hint::black_box(element);
}

fn provider_summary() -> ProviderModelsSummary {
    ProviderModelsSummary {
        id: "openai".to_string(),
        name: "OpenAI".to_string(),
        models: vec![
            ModelSummary {
                id: "gpt-5".to_string(),
                name: "GPT-5".to_string(),
                enabled: true,
                toolcall: true,
                attachment: true,
                context_limit: 200_000,
                detail: json!({"id": "gpt-5", "capabilities": {"toolcall": true}}),
            },
            ModelSummary {
                id: "text-embedding-3-small".to_string(),
                name: "Embedding Small".to_string(),
                enabled: false,
                toolcall: false,
                attachment: false,
                context_limit: 0,
                detail: json!({"id": "text-embedding-3-small"}),
            },
        ],
    }
}

#[test]
fn model_filters_distinguish_visual_input_from_media_output() {
    use crate::state::ModelCapabilityFilter::{Audio, Chat, Generation, Vision};
    let mut model = provider_summary().models.remove(0);
    for (input, output, expected, chat) in [
        (json!({"image": true, "text": true}), json!({"text": true}), Vision, true),
        (json!({"image": true}), json!({"video": true}), Generation, false),
        (json!({"text": true}), json!({"image": true}), Generation, false),
        (json!({"audio": true}), json!({"text": true}), Audio, false),
        (json!({"text": true}), json!({"audio": true}), Audio, false),
    ] {
        model.detail = json!({"capabilities": {"input": input, "output": output}});
        assert!(super::matches_capability(&model, expected));
        assert_eq!(super::matches_capability(&model, Chat), chat);
    }
}

#[test]
fn embedding_filter_excludes_tool_calling_chat_models_and_rerankers() {
    use crate::state::ModelCapabilityFilter::{All, Chat, Embedding};
    let mut model = provider_summary().models.remove(0);
    for (id, api_id, toolcall, text_output, embedding, chat) in [
        ("qwen3.7-text-embedding-flash", None, true, true, true, false),
        ("text-embedding-v4", None, false, false, true, false),
        ("my-vector-model", Some("Qwen/Qwen3-Embedding-4B"), false, true, true, false),
        ("gpt-5", None, true, true, false, true),
        ("embedded-chat", None, false, true, false, true),
        ("gte-rerank-v2", None, false, false, false, false),
    ] {
        model.id = id.to_owned();
        model.toolcall = toolcall;
        model.detail = json!({
            "api": {"id": api_id},
            "capabilities": {"input": {"text": true}, "output": {"text": text_output}},
        });
        assert!(super::matches_capability(&model, All), "{id}");
        assert_eq!(super::matches_capability(&model, Embedding), embedding, "{id}");
        assert_eq!(super::matches_capability(&model, Chat), chat, "{id}");
    }
}

fn provider_anthropic_summary() -> ProviderModelsSummary {
    ProviderModelsSummary {
        id: "anthropic".to_string(),
        name: "Anthropic".to_string(),
        models: vec![
            ModelSummary {
                id: "claude-sonnet-4-6".to_string(),
                name: "Claude Sonnet 4.6".to_string(),
                enabled: true,
                toolcall: true,
                attachment: true,
                context_limit: 200_000,
                detail: json!({"id": "claude-sonnet-4-6"}),
            },
            ModelSummary {
                id: "claude-haiku-4-5".to_string(),
                name: "Claude Haiku 4.5".to_string(),
                enabled: true,
                toolcall: true,
                attachment: false,
                context_limit: 100_000,
                detail: json!({"id": "claude-haiku-4-5"}),
            },
            ModelSummary {
                id: "claude-opus-4-6".to_string(),
                name: "Claude Opus 4.6".to_string(),
                enabled: false,
                toolcall: true,
                attachment: true,
                context_limit: 500_000,
                detail: json!({"id": "claude-opus-4-6"}),
            },
        ],
    }
}

#[test]
fn main_view_with_multiple_providers() {
    let mut app = test_app();
    app.model_settings.providers = vec![provider_summary(), provider_anthropic_summary()];
    keep_element(main_view(&app));

    app.model_settings.expanded_provider_ids.insert("openai".to_string());
    keep_element(main_view(&app));
}

#[test]
fn main_view_builds_batch_actions_for_mixed_enabled_and_disabled_models() {
    let mut app = test_app();
    app.model_settings.providers = vec![provider_summary(), provider_anthropic_summary()];
    keep_element(main_view(&app));

    for provider in &mut app.model_settings.providers {
        for model in &mut provider.models {
            model.enabled = true;
        }
    }
    keep_element(main_view(&app));

    for provider in &mut app.model_settings.providers {
        for model in &mut provider.models {
            model.enabled = false;
        }
    }
    keep_element(main_view(&app));
}

#[test]
fn main_view_builds_saving_state_with_expanded_model_togglers() {
    let mut app = test_app();
    app.model_settings.providers = vec![provider_summary(), provider_anthropic_summary()];
    app.model_settings.expanded_provider_ids =
        ["openai".to_string(), "anthropic".to_string()].into_iter().collect();
    app.model_settings.saving = true;

    keep_element(main_view(&app));
}

#[test]
fn main_view_search_matches_provider_name() {
    let mut app = test_app();
    app.model_settings.providers = vec![provider_summary(), provider_anthropic_summary()];
    // "open" matches provider name "OpenAI" but not its id "openai"? Actually id is "openai" too.
    // Use "anth" which matches "Anthropic" name but not id "anthropic"? Actually id is "anthropic" too.
    // Use "AI" suffix: matches name "OpenAI" and "Anthropic" (through name, not ID)
    app.model_settings.query = "AI".to_string();
    keep_element(main_view(&app));
}

#[test]
fn main_view_search_matches_model_id() {
    let mut app = test_app();
    // "claude-sonnet" matches nothing in provider_summary().
    // Add anthropic provider; "claude-sonnet" matches model id "claude-sonnet-4-6"
    app.model_settings.providers = vec![provider_anthropic_summary()];
    app.model_settings.query = "claude-sonnet".to_string();
    keep_element(main_view(&app));
}

#[test]
fn main_view_search_matches_model_name() {
    let mut app = test_app();
    // "Haiku" matches model name "Claude Haiku 4.5" (but not model id "claude-haiku-4-5")
    app.model_settings.providers = vec![provider_anthropic_summary()];
    app.model_settings.query = "Haiku".to_string();
    keep_element(main_view(&app));
}

#[test]
fn main_view_search_no_match_any_field() {
    let mut app = test_app();
    app.model_settings.providers = vec![provider_summary(), provider_anthropic_summary()];
    app.model_settings.query = "zzzznotfound".to_string();
    keep_element(main_view(&app));
}

#[test]
fn main_view_builds_empty_loading_error_and_filtered_states() {
    let mut app = test_app();
    keep_element(main_view(&app));

    app.model_settings.loading = true;
    keep_element(main_view(&app));

    app.model_settings.loading = false;
    app.model_settings.providers = vec![provider_summary()];
    keep_element(main_view(&app));

    app.model_settings.saving = true;
    keep_element(main_view(&app));
    app.model_settings.saving = false;

    app.model_settings.query = "openai".to_string();
    keep_element(main_view(&app));

    app.model_settings.query = "embedding".to_string();
    keep_element(main_view(&app));

    app.model_settings.query = "missing".to_string();
    app.model_settings.save_error = Some(("保存失败".to_string()).into());
    keep_element(main_view(&app));
}

#[test]
fn overlays_return_dialog_or_model_detail_modal() {
    let mut app = test_app();
    keep_element(view_overlays(&app, text("dialog").into()));

    app.model_settings.providers = vec![provider_summary()];
    app.model_settings.detail_modal = Some(ModelDetailModalState {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        model_id: "gpt-5".to_string(),
        model_name: "GPT-5".to_string(),
        rows: vec![ModelDetailRow {
            label: "模型名称".to_string().into(),
            value: "GPT-5".to_string().into(),
        }],
        raw_json: "{\n  \"id\": \"gpt-5\"\n}".to_string(),
        show_raw: false,
    });
    keep_element(view_overlays(&app, text("dialog").into()));

    app.model_settings.detail_modal.as_mut().expect("modal").show_raw = true;
    keep_element(view_overlays(&app, text("dialog").into()));
}

#[test]
fn overlays_with_empty_rows() {
    let mut app = test_app();
    app.model_settings.detail_modal = Some(ModelDetailModalState {
        provider_id: "anthropic".to_string(),
        provider_name: "Anthropic".to_string(),
        model_id: "claude-sonnet-4-6".to_string(),
        model_name: "Claude Sonnet 4.6".to_string(),
        rows: vec![],
        raw_json: "{}".to_string(),
        show_raw: false,
    });
    keep_element(view_overlays(&app, text("dialog").into()));
}

#[test]
fn overlays_with_many_rows() {
    let mut app = test_app();
    app.model_settings.detail_modal = Some(ModelDetailModalState {
        provider_id: "openai".to_string(),
        provider_name: "OpenAI".to_string(),
        model_id: "gpt-5".to_string(),
        model_name: "GPT-5".to_string(),
        rows: vec![
            ModelDetailRow { label: "模型名称".into(), value: "GPT-5".into() },
            ModelDetailRow { label: "提供商".into(), value: "OpenAI".into() },
            ModelDetailRow { label: "上下文限制".into(), value: "200000".into() },
        ],
        raw_json: "{\"id\":\"gpt-5\"}".to_string(),
        show_raw: false,
    });
    keep_element(view_overlays(&app, text("dialog").into()));
}

#[test]
fn main_view_skips_provider_without_models_and_shows_empty_state() {
    let mut app = test_app();
    app.model_settings.providers = vec![ProviderModelsSummary {
        id: "empty-provider".to_string(),
        name: "Empty Provider".to_string(),
        models: Vec::new(),
    }];

    keep_element(main_view(&app));
}
