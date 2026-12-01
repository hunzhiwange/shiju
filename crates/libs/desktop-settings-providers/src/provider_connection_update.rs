use crate::provider_message::{AuthorizationUrl, ConnectionEvent, Message, SettingsMessage};
use crate::provider_state::{
    PendingProviderConnection, ProviderConnectState, ProviderSettingsState,
};
use crate::provider_tasks::{connect_provider, connection_error, select_first_connection};
use desktop_config::ConfigAccess;
use desktop_i18n::settings_models::messages::Feedback;
use gateway_endpoint::GatewayEndpoint;
use iced::Task;
use model_types::{
    ProviderConnectRequest, ProviderConnectResult, ProviderConnectionFlow, ProviderConnectionKind,
};
use vw_gateway_client::GatewayClient;

fn feedback(key: &'static str) -> Feedback {
    Feedback::owned(key, vec![])
}

fn connection_event(event: ConnectionEvent) -> Message {
    Message::Settings(SettingsMessage::ProviderConnection(event))
}

fn close_modal(state: &mut ProviderSettingsState) {
    state.connect_modal = None;
    state.connect_error = None;
}

fn gateway(endpoint: GatewayEndpoint) -> Result<GatewayClient, Feedback> {
    GatewayClient::new(endpoint).map_err(connection_error)
}

pub(super) fn open(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    provider_id: String,
    provider_name: String,
) -> Task<Message> {
    state.connection_generation = state.connection_generation.wrapping_add(1);
    let generation = state.connection_generation;
    state.connect_modal = Some(ProviderConnectState {
        provider_id: provider_id.clone(),
        provider_name,
        busy: true,
        ..Default::default()
    });
    Task::perform(
        async move {
            crate::provider_tasks::load_connection_methods(gateway(endpoint)?, provider_id).await
        },
        move |result| connection_event(ConnectionEvent::Methods(generation, result)),
    )
}

pub(super) fn close(state: &mut ProviderSettingsState, endpoint: GatewayEndpoint) -> Task<Message> {
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    modal.api_key.clear();
    modal.account_id.clear();
    modal.fields.clear();
    if modal.close_requested {
        return Task::none();
    }
    if modal.flow.is_some() {
        modal.close_requested = true;
        return flow_request(state, endpoint, true, false);
    }
    if modal.busy && modal.method().is_some() {
        // Start may be in flight. Cancel its flow as soon as the gateway returns its ID.
        modal.close_requested = true;
        return Task::none();
    }
    close_modal(state);
    Task::none()
}

pub(super) fn submit(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
) -> Task<Message> {
    submit_connection(state, endpoint, None)
}

fn submit_connection(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    returning: Option<String>,
) -> Task<Message> {
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    if modal.busy || modal.close_requested || state.loading {
        return Task::none();
    }
    if modal.flow.is_some() {
        return flow_request(state, endpoint, false, false);
    }
    let Some(method) = modal.method() else { return Task::none() };
    let mut input = serde_json::Map::new();
    match method.kind {
        ProviderConnectionKind::ApiKey if modal.api_key.trim().is_empty() => {
            state.connect_error = Some(feedback("请输入 API 密钥"));
            return Task::none();
        }
        ProviderConnectionKind::ApiKey => {
            input.insert("key".into(), modal.api_key.trim().into());
        }
        ProviderConnectionKind::Account if modal.account_id.trim().is_empty() => {
            state.connect_error = Some(feedback("请输入已有账号 ID"));
            return Task::none();
        }
        ProviderConnectionKind::Account => {
            input.insert("account_id".into(), modal.account_id.trim().into());
        }
        ProviderConnectionKind::Browser
        | ProviderConnectionKind::DeviceCode
        | ProviderConnectionKind::Local => {}
    }
    for field in &method.required_fields {
        if returning.is_some()
            && field.id == "region"
            && method.capabilities.iter().any(|capability| capability == "isolated-runtime")
        {
            continue;
        }
        if input.contains_key(&field.id) {
            continue;
        }
        let Some(value) =
            modal.fields.get(&field.id).map(|value| value.trim()).filter(|value| !value.is_empty())
        else {
            if field.optional {
                continue;
            }
            state.connect_error = Some(Feedback::owned("请填写 %s", vec![field.label.clone()]));
            return Task::none();
        };
        input.insert(field.id.clone(), value.into());
    }
    if let Some(connection_id) = returning {
        input.insert("connection_id".into(), connection_id.into());
    }
    let request = ProviderConnectRequest {
        provider_id: modal.provider_id.clone(),
        method_id: method.method_id.clone(),
        input: input.into(),
    };
    modal.api_key.clear();
    modal.account_id.clear();
    modal.fields.clear();
    modal.busy = true;
    state.connect_error = None;
    let generation = state.connection_generation;
    Task::perform(
        async move { connect_provider(gateway(endpoint)?, request).await },
        move |result| connection_event(ConnectionEvent::Started(generation, result)),
    )
}

fn flow_request(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    cancel: bool,
    delay: bool,
) -> Task<Message> {
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    let (Some(method), Some(flow)) = (modal.selected_method.clone(), modal.flow.as_ref()) else {
        return Task::none();
    };
    let flow_id = flow.id.clone();
    #[cfg(target_arch = "wasm32")]
    if delay {
        // The web executor has no Tokio timer. Its status button performs the same read.
        modal.busy = false;
        return Task::none();
    }
    #[cfg(not(target_arch = "wasm32"))]
    let retry = flow.retry_after_seconds.max(1);
    if let Some(previous) = modal.poll_task.take() {
        previous.abort();
    }
    let generation = state.connection_generation;
    modal.busy = true;
    let task = Task::perform(
        async move {
            #[cfg(not(target_arch = "wasm32"))]
            if delay {
                tokio::time::sleep(std::time::Duration::from_secs(retry)).await;
            }
            let client = gateway(endpoint)?;
            let result = if cancel {
                client.cancel_provider_connection_flow(None, &method, &flow_id).await
            } else {
                client.provider_connection_flow(None, &method, &flow_id).await
            };
            result.map_err(connection_error)
        },
        move |result| connection_event(ConnectionEvent::Status(generation, cancel, result)),
    );
    if cancel {
        task
    } else {
        let (task, handle) = task.abortable();
        modal.poll_task = Some(handle.abort_on_drop());
        task
    }
}

fn account_action(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    id: String,
    revoke: bool,
) -> Task<Message> {
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    if modal.busy
        || modal.flow.is_some()
        || state.loading
        || !state.connections.iter().any(|connection| {
            connection.connection_id == id && connection.provider_id == modal.provider_id
        })
        || (revoke && modal.revoke_confirmation.as_deref() != Some(&id))
    {
        return Task::none();
    }
    modal.busy = true;
    modal.revoke_confirmation = None;
    state.connect_error = None;
    let generation = state.connection_generation;
    Task::perform(
        async move {
            let client = gateway(endpoint)?;
            if revoke {
                client.disconnect_provider(None, &id).await.map_err(connection_error)?;
            } else {
                client.select_provider_connection(None, &id).await.map_err(connection_error)?;
            }
            Ok(())
        },
        move |result| connection_event(ConnectionEvent::AccountUpdated(generation, result)),
    )
}

pub(super) fn update(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    effect: &mut Option<Message>,
    event: ConnectionEvent,
) -> Task<Message> {
    let generation = state.connection_generation;
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    match event {
        ConnectionEvent::Methods(current, result) if current == generation => {
            modal.busy = false;
            match result {
                Ok(methods) => {
                    modal.selected_method = methods.first().map(|method| method.method_id.clone());
                    modal.methods = methods;
                }
                Err(error) => state.connect_error = Some(error),
            }
        }
        ConnectionEvent::ChooseMethod(id) if !modal.busy && modal.flow.is_none() => {
            if modal.methods.iter().any(|method| method.method_id == id) {
                modal.selected_method = Some(id);
                modal.api_key.clear();
                modal.account_id.clear();
                modal.fields.clear();
                state.connect_error = None;
            }
        }
        ConnectionEvent::AccountChanged(account_id) if !modal.busy => modal.account_id = account_id,
        ConnectionEvent::FieldChanged(id, value) if !modal.busy && modal.flow.is_none() => {
            if modal
                .method()
                .is_some_and(|method| method.required_fields.iter().any(|field| field.id == id))
            {
                modal.fields.insert(id, value);
            }
        }
        ConnectionEvent::ConfirmRevoke(id) if !modal.busy && modal.flow.is_none() => {
            modal.revoke_confirmation = Some(id);
        }
        ConnectionEvent::CancelRevoke => modal.revoke_confirmation = None,
        ConnectionEvent::NativeDetails(id) if !modal.busy && modal.flow.is_none() && !state.loading => {
            if !state.connections.iter().any(|connection| {
                connection.provider_id == modal.provider_id && connection.connection_id == id
                    && connection.method_id == "kimi-native-device" && connection.selected
            }) {
                return Task::none();
            }
            modal.native_details = None;
            modal.busy = true;
            state.connect_error = None;
            let connection_id = id.clone();
            return Task::perform(
                async move {
                    gateway(endpoint)?.kimi_native_details(None, &connection_id).await.map_err(connection_error)
                },
                move |result| connection_event(ConnectionEvent::NativeDetailsLoaded(generation, id.clone(), result)),
            );
        }
        ConnectionEvent::NativeDetailsLoaded(current, id, result) if current == generation => {
            modal.busy = false;
            match result {
                Ok(details) => modal.native_details = Some((id, details)),
                Err(error) => state.connect_error = Some(error),
            }
        }
        ConnectionEvent::Reauthorize(id) if !modal.busy && modal.flow.is_none() && !state.loading => {
            let method = state.connections.iter()
                .find(|row| row.connection_id == id && row.provider_id == modal.provider_id)
                .and_then(|row| modal.methods.iter().find(|method| {
                    row.method_id == method.method_id
                        && method.capabilities.iter().any(|value| value == "reauthorize")
                }));
            if let Some(method) = method {
                modal.selected_method = Some(method.method_id.clone());
                modal.fields.clear();
                modal.native_details = None;
                return submit_connection(state, endpoint, Some(id));
            }
        }
        ConnectionEvent::Use(id) => return account_action(state, endpoint, id, false),
        ConnectionEvent::Revoke(id) => {
            modal.native_details = None;
            return account_action(state, endpoint, id, true);
        }
        ConnectionEvent::OpenBrowser if !modal.close_requested => {
            if let Some(url) = modal
                .flow
                .as_ref()
                .filter(|flow| flow.expires_at_ms > chrono::Utc::now().timestamp_millis() as u64)
                .and_then(|flow| flow.challenge.as_ref())
                .map(|challenge| &challenge.verification_url)
                .and_then(|url| modal.method()?.trusted_login_url(url))
            {
                *effect = Some(Message::OpenBrowser(AuthorizationUrl(url.into())));
            }
        }
        ConnectionEvent::AccountUpdated(current, result) if current == generation => {
            modal.busy = false;
            if modal.close_requested {
                close_modal(state);
            }
            if let Err(error) = result {
                if state.connect_modal.is_some() {
                    state.connect_error = Some(error);
                } else {
                    state.save_error = Some(error);
                }
                return Task::none();
            }
            state.loading = true;
            return crate::provider_refresh::refresh_task(endpoint, config);
        }
        ConnectionEvent::Started(current, result) if current == generation => match result {
            Ok(ProviderConnectResult::Connected { connection }) => {
                return connected(state, endpoint, config, connection);
            }
            Ok(ProviderConnectResult::Pending {
                flow:
                    ProviderConnectionFlow::Pending { flow_id, expires_at_ms, retry_after_seconds },
                challenge,
            }) => {
                let valid_challenge = modal.method().is_some_and(|method| match &challenge {
                    Some(challenge) => {
                        method.trusted_login_url(&challenge.verification_url).is_some()
                            && (method.kind == ProviderConnectionKind::DeviceCode)
                                == challenge.user_code.is_some()
                            && challenge.user_code.as_ref().is_none_or(|code| {
                                !code.trim().is_empty() && !code.chars().any(char::is_control)
                            })
                    }
                    None => !matches!(
                        method.kind,
                        ProviderConnectionKind::Browser | ProviderConnectionKind::DeviceCode
                    ),
                });
                modal.flow = Some(PendingProviderConnection {
                    id: flow_id,
                    expires_at_ms,
                    retry_after_seconds,
                    challenge: challenge.filter(|_| valid_challenge),
                });
                if !valid_challenge {
                    state.connect_error = Some(feedback("网关返回了不受信任的授权链接"));
                    modal.busy = false;
                    if !modal.close_requested {
                        return Task::none();
                    }
                }
                let cancel = modal.close_requested;
                return flow_request(state, endpoint, cancel, !cancel);
            }
            result => {
                let error = result.err().unwrap_or_else(|| feedback("网关返回了无效的连接状态"));
                if modal.close_requested {
                    close_modal(state);
                    state.save_error = Some(error);
                } else {
                    modal.busy = false;
                    state.connect_error = Some(error);
                }
            }
        },
        ConnectionEvent::Status(current, canceled, result)
            if current == generation
                && canceled == modal.close_requested
                && modal.flow.is_some() =>
        {
            modal.busy = false;
            match result {
                Ok(ProviderConnectionFlow::Connected { connection }) => {
                    return connected(state, endpoint, config, connection);
                }
                Ok(ProviderConnectionFlow::Pending {
                    flow_id,
                    expires_at_ms,
                    retry_after_seconds,
                }) if !canceled && modal.flow.as_ref().is_some_and(|flow| flow.id == flow_id) => {
                    if let Some(flow) = &mut modal.flow {
                        flow.expires_at_ms = expires_at_ms;
                        flow.retry_after_seconds = retry_after_seconds;
                    }
                    return flow_request(state, endpoint, false, true);
                }
                Ok(ProviderConnectionFlow::Cancelled) => close_modal(state),
                Ok(ProviderConnectionFlow::Expired | ProviderConnectionFlow::Denied)
                    if canceled =>
                {
                    close_modal(state);
                }
                Ok(ProviderConnectionFlow::Pending { .. }) | Err(_) if canceled => {
                    close_modal(state);
                    state.save_error = Some(feedback("网关未确认取消授权"));
                }
                Ok(ProviderConnectionFlow::Expired) => {
                    modal.flow = None;
                    state.connect_error = Some(feedback("授权已过期，请重新连接"));
                }
                Ok(ProviderConnectionFlow::Denied) => {
                    modal.flow = None;
                    state.connect_error = Some(feedback("授权已被拒绝，请重新连接"));
                }
                Ok(ProviderConnectionFlow::Pending { .. }) => {
                    state.connect_error = Some(feedback("网关返回了无效的连接状态"));
                }
                Err(error) => state.connect_error = Some(error),
            }
        }
        _ => {}
    }
    Task::none()
}

fn connected(
    state: &mut ProviderSettingsState,
    endpoint: GatewayEndpoint,
    config: ConfigAccess,
    connection: model_types::ProviderConnectionSummary,
) -> Task<Message> {
    let Some(modal) = &mut state.connect_modal else { return Task::none() };
    if connection.provider_id != modal.provider_id
        || Some(connection.method_id.as_str()) != modal.selected_method.as_deref()
    {
        modal.busy = false;
        modal.close_requested = false;
        state.connect_error = Some(feedback("网关返回了无效的连接状态"));
        return Task::none();
    }

    modal.flow = None;
    modal.busy = true;
    state.loading = true;
    Task::perform(
        async move {
            select_first_connection(&gateway(endpoint.clone())?, &connection).await?;
            crate::provider_tasks::load_settings(endpoint, config).await
        },
        |result| Message::Settings(SettingsMessage::ProviderConnectDone(result)),
    )
}
