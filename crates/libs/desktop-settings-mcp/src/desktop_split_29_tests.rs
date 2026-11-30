// 验证 MCP 服务配置、传输字段与覆盖项的精确校验。
// 测试夹具围绕目标分支构造可控状态；跨模块行为由对应集成测试负责。

use crate::configuration_update::{update, Message as McpMessage};
use crate::state::{State, McpSettingsTab, McpNewServerState, McpNewServerTransport};
use iced::widget::text_editor;
use serde_json::json;

fn app() -> State {
    State::default()
}

// 数据边界：覆盖规范化、默认值以及相关状态字段的既定规则。
// 这里固定可观察结果，避免依赖处理过程中的临时实现细节。
#[test]
fn loaded_message_populates_servers_and_overrides_or_reports_invalid_servers() {
    let mut app = app();
    app.loading = true;
    app.save_error = Some("old".to_string());
    let config = json!({
        "mcpServers": [{"name": "local", "command": "npx"}],
        "mcpServerOverrides": [{"name": "local", "enabled": false}]
    });

    let _ = update(&mut app, McpMessage::Loaded(Ok(config)));

    assert!(!app.loading);
    assert_eq!(app.server_count, 1);
    assert_eq!(app.runtime_overrides.len(), 1);
    assert!(app.editor.text().contains("local"));
    assert_eq!(app.save_error, None);

    let _ =
        update(&mut app, McpMessage::Loaded(Ok(json!({"mcpServers": {}}))));
    assert_eq!(app.server_count, 0);
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|value| { value.contains("mcpServers in global config") })
    );
}

#[test]
fn input_preview_and_format_messages_apply_local_state_transitions() {
    let mut app = app();
    app.save_error = Some("old".to_string());
    app.status_message = Some("saved".to_string());

    let _ = update(
        &mut app,
        McpMessage::NewServerNameChanged("local".to_string()),
    );
    assert_eq!(app.new_server.name_input, "local");
    assert_eq!(app.save_error, None);
    assert_eq!(app.status_message, None);

    let _ = update(
        &mut app,
        McpMessage::PreviewExpandedToggled("server:local".to_string()),
    );
    assert!(app.expanded_previews.contains("server:local"));
    let _ = update(
        &mut app,
        McpMessage::PreviewExpandedToggled("server:local".to_string()),
    );
    assert!(!app.expanded_previews.contains("server:local"));

    app.editor = text_editor::Content::with_text("[");
    let _ = update(&mut app, McpMessage::Format);
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|value| { value.contains("JSON 解析失败") })
    );
}

#[test]
fn navigation_refresh_and_inspect_messages_update_loading_and_error_state() {
    let mut app = app();
    app.active_tab = McpSettingsTab::Servers;
    app.save_error = Some("old save".to_string());
    app.inspect_error = Some("old inspect".to_string());
    app.status_message = Some("saved".to_string());

    let _ =
        update(&mut app, McpMessage::TabSelected(McpSettingsTab::Runtime));
    assert_eq!(app.active_tab, McpSettingsTab::Runtime);

    let draft = app.editor.text();
    let effect = update(&mut app, McpMessage::ServerSearchChanged("Chrome".to_owned()));
    assert!(matches!(effect, crate::configuration_update::Effect::None));
    assert_eq!(app.server_query, "Chrome");
    assert_eq!(app.editor.text(), draft);

    let _ = update(&mut app, McpMessage::Refresh);
    assert!(app.loading);
    assert!(app.inspect_loading);
    assert_eq!(app.save_error, None);
    assert_eq!(app.inspect_error, None);
    assert_eq!(app.status_message, None);

    app.inspect_loading = false;
    app.inspect_error = Some("stale".to_string());
    let _ = update(&mut app, McpMessage::InspectRefresh);
    assert!(app.inspect_loading);
    assert_eq!(app.inspect_error, None);

    let _ = update(
        &mut app,
        McpMessage::Inspected(Err("inspect failed".to_string())),
    );
    assert!(!app.inspect_loading);
    assert_eq!(app.inspect_error.as_deref(), Some("inspect failed"));
}

#[test]
fn connecting_opens_the_selected_preview_and_reports_failure() {
    use crate::configuration_update::Effect;

    let mut app = app();
    let key = "global:chrome-devtools".to_owned();
    let effect = update(&mut app, McpMessage::Connect(key.clone()));
    assert!(matches!(
        effect,
        Effect::InspectServer { key: selected, name }
            if selected == key && name == "chrome-devtools"
    ));
    assert!(app.expanded_previews.contains(&key));
    assert_eq!(app.connecting.as_deref(), Some(key.as_str()));

    let _ = update(&mut app, McpMessage::Connected(key, Err("connection failed".into())));
    assert!(app.connecting.is_none());
    assert_eq!(app.inspect_error.as_deref(), Some("connection failed"));
}

#[test]
fn a_late_refresh_preserves_the_explicit_connection_preview() {
    use vw_api_mcp_inspect::McpInspectResponse;

    let response = |tool_count| {
        serde_json::from_value::<McpInspectResponse>(json!({
            "servers": [{
                "name": "rustcodegraph",
                "transport": "stdio",
                "enabled": true,
                "required": false,
                "connection_status": "connected",
                "tool_count": tool_count
            }]
        }))
        .unwrap()
    };
    let mut app = app();
    let key = "global:rustcodegraph".to_owned();

    let _ = update(&mut app, McpMessage::InspectRefresh);
    let _ = update(&mut app, McpMessage::Connect(key.clone()));
    let _ = update(&mut app, McpMessage::Connected(key, Ok(response(4))));
    let _ = update(&mut app, McpMessage::Inspected(Ok(response(0))));

    assert_eq!(app.inspect.unwrap().servers[0].tool_count, Some(4));
}

#[test]
fn template_panel_and_form_messages_update_local_new_server_state() {
    let mut app = app();
    app.new_server_expanded = false;
    app.save_error = Some("old".to_string());
    app.status_message = Some("saved".to_string());

    let _ = update(&mut app, McpMessage::NewServerPanelToggled);
    assert!(app.new_server_expanded);

    let _ = update(&mut app, McpMessage::InsertTemplate);
    assert_eq!(app.server_count, 1);
    assert!(app.editor.text().contains("local-demo"));
    assert_eq!(app.save_error, None);
    assert_eq!(app.status_message, None);

    let messages = [
        McpMessage::NewServerTransportChanged(McpNewServerTransport::Http),
        McpMessage::NewServerCommandChanged("npx".to_string()),
        McpMessage::NewServerArgDraftChanged("-y".to_string()),
        McpMessage::NewServerArgAdded,
        McpMessage::NewServerArgDraftChanged("tool".to_string()),
        McpMessage::NewServerArgAdded,
        McpMessage::NewServerUrlChanged("https://example.test/mcp".to_string()),
        McpMessage::NewServerTimeoutChanged("12".to_string()),
        McpMessage::NewServerEnabledToggled(false),
        McpMessage::NewServerRequiredToggled(true),
    ];
    for message in messages {
        app.save_error = Some("stale".to_string());
        let _ = update(&mut app, message);
        assert_eq!(app.save_error, None);
    }

    assert_eq!(app.new_server.transport, McpNewServerTransport::Http);
    assert_eq!(app.new_server.command_input, "npx");
    assert_eq!(app.new_server.args, ["-y", "tool"]);
    assert_eq!(app.new_server.url_input, "https://example.test/mcp");
    assert_eq!(app.new_server.timeout_input, "12");
    assert!(!app.new_server.enabled);
    assert!(app.new_server.required);
}

#[test]
fn template_appends_to_existing_json_and_preserves_invalid_drafts() {
    let mut app = app();
    let existing = r#"{ "name": "local-demo", "command": "npx", "enabled": false }"#;
    app.editor = text_editor::Content::with_text(&format!("[{existing}]"));

    let effect = update(&mut app, McpMessage::InsertTemplate);
    assert!(matches!(effect, crate::configuration_update::Effect::None));
    let text = app.editor.text();
    assert!(text.starts_with(&format!("[{existing},")));
    let servers: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(servers[1]["name"], "local-demo-2");
    assert_eq!(app.server_count, 2);

    app.editor = text_editor::Content::with_text(r#"[{"name":"unfinished""#);
    let before = app.editor.text();
    let _ = update(&mut app, McpMessage::InsertTemplate);
    assert_eq!(app.editor.text(), before);
    assert_eq!(app.server_count, 2);
    assert!(app.save_error.is_some());
}

#[test]
fn save_and_toggle_messages_set_saving_or_report_validation_errors() {
    let mut app = app();
    app.editor =
        text_editor::Content::with_text(r#"[{"name":"local","command":"npx"}]"#);

    let _ = update(&mut app, McpMessage::ServerEnabledToggled(0, false));
    assert!(app.saving);
    assert_eq!(app.server_count, 1);
    assert!(app.editor.text().contains(r#""enabled": false"#));

    app.saving = false;
    let _ = update(
        &mut app,
        McpMessage::RuntimeServerEnabledToggled(
            " runtime ".to_string(),
            true,
        ),
    );
    assert!(app.saving);
    assert_eq!(
        app.runtime_overrides,
        vec![json!({"name": "runtime", "enabled": true})]
    );

    app.saving = false;
    app.editor = text_editor::Content::with_text("[");
    let _ = update(&mut app, McpMessage::Save);
    assert!(!app.saving);
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|value| { value.contains("JSON 解析失败") })
    );

    let _ = update(
        &mut app,
        McpMessage::RuntimeServerEnabledToggled(" ".to_string(), false),
    );
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|value| { value.contains("runtime MCP server name") })
    );
}

// 失败与边界：覆盖非法、缺失、过期或冲突场景的既定处理规则。
// 重点确认现有状态与错误反馈不会被意外的部分更新污染。
#[test]
fn add_server_message_persists_valid_form_and_keeps_invalid_form_for_correction() {
    let mut app = app();
    app.editor = text_editor::Content::with_text("[]");
    app.new_server = McpNewServerState {
        name_input: "remote".to_string(),
        transport: McpNewServerTransport::Http,
        url_input: "https://example.test/mcp".to_string(),
        timeout_input: String::new(),
        enabled: false,
        required: true,
        ..McpNewServerState::default()
    };

    let _ = update(&mut app, McpMessage::AddServer);
    assert!(app.saving);
    assert_eq!(app.server_count, 1);
    assert!(app.editor.text().contains(r#""name": "remote""#));
    assert_eq!(app.new_server.name_input, "");
    assert_eq!(app.save_error, None);

    app.saving = false;
    app.new_server = McpNewServerState {
        name_input: "broken".to_string(),
        transport: McpNewServerTransport::Http,
        url_input: " ".to_string(),
        ..McpNewServerState::default()
    };

    let _ = update(&mut app, McpMessage::AddServer);
    assert!(!app.saving);
    assert_eq!(app.new_server.name_input, "broken");
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|value| { value.contains("new MCP server url") })
    );
}

#[test]
fn edit_messages_open_save_and_cancel_single_server_form() {
    let mut app = app();
    app.editor = text_editor::Content::with_text(
        r#"[{"name":"local","type":"stdio","command":"npx","env":[{"name":"A","value":"B"}]}]"#,
    );

    let _ = update(&mut app, McpMessage::ServerEditRequested(0));
    assert_eq!(app.editing_server_index, Some(0));
    assert!(app.new_server_expanded);
    assert_eq!(app.new_server.name_input, "local");

    app.new_server.name_input = "renamed".to_string();
    let _ = update(&mut app, McpMessage::SaveServerEdit);
    assert!(app.saving);
    assert_eq!(app.editing_server_index, None);
    assert!(app.editor.text().contains(r#""name": "renamed""#));
    assert!(app.editor.text().contains(r#""env""#));

    app.saving = false;
    let _ = update(&mut app, McpMessage::ServerEditRequested(0));
    let _ = update(&mut app, McpMessage::ServerEditCanceled);
    assert_eq!(app.editing_server_index, None);
    assert_eq!(app.new_server.name_input, "");
}

#[test]
fn delete_confirmation_requires_matching_target_and_adjusts_edit_index() {
    let mut app = app();
    app.editor = text_editor::Content::with_text(
        r#"[
            {"name":"first","command":"npx"},
            {"name":"second","command":"node"},
            {"name":"third","command":"bun"}
        ]"#,
    );
    app.editing_server_index = Some(2);

    let _ = update(&mut app, McpMessage::RequestDelete(1));
    assert_eq!(app.delete_pending, Some(1));

    let _ = update(&mut app, McpMessage::ConfirmDelete(0));
    assert_eq!(app.delete_pending, None);
    assert!(app.editor.text().contains("second"));

    let _ = update(&mut app, McpMessage::RequestDelete(1));
    let _ = update(&mut app, McpMessage::ConfirmDelete(1));

    assert!(app.saving);
    assert_eq!(app.server_count, 2);
    assert!(!app.editor.text().contains("second"));
    assert_eq!(app.editing_server_index, Some(1));
}

#[test]
fn installed_rustcodegraph_cannot_be_deleted_from_settings() {
    let mut app = app();
    app.editor = text_editor::Content::with_text(
        r#"[{"name":"rustcodegraph","command":"rustcodegraph"}]"#,
    );
    let before = app.editor.text();

    let _ = update(&mut app, McpMessage::RequestDelete(0));
    assert_eq!(app.delete_pending, None);

    app.delete_pending = Some(0);
    let _ = update(&mut app, McpMessage::ConfirmDelete(0));
    assert_eq!(app.delete_pending, None);
    assert!(!app.saving);
    assert_eq!(app.editor.text(), before);
    assert_eq!(app.save_error.as_deref(), Some("内置 MCP 服务器不可删除"));
}

#[test]
fn deleting_edited_server_clears_stale_form_state_and_cancel_keeps_editor() {
    let mut app = app();
    app.editor = text_editor::Content::with_text(
        r#"[{"name":"first","command":"npx"},{"name":"second","command":"node"}]"#,
    );
    app.editing_server_index = Some(1);
    app.new_server_expanded = true;
    app.new_server.name_input = "second".to_string();

    let _ = update(&mut app, McpMessage::RequestDelete(1));
    let _ = update(&mut app, McpMessage::CancelDelete);
    assert_eq!(app.delete_pending, None);
    assert!(app.editor.text().contains("second"));

    let _ = update(&mut app, McpMessage::RequestDelete(1));
    let _ = update(&mut app, McpMessage::ConfirmDelete(1));

    assert_eq!(app.editing_server_index, None);
    assert!(!app.new_server_expanded);
    assert_eq!(app.new_server.name_input, "");
}

#[test]
fn delete_request_rejects_invalid_index_and_confirm_without_pending_is_noop() {
    let mut app = app();
    app.editor =
        text_editor::Content::with_text(r#"[{"name":"local","command":"npx"}]"#);

    let _ = update(&mut app, McpMessage::RequestDelete(1));
    assert_eq!(app.delete_pending, None);
    assert!(
        app
            .save_error
            .as_deref()
            .is_some_and(|error| { error.to_string().contains("mcpServers[1] in global config") })
    );

    let _ = update(&mut app, McpMessage::ConfirmDelete(0));
    assert!(!app.saving);
    assert!(app.editor.text().contains("local"));
}

// 失败与边界：覆盖非法、缺失、过期或冲突场景的既定处理规则。
// 重点确认现有状态与错误反馈不会被意外的部分更新污染。
#[test]
fn saved_message_distinguishes_success_refresh_from_failure() {
    let mut app = app();
    app.saving = true;
    app.inspect_error = Some("old inspect".to_string());

    let _ = update(&mut app, McpMessage::Saved(Ok(())));
    assert!(!app.saving);
    assert!(app.loading && app.inspect_loading);
    assert_eq!(app.inspect_error, None);
    assert_eq!(app.status_message.as_deref(), Some("MCP 配置已保存"));

    app.saving = true;
    app.loading = false;
    let _ =
        update(&mut app, McpMessage::Saved(Err("save failed".to_string())));
    assert!(!app.saving);
    assert!(!app.loading);
    assert_eq!(app.save_error.as_deref(), Some("save failed"));
}
