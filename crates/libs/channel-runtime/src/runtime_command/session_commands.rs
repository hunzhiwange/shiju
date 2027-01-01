use super::*;
use channel_support::routing_context::set_route_selection;
use super::session_lifecycle::{invalidate_archive, persist_current_route};
use super::task_mode::set_sender_task_mode;

#[cfg(any(test, feature = "test-support"))]
tokio::task_local! {
    static TEST_PROVIDER_INIT_ERROR: Option<String>;
}

#[cfg(any(test, feature = "test-support"))]
pub async fn with_test_provider_init_error<T>(
    err: impl Into<String>,
    future: impl std::future::Future<Output = T>,
) -> T {
    TEST_PROVIDER_INIT_ERROR.scope(Some(err.into()), future).await
}

async fn get_or_create_session_provider(
    ctx: &ChannelRuntimeContext,
    provider_name: &str,
) -> anyhow::Result<std::sync::Arc<dyn model_types::Provider>> {
    #[cfg(any(test, feature = "test-support"))]
    if let Ok(Some(err)) = TEST_PROVIDER_INIT_ERROR.try_with(Clone::clone) {
        anyhow::bail!(err);
    }

    get_or_create_provider(ctx, provider_name).await
}

pub async fn handle_set_provider(
    ctx: &ChannelRuntimeContext,
    sender_key: &str,
    current: &mut ChannelRouteSelection,
    raw_provider: String,
) -> String {
    match resolve_provider_alias(&raw_provider).await {
        Err(error) => format!("模型目录不可用：{error}"),
        Ok(Some(provider_name)) => {
            match get_or_create_session_provider(ctx, &provider_name).await {
                Ok(_) => {
                    if provider_name != current.provider {
                        let mut next = current.clone();
                        next.provider = provider_name.clone();
                        next.reasoning_effort = None;
                        if persist_current_route(ctx, &next).await.is_err() {
                            return "模型选项保存失败，路由与历史保持不变。".into();
                        }
                        *current = next;
                        set_route_selection(ctx, sender_key, current.clone());
                        clear_sender_history(ctx, sender_key);
                    }

                    format!(
                        "Provider switched to `{provider_name}` for this sender session. Current model is `{}`.\nUse `/model <model-id>` to set a provider-compatible model.",
                        current.model
                    )
                }
                Err(err) => {
                    let safe_err =
                        agent_providers::sanitize_api_error(&err.to_string());
                    format!(
                        "Failed to initialize provider `{provider_name}`. Route unchanged.\nDetails: {safe_err}"
                    )
                }
            }
        }
        Ok(None) => {
            format!("Unknown provider `{raw_provider}`. Use `/providers` to list valid providers.")
        }
    }
}

pub fn handle_show_model(current: &ChannelRouteSelection, workspace_dir: &Path) -> String {
    build_models_help_response(current, workspace_dir)
}

pub async fn handle_set_model(
    ctx: &ChannelRuntimeContext,
    sender_key: &str,
    current: &mut ChannelRouteSelection,
    raw_model: String,
) -> String {
    let model = raw_model.trim().trim_matches('`').trim().to_string();
    if model.is_empty() {
        "Model ID cannot be empty. Use `/model <model-id>`.".to_string()
    } else {
        let declared = match provider::get_model(&current.provider, &model).await {
            Ok(model) => model,
            Err(provider::CatalogError::ModelNotFound(_)) => return "模型未在当前 provider 目录中声明。使用 /models 查看可用模型；路由与历史保持不变。".into(),
            Err(error) => return error.to_string(),
        };
        if declared.status == "deprecated" {
            return "该模型已停用。使用 /models 查看可用模型；路由与历史保持不变。".into();
        }
        if current.model == model {
            return format!("Current model: `{model}`");
        }
        let mut next = current.clone();
        next.reasoning_effort = None;
        next.model = model.clone();
        if persist_current_route(ctx, &next).await.is_err() {
            return "模型选项保存失败，路由与历史保持不变。".into();
        }
        *current = next;
        set_route_selection(ctx, sender_key, current.clone());
        clear_sender_history(ctx, sender_key);

        format!(
            "Model switched to `{model}` for provider `{}` in this sender session.",
            current.provider
        )
    }
}

pub async fn handle_clear_session(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    sender_key: &str,
) -> String {
    if let Err(err) = clear_sender_session_id(ctx, msg).await {
        return format!("项目不可用：{err}");
    }
    clear_sender_history(ctx, sender_key);
    set_sender_task_mode(ctx, sender_key, false);
    "会话已重置. 开始新会话.".to_string()
}

pub async fn handle_new_session(
    host: &dyn crate::command_host::CommandHost,
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    sender_key: &str,
) -> String {
    let result = async {
        let snapshot = resolve_channel_message_snapshot(ctx, msg).await?;
        let mut route = get_route_selection(ctx, sender_key);
        route.task_mode_enabled = false;
        let mut result = None;
        host.in_session_scope(&snapshot, Box::pin(async {
            result = Some(async {
                let model = Box::pin(provider::get_model(&route.provider, &route.model))
                    .await
                    .context("当前模型已不可用，请先选择有效模型")?;
                anyhow::ensure!(model.status != "deprecated", "当前模型已停用");
                if let Some(effort) = &route.reasoning_effort {
                    anyhow::ensure!(
                        effort_levels(&model).contains(effort),
                        "当前推理强度已不可用，请先使用 /effort reset"
                    );
                }
                persist_current_route(ctx, &get_route_selection(ctx, sender_key)).await?;
                let id = create_channel_session(host, &snapshot, Some(route.clone())).await?;
                clear_sender_history(ctx, sender_key);
                set_route_selection(ctx, sender_key, route);
                invalidate_archive(&snapshot);
                Ok::<_, anyhow::Error>(format!("已创建新会话 {id}；旧会话已保留。"))
            }.await);
        })).await;
        result.expect("session scope completed")
    }
    .await;
    result.unwrap_or_else(|err| {
        format!(
            "创建会话失败，原绑定保持不变：{}",
            agent_providers::sanitize_api_error(&err.to_string())
        )
    })
}

pub async fn handle_task_mode(
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    sender_key: &str,
) -> String {
    if let Err(err) = clear_sender_session_id(ctx, msg).await {
        return format!("项目不可用：{err}");
    }
    clear_sender_history(ctx, sender_key);
    set_sender_task_mode(ctx, sender_key, true);
    "我进入了任务模式。".to_string()
}

pub async fn handle_models(current: &ChannelRouteSelection) -> String {
    let info = match provider::list().await.map(|mut providers| providers.remove(&current.provider)) {
        Ok(Some(info)) => info,
        Ok(None) => {
            return "当前 provider 无可用模型目录。请联系维护者配置；使用 /help 查看命令。".into();
        }
        Err(error) => return format!("模型目录不可用：{error}"),
    };
    let mut ids = info
        .models
        .values()
        .filter(|m| m.status != "deprecated")
        .map(|m| m.id.as_str())
        .collect::<Vec<_>>();
    ids.sort_unstable();
    format!(
        "Current provider: `{}`\nCurrent model: `{}`\n可用模型：\n{}\n使用 /model <ID>；/models <provider> 切换 provider。",
        current.provider,
        current.model,
        ids.join("\n")
    )
}

pub fn effort_levels(model: &model_types::Model) -> Vec<String> {
    if !model.capabilities.reasoning {
        return Vec::new();
    }
    model_reasoning::reasoning_levels(
        &model.api.id,
        &model.api.adapter,
        &model.provider_id,
        &model.api.url,
        model.capabilities.reasoning_options.as_deref(),
    )
}

pub async fn handle_effort(
    ctx: &ChannelRuntimeContext,
    key: &str,
    current: &mut ChannelRouteSelection,
    level: &str,
) -> String {
    let level = level.to_ascii_lowercase();
    if matches!(level.as_str(), "reset" | "default") {
        let mut next = current.clone();
        next.reasoning_effort = None;
        if persist_current_route(ctx, &next).await.is_err() {
            return "模型选项保存失败，路由与历史保持不变。".into();
        }
        *current = next;
        set_route_selection(ctx, key, current.clone());
        return "推理强度已重置为最低档。".into();
    }
    let model = match provider::get_model(&current.provider, &current.model).await {
        Ok(model) => model,
        Err(provider::CatalogError::ModelNotFound(_)) => {
            return "当前模型无能力目录，无法设置推理强度；路由与历史保持不变。".into();
        }
        Err(error) => return error.to_string(),
    };
    let levels = effort_levels(&model);
    if level.is_empty() {
        return format!(
            "当前推理强度：{}\n可用强度：{}；/effort reset 重置为最低档。",
            current.reasoning_effort.as_deref().unwrap_or("最低"),
            levels.join(", ")
        );
    }
    if !levels.contains(&level) {
        return format!(
            "不支持的推理强度；可用：{}。路由与历史保持不变。使用 /effort。",
            levels.join(", ")
        );
    }
    let mut next = current.clone();
    next.reasoning_effort = Some(level.clone());
    if persist_current_route(ctx, &next).await.is_err() {
        return "模型选项保存失败，路由与历史保持不变。".into();
    }
    *current = next;
    set_route_selection(ctx, key, current.clone());
    format!("推理强度已切换为 {level}。")
}

pub async fn handle_status(
    host: &dyn crate::command_host::CommandHost,
    ctx: &ChannelRuntimeContext,
    msg: &traits::ChannelMessage,
    current: &ChannelRouteSelection,
) -> String {
    let snapshot = match resolve_channel_message_snapshot(ctx, msg).await {
        Ok(snapshot) => snapshot,
        Err(err) => return format!("项目不可用：{err}"),
    };
    let session = sender_session_store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&snapshot.scope)
        .cloned();
    let status = session
        .as_deref()
        .map(|id| host.session_activity(id))
        .unwrap_or(crate::command_host::SessionActivity::Idle);
    let status = match status {
        crate::command_host::SessionActivity::Idle => "空闲",
        crate::command_host::SessionActivity::Busy => "运行中",
        crate::command_host::SessionActivity::Retry { .. } => "重试中",
    };
    format!(
        "当前项目：{}\n会话：{}\nProvider：{}\n模型：{}\n推理强度：{}\n运行状态：{}\n任务模式：{}\n设置仅对当前作用域生效；权限由现有策略控制。",
        snapshot.project.id,
        session.as_deref().unwrap_or("未创建"),
        current.provider,
        current.model,
        current.reasoning_effort.as_deref().unwrap_or("最低"),
        status,
        if current.task_mode_enabled { "开启" } else { "关闭" }
    )
}
