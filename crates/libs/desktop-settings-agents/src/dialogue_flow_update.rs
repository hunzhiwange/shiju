use desktop_config::config_desktop::{PreferencesScope, preferences_scope, DesktopPreferencesPersistence};
use desktop_config::config_system_settings::SystemSettingsSection;
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{Map, Value};
#[cfg(not(target_arch = "wasm32"))]
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Message {
 DialogueFlowPermissionRefresh, DialogueFlowPermissionReset,
 DialogueFlowPermissionLoaded(Result<String, String>),
 DialogueFlowUiSettingsLoaded(PreferencesScope, u64, Result<(bool, bool, bool), String>),
 DialogueFlowUiSettingsSave, DialogueFlowUiSettingsSaved(Result<(), String>),
 DialogueFlowShowReasoningSummaryToggled(bool), DialogueFlowExpandShellToolSectionToggled(bool), DialogueFlowExpandEditToolSectionToggled(bool),
}
use Message as SettingsMessage;
pub struct Update<'a> {
 pub endpoint: GatewayEndpoint,
 pub project_path: Option<String>,
 pub desktop_preferences_persistence: &'a mut DesktopPreferencesPersistence,
 pub dialogue_flow_permission_editor: &'a mut iced::widget::text_editor::Content,
 pub dialogue_flow_show_reasoning_summary: &'a mut bool,
 pub dialogue_flow_expand_shell_tool_section: &'a mut bool,
 pub dialogue_flow_expand_edit_tool_section: &'a mut bool,
 pub dialogue_flow_settings_translation: &'a mut Option<desktop_i18n::format::Message>,
 pub dialogue_flow_settings_save_message: &'a mut Option<String>,
 pub patches: Vec<serde_json::Map<String, serde_json::Value>>,
}

/// 读取 `<project_path>/config.json` 的 `permission`，返回美化 JSON。
/// 无项目路径、文件或字段时返回 `{}`；WASM 同样返回 `{}`。
/// 读取、解析及序列化失败通过 `DialogueFlowPermissionLoaded` 返回。
pub fn dialogue_flow_permission_text_task(project_path: Option<String>) -> Task<Message> {
    Task::perform(
        async move {
            // WASM32 平台不支持文件系统操作，直接返回空对象
            #[cfg(target_arch = "wasm32")]
            {
                let _ = project_path;
                return Ok("{}".to_string());
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let Some(project_path) = project_path else {
                    return Ok("{}".to_string());
                };
                let config_path = PathBuf::from(project_path).join("config.json");
                let read_res =
                    tokio::task::spawn_blocking(move || std::fs::read_to_string(&config_path))
                        .await
                        .map_err(|e| e.to_string())?;
                let content = match read_res {
                    Ok(s) => s,
                    // 文件不存在时返回空对象（而不是错误）
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Ok("{}".to_string());
                    }
                    Err(e) => return Err(e.to_string()),
                };
                let v = serde_json::from_str::<Value>(&content)
                    .map_err(|e: serde_json::Error| e.to_string())?;
                let perm =
                    v.get("permission").cloned().unwrap_or_else(|| Value::Object(Map::new()));
                serde_json::to_string_pretty(&perm).map_err(|e| e.to_string())
            }
        },
        SettingsMessage::DialogueFlowPermissionLoaded,
    )
}



/// 移除项目 `config.json` 的 `permission` 并写回；非对象根替换为 `{}`。
/// 无项目路径或文件时返回 `{}`，不创建文件；WASM 不执行读写。
/// 结果与读写、解析错误通过 `DialogueFlowPermissionLoaded` 返回。
pub fn dialogue_flow_permission_reset_task(project_path: Option<String>) -> Task<Message> {
    Task::perform(
        async move {
            // WASM32 平台不支持文件系统操作，直接返回空对象
            #[cfg(target_arch = "wasm32")]
            {
                let _ = project_path;
                return Ok("{}".to_string());
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let Some(project_path) = project_path else {
                    return Ok("{}".to_string());
                };
                let config_path = PathBuf::from(&project_path).join("config.json");
                let read_res = tokio::task::spawn_blocking({
                    let config_path = config_path.clone();
                    move || std::fs::read_to_string(&config_path)
                })
                .await
                .map_err(|e| e.to_string())?;

                let mut root = match read_res {
                    Ok(s) => serde_json::from_str::<Value>(&s)
                        .map_err(|e: serde_json::Error| e.to_string())?,
                    // 文件不存在时返回空对象（而不是错误）
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Ok("{}".to_string());
                    }
                    Err(e) => return Err(e.to_string()),
                };

                if let Some(obj) = root.as_object_mut() {
                    obj.remove("permission");
                } else {
                    // 如果根不是对象（理论上不应该发生），则替换为空对象
                    root = Value::Object(Map::new());
                }

                let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
                tokio::task::spawn_blocking({
                    let config_path = config_path.clone();
                    let text = text.clone();
                    move || std::fs::write(&config_path, text)
                })
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;

                let perm =
                    root.get("permission").cloned().unwrap_or_else(|| Value::Object(Map::new()));
                serde_json::to_string_pretty(&perm).map_err(|e| e.to_string())
            }
        },
        SettingsMessage::DialogueFlowPermissionLoaded,
    )
}

const REASONING_SUMMARY: &str = "dialogue_flow_show_reasoning_summary";
const SHELL_SECTION: &str = "dialogue_flow_expand_shell_tool_section";
const EDIT_SECTION: &str = "dialogue_flow_expand_edit_tool_section";

fn dialogue_flow_ui_settings_load_task(app: &mut Update<'_>) -> Task<Message> {
    let endpoint = app.endpoint.clone();
    let scope = preferences_scope(&endpoint);
    let persistence = &mut *app.desktop_preferences_persistence;
    if persistence.has_system_settings_write(&scope, SystemSettingsSection::DialogueFlow) {
        return Task::none();
    }
    persistence.dialogue_flow_load_revision =
        persistence.dialogue_flow_load_revision.wrapping_add(1);
    let revision = persistence.dialogue_flow_load_revision;
    Task::perform(
        async move {
            #[cfg(target_arch = "wasm32")]
            {
                Ok((true, false, false))
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let cfg = gateway_desktop_settings::GatewayDesktopSettingsClient::new(vw_gateway_client::GatewayClient::new(endpoint)?.transport().clone()).desktop_system_settings_get::<config_ui::AppSystemSettingsConfig>()
                    .await?
                    .unwrap_or_default();
                Ok((
                    cfg.dialogue_flow_show_reasoning_summary,
                    cfg.dialogue_flow_expand_shell_tool_section,
                    cfg.dialogue_flow_expand_edit_tool_section,
                ))
            }
        },
        move |result| {
            SettingsMessage::DialogueFlowUiSettingsLoaded(scope, revision, result)
        },
    )
}

fn save_dialogue_flow_settings(
    app: &mut Update<'_>,
    fields: impl IntoIterator<Item = (&'static str, bool)>,
) -> Task<Message> {
    let revision = &mut app.desktop_preferences_persistence.dialogue_flow_load_revision;
    *revision = revision.wrapping_add(1);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = fields;
        Task::done(SettingsMessage::DialogueFlowUiSettingsSaved(Ok(())))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let fields =
            fields.into_iter().map(|(key, value)| (key.to_owned(), value.into())).collect();
        app.patches.push(fields);
        Task::none()
    }
}

fn dialogue_flow_load_is_current(app: &Update<'_>, scope: PreferencesScope, revision: u64) -> bool {
    revision == app.desktop_preferences_persistence.dialogue_flow_load_revision
        && scope == preferences_scope(&app.endpoint)
}

/// 更新权限编辑器与对话流偏好；切换显示选项后立即保存。
pub fn update(app: &mut Update<'_>, message: SettingsMessage) -> Task<Message> {
    match message {
        SettingsMessage::DialogueFlowPermissionRefresh => Task::batch(vec![
            dialogue_flow_permission_text_task(app.project_path.clone()),
            dialogue_flow_ui_settings_load_task(app),
        ]),
        SettingsMessage::DialogueFlowPermissionLoaded(res) => {
            // 如果加载失败，将错误消息作为文本内容显示
            let text = res.unwrap_or_else(|e| format!("读取失败: {e}"));
            *app.dialogue_flow_permission_editor =
                iced::widget::text_editor::Content::with_text(&text);
            Task::none()
        }
        SettingsMessage::DialogueFlowPermissionReset => {
            dialogue_flow_permission_reset_task(app.project_path.clone())
        }
        SettingsMessage::DialogueFlowUiSettingsLoaded(scope, revision, res) => {
            if !dialogue_flow_load_is_current(app, scope, revision) {
                return Task::none();
            }
            match res {
                Ok((
                    show_reasoning_summary,
                    expand_shell_tool_section,
                    expand_edit_tool_section,
                )) => {
                    *app.dialogue_flow_show_reasoning_summary = show_reasoning_summary;
                    *app.dialogue_flow_expand_shell_tool_section = expand_shell_tool_section;
                    *app.dialogue_flow_expand_edit_tool_section = expand_edit_tool_section;
                }
                Err(e) => {
                    *app.dialogue_flow_settings_translation =
                        Some(desktop_i18n::format::Message::new(
                            "读取配置失败: %s",
                            vec![e.clone().into()],
                        ));
                    *app.dialogue_flow_settings_save_message = Some(format!("读取配置失败: {e}"));
                }
            }
            Task::none()
        }
        SettingsMessage::DialogueFlowUiSettingsSave => {
            let fields = [
                (REASONING_SUMMARY, *app.dialogue_flow_show_reasoning_summary),
                (SHELL_SECTION, *app.dialogue_flow_expand_shell_tool_section),
                (EDIT_SECTION, *app.dialogue_flow_expand_edit_tool_section),
            ];
            save_dialogue_flow_settings(app, fields)
        }
        SettingsMessage::DialogueFlowShowReasoningSummaryToggled(value) => {
            *app.dialogue_flow_show_reasoning_summary = value;
            save_dialogue_flow_settings(app, [(REASONING_SUMMARY, value)])
        }
        SettingsMessage::DialogueFlowExpandShellToolSectionToggled(value) => {
            *app.dialogue_flow_expand_shell_tool_section = value;
            save_dialogue_flow_settings(app, [(SHELL_SECTION, value)])
        }
        SettingsMessage::DialogueFlowExpandEditToolSectionToggled(value) => {
            *app.dialogue_flow_expand_edit_tool_section = value;
            save_dialogue_flow_settings(app, [(EDIT_SECTION, value)])
        }
        SettingsMessage::DialogueFlowUiSettingsSaved(res) => {
            *app.dialogue_flow_settings_translation = Some(match &res {
                Ok(()) => desktop_i18n::format::Message::new("已保存对话流配置", vec![]),
                Err(e) => {
                    desktop_i18n::format::Message::new("保存失败: %s", vec![e.clone().into()])
                }
            });
            *app.dialogue_flow_settings_save_message = Some(match res {
                Ok(()) => "已保存对话流配置".to_string(),
                Err(e) => format!("保存失败: {e}"),
            });
            Task::none()
        }

    }
}

#[cfg(test)]
#[path="dialogue_flow_update_tests.rs"] mod tests;
