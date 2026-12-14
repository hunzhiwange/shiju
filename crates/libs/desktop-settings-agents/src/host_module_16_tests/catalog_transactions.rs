//! Catalog transactions and page layout over real domain state.
use super::profile_inputs as inputs;
use super::profile_update::{ProfileFixture, dispatch};
use crate::catalog::CatalogFilter;

fn catalog_config() -> config_aggregate::Config {
    // Wire-shaped catalog fixture: official identities come from the gateway, not CLI detection.
    let mut config: config_aggregate::Config =
        serde_json::from_value(serde_json::json!({})).unwrap();
    for backend in [
        "auggie",
        "claude",
        "codex",
        "codebuddy",
        "goose",
        "vibe",
        "hermes",
        "snow",
        "copilot",
        "cursor",
        "droid",
        "gemini",
        "iflow",
        "kilocode",
        "kimi",
        "kiro",
        "opencode",
        "openclaw",
        "pi",
        "qoder",
        "qwen",
        "trae",
    ] {
        let mut value = serde_json::to_value(config_agent::DelegateAgentConfig::default()).unwrap();
        let fields = serde_json::json!({"builtin":true, "enabled": backend == "codex", "label":backend,
            "runtime":{"kind":"acp","backend":backend}});
        value.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        config.agents.insert(format!("acp-{backend}"), serde_json::from_value(value).unwrap());
    }
    config
}

#[test]
fn employee_agent_is_manageable_in_all_and_official_before_enabling() {
    let key = crate::acp::EMPLOYEE_ACP_PROFILE;
    let mut config = catalog_config();
    config.agents.insert(
        key.into(),
        config_agent::DelegateAgentConfig {
            label: Some("识矩数字员工".into()),
            enabled: false,
            builtin: true,
            runtime: config_agent_profile::AgentRuntime::Acp {
                backend: crate::acp::EMPLOYEE_ACP_BACKEND.into(),
            },
            ..Default::default()
        },
    );
    let mut entries = crate::state::agent_settings_entries_from_config(&config);
    for filter in [CatalogFilter::All, CatalogFilter::Official] {
        let visible = crate::catalog::entries(&entries, filter, "");
        assert_eq!(visible[0].key, crate::state::MAIN_AGENT_KEY);
        assert_eq!(visible[1].key, key);
        let found = crate::catalog::entries(&entries, filter, "识矩数字员工");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, key);
        assert!(found[0].can_disable);
        assert!(!found[0].can_start_session());
    }
    assert!(crate::catalog::entries(&entries, CatalogFilter::Enabled, key).is_empty());
    assert_eq!(crate::catalog::entries(&entries, CatalogFilter::Disabled, key)[0].key, key);
    let employee = entries.iter_mut().find(|entry| entry.key == key).unwrap();
    employee.enabled = true;
    assert_eq!(employee.can_start_session(), !cfg!(target_arch = "wasm32"));
}

#[test]
fn agent_catalog_view_failed_toggle_preserves_snapshot_and_main() {
    use crate::message::AgentsMessage;
    let mut app = ProfileFixture::default();
    app.agents_settings.config_ready = true;
    app.agents_settings.entries =
        crate::state::agent_settings_entries_from_config(&catalog_config());
    dispatch(&mut app, AgentsMessage::CatalogToggle("main".into(), false));
    assert!(!app.agents_settings.catalog_busy);
    dispatch(&mut app, AgentsMessage::CatalogToggle("acp-codex".into(), false));
    assert!(app.agents_settings.catalog_busy);
    dispatch(
        &mut app,
        AgentsMessage::CatalogToggled {
            key: "acp-codex".into(),
            enabled: false,
            result: Err("controlled failure".into()),
        },
    );
    assert!(
        crate::catalog::entries(&app.agents_settings.entries, CatalogFilter::Enabled, "codex")[0]
            .enabled
    );
    dispatch(&mut app, AgentsMessage::CatalogToggle("acp-codex".into(), false));
    dispatch(
        &mut app,
        AgentsMessage::CatalogToggled { key: "acp-codex".into(), enabled: false, result: Ok(()) },
    );
    assert!(
        crate::catalog::entries(&app.agents_settings.entries, CatalogFilter::Enabled, "codex")
            .is_empty()
    );
    assert!(
        !crate::catalog::entries(&app.agents_settings.entries, CatalogFilter::Disabled, "codex")[0]
            .enabled
    );
    assert!(app.agents_settings.entries.iter().find(|entry| entry.key == "main").unwrap().enabled);
}

#[test]
fn agent_catalog_view_copy_keeps_profile_with_new_custom_identity() {
    use crate::message::AgentsMessage;
    let mut app = ProfileFixture::default();
    app.agents_settings.config_ready = true;
    app.agents_settings.entries =
        crate::state::agent_settings_entries_from_config(&catalog_config());
    dispatch(&mut app, AgentsMessage::CatalogQueryChanged("codex".into()));
    dispatch(&mut app, AgentsMessage::CatalogFilterChanged(CatalogFilter::Official));
    assert_eq!(app.agents_settings.catalog_filter, CatalogFilter::Official);
    assert_eq!(app.agents_settings.catalog_query, "codex");
    dispatch(&mut app, AgentsMessage::CatalogCopy("acp-codex".into()));
    let mut copied = serde_json::to_value(&catalog_config().agents["acp-codex"]).unwrap();
    copied["key"] = "custom-fixture".into();
    copied["builtin"] = false.into();
    dispatch(&mut app, AgentsMessage::CatalogCopied(Ok(copied)));
    assert!(!app.agents_settings.catalog_busy);
    assert_eq!(app.agents_settings.selected_agent, "custom-fixture");
    assert_eq!(app.agents_settings.catalog_filter, CatalogFilter::All);
    assert!(app.agents_settings.catalog_query.is_empty());
    let copied =
        crate::catalog::entries(&app.agents_settings.entries, CatalogFilter::All, "custom-fixture")
            [0];
    assert!(!copied.builtin);
    assert!(
        matches!(&copied.runtime, config_agent_profile::AgentRuntime::Acp { backend } if backend == "codex")
    );
    dispatch(&mut app, AgentsMessage::ProfileOpen("acp-codex".into()));
    dispatch(&mut app, AgentsMessage::ProfileRuntimeChanged("claude".into()));
    dispatch(&mut app, AgentsMessage::ProfileDelete);
    assert!(!app.agents_settings.profile_saving);
    assert!(matches!(&app.agents_settings.profile_modal.as_ref().unwrap().runtime,
        config_agent_profile::AgentRuntime::Acp { backend } if backend == "codex"));
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_catalog_view_renders_long_chinese_cards_in_both_themes() {
    use iced::advanced::renderer::Headless;
    use iced::advanced::{Layout, layout, mouse, renderer, widget::Tree};
    use iced::{Color, Font, Pixels, Rectangle, Size, Theme};
    for (theme, name) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        let mut app = ProfileFixture::default();
        app.agents_settings.config_ready = true;
        app.agents_settings.entries =
            crate::state::agent_settings_entries_from_config(&catalog_config());
        app.agents_settings.catalog_filter = CatalogFilter::Official;
        app.agents_settings.entries[0].label = "中文智能体长名称 English".repeat(8);
        app.agents_settings.entries[0].description = "中文长描述，默认配置与运行引擎。".repeat(16);
        app.agents_settings.selected_agent = app.agents_settings.entries[0].key.clone();
        let mut element = inputs::agents(&app);
        let mut renderer =
            <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
                .await
                .unwrap();
        let bounds = Size::new(1400.0, 1000.0);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        element.as_widget().draw(
            &tree,
            &mut renderer,
            &theme,
            &renderer::Style { text_color: theme.palette().text },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &Rectangle::with_size(bounds),
        );
        let pixels = renderer.screenshot(Size::new(1400, 1000), 1.0, Color::TRANSPARENT);
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
        image::save_buffer(
            format!("/tmp/shiju-agent-catalog-{name}.png"),
            &pixels,
            1400,
            1000,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn agent_catalog_keeps_sidebar_and_detail_scrollbar_gutters() {
    use iced::advanced::{layout, renderer::Headless, widget::Tree};
    use iced::{Font, Pixels, Size};
    let mut app = ProfileFixture::default();
    app.agents_settings.config_ready = true;
    app.agents_settings.loading = false;
    app.agents_settings.entries =
        crate::state::agent_settings_entries_from_config(&catalog_config());
    app.agents_settings.catalog_filter = CatalogFilter::Official;
    app.agents_settings
        .entries
        .retain(|entry| matches!(entry.key.as_str(), "acp-claude" | "acp-codex" | "acp-gemini"));
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .unwrap();
    for width in [1100.0, 760.0, 640.0] {
        let mut element = crate::catalog::view(inputs::catalog_input(&app), width);
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, 640.0)),
        );
        let [sidebar, divider, detail] = node.children() else { panic!("expected two panes") };
        assert_eq!(sidebar.bounds().width, (width / 3.0).min(214.0));
        assert!(detail.bounds().x >= sidebar.bounds().width + divider.bounds().width);
        let tabs_scroll = &sidebar.children()[0].children()[1];
        let detail_scroll = &detail.children()[0];
        for scroll in [tabs_scroll, detail_scroll] {
            let content = &scroll.children()[0].children()[0];
            assert_eq!(content.bounds().x, 7.0);
            assert!((content.bounds().width - (scroll.bounds().width - 14.0)).abs() < 0.01);
        }
        assert_eq!(tabs_scroll.children()[0].children()[0].children().len(), 3);
    }
}
