#[path = "cli_view.rs"]
mod view;
pub(crate) use view::overlay;

use crate::app::{
    App, Message,
    i18n::I18n,
    message::{SettingsMessage, ViewMessage, settings::AppsCatalogMessage},
    state::{AgentAppsContext, ToastKind},
};
use desktop_settings_agents::acp_view::native_cli_products;
use desktop_settings_apps::{
    aggregation::Notice,
    system_settings_apps::{
        lifecycle::LifecycleState, lifecycle_update,
        lifecycle_update::LifecycleMessage, lifecycle_view, presentation::source_label,
    },
};
use desktop_ui_controls::system_settings_common::*;
use gateway_app_lifecycle::{AgentAppsLifecycleError, GatewayAppLifecycleClient};
use iced::{Element, Length, Task};
use local_app_auth::HOST_ID;
use std::collections::HashMap;
use vw_api_app_identity::{
    AppId, AppInstallation, AppInstallationEnvironment, AppInstallationRuntimeStatus,
};
use vw_api_app_operations::{
    AppActionPreviewRequest, AppActionTarget, AppLifecycleAction, NativeCliRegistrationRequest,
    NativeCliStatus, NativeCliVersionMode as Mode,
};
use vw_gateway_client::GatewayClient;

#[derive(Default)]
pub(crate) struct State {
    context: Option<AgentAppsContext>,
    epoch: u64,
    generation: u64,
    summary_generation: u64,
    summary: Option<(ReadKey, Option<Result<bool, ReadError>>)>,
    dialog: Option<Dialog>,
    operations: HashMap<AppId, LifecycleState>,
}

#[derive(Default)]
struct Dialog {
    product: Option<AppId>,
    chooser: bool,
    status: Option<NativeCliStatus>,
    error: Option<ReadError>,
    releases: Option<Result<Vec<String>, ReadError>>,
    path_input: String,
    registering: bool,
    registration_error: Option<ReadError>,
    manual: bool,
    previewing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReadKey {
    product: AppId,
    generation: u64,
}

#[derive(Clone, Debug)]
pub(crate) enum Event {
    CheckSummary(Option<AppId>),
    Summary(ReadKey, Result<bool, ReadError>),
    Open(Option<AppId>),
    Close,
    Choose(AppId),
    Refresh,
    Detected(ReadKey, Result<NativeCliStatus, ReadError>),
    Releases(ReadKey, Result<Vec<String>, ReadError>),
    PathInputChanged(String),
    SubmitRegistration,
    RegisterInstallation(String),
    ResetRegistration,
    Registered(ReadKey, bool, Result<NativeCliStatus, ReadError>),
    Manual,
    Start(ReadKey),
    Control(ReadKey, u64, LifecycleMessage),
    Finished(AppId, u64, LifecycleMessage),
}

pub(crate) fn message(event: Event) -> Message {
    Message::Settings(Box::new(SettingsMessage::AppsCatalog(AppsCatalogMessage::NativeCli(event))))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadError {
    Offline,
    Unauthorized,
    Missing,
    Unavailable,
    InvalidPath,
    Mismatch,
    Failed,
}

impl ReadError {
    fn label(self) -> &'static str {
        match self {
            Self::Offline => "网关不可用",
            Self::Unauthorized => "应用管理授权不足，请联系管理员",
            Self::Missing => "网关未找到此原生 CLI，可选择其他应用。",
            Self::Unavailable => "当前网关平台没有可用的 CLI 发行版。",
            Self::InvalidPath => "路径无效或与当前原生 CLI 不匹配，请检查可执行文件路径。",
            Self::Mismatch => "网关返回的应用或主机不匹配，请重新检测。",
            Self::Failed => "加载失败，请重试",
        }
    }
}

impl From<AgentAppsLifecycleError> for ReadError {
    fn from(error: AgentAppsLifecycleError) -> Self {
        match error {
            AgentAppsLifecycleError::Http { status: 401 | 403, .. } => Self::Unauthorized,
            AgentAppsLifecycleError::Http { status: 404, .. } => Self::Missing,
            AgentAppsLifecycleError::Http { status: 422, .. } => Self::Unavailable,
            _ => Self::Failed,
        }
    }
}

fn registration_error(error: AgentAppsLifecycleError) -> ReadError {
    match error {
        AgentAppsLifecycleError::Http { status: 422, .. } => ReadError::InvalidPath,
        other => ReadError::from(other),
    }
}

fn needs_releases(status: &NativeCliStatus) -> bool {
    status.entry.id == AppId::ShiJu
}

fn default_path_input(status: &NativeCliStatus) -> String {
    status
        .registered_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| status.installations.first().map(|inst| inst.path.clone()))
        .unwrap_or_default()
}

impl Dialog {
    fn request(&self) -> Option<AppActionPreviewRequest> {
        let status = self.status.as_ref()?;
        let app_id = status.entry.id;
        if app_id == AppId::ShiJu
            || Some(app_id) != self.product
            || status.version_mode != Mode::InPlace
        {
            return None;
        }
        let (action, target) = match &status.managed_installation {
            Some(id) if status.can_update => {
                let instance = status.installations.iter().find(|inst| &inst.id == id)?;
                (
                    AppLifecycleAction::Update,
                    AppActionTarget::Installation { installation_id: instance.id.clone() },
                )
            }
            None if status.can_install && status.installations.is_empty() => (
                AppLifecycleAction::Install,
                AppActionTarget::Environment { environment: status.environment.clone() },
            ),
            _ => return None,
        };
        Some(AppActionPreviewRequest { app_id, action, target })
    }
}

fn matches_product(status: &NativeCliStatus, product: AppId) -> bool {
    status.entry.id == product && status.installations.iter().all(|inst| {
        inst.app_id == product && inst.target_host_id == HOST_ID
    })
}

impl State {
    pub(crate) fn summary_label(&self, product: AppId) -> &'static str {
        match self.summary {
            Some((key, result)) if key.product == product => match result {
                None => "检测中",
                Some(Ok(true)) => "已安装",
                Some(Ok(false)) => "未安装",
                Some(Err(error)) => error.label(),
            },
            _ => "未知",
        }
    }

    fn check_summary(&mut self, product: Option<AppId>, client: Option<&GatewayClient>) -> Task<Event> {
        self.summary_generation = self.summary_generation.wrapping_add(1);
        self.summary = None;
        let Some(product) = product else { return Task::none() };
        let key = ReadKey { product, generation: self.summary_generation };
        self.summary = Some((key, None));
        let Some(client) = client else {
            self.summary = Some((key, Some(Err(ReadError::Offline))));
            return Task::none();
        };
        let sdk = GatewayAppLifecycleClient::new(client.transport().clone());
        Task::perform(async move {
            let status = sdk.native_cli_status(HOST_ID, product).await.map_err(ReadError::from)?;
            if !matches_product(&status, product) {
                return Err(ReadError::Mismatch);
            }
            Ok(!status.installations.is_empty())
        }, move |result| Event::Summary(key, result))
    }

    pub(crate) fn gateway_changed(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            summary_generation: self.summary_generation.wrapping_add(1),
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }

    fn key(&self) -> Option<ReadKey> {
        Some(ReadKey { product: self.dialog.as_ref()?.product?, generation: self.generation })
    }

    fn dismiss(&mut self) {
        if let Some(dialog) = self.dialog.take()
            && dialog.previewing
            && let Some(flow) = dialog.product.and_then(|id| self.operations.get_mut(&id))
        {
            flow.invalidate();
        }
        self.generation = self.generation.wrapping_add(1);
    }

    fn open(
        &mut self,
        product: Option<AppId>,
        chooser: bool,
        client: Option<&GatewayClient>,
    ) -> Task<Event> {
        self.dismiss();
        self.dialog = Some(Dialog { product, chooser, ..Default::default() });
        let Some(key) = self.key() else { return Task::none() };
        self.operations.entry(key.product).or_default();
        let Some(client) = client else {
            return Task::done(Event::Detected(key, Err(ReadError::Offline)));
        };
        let sdk = GatewayAppLifecycleClient::new(client.transport().clone());
        Task::perform(
            async move { sdk.native_cli_status(HOST_ID, key.product).await.map_err(ReadError::from) },
            move |result| Event::Detected(key, result),
        )
    }

    fn refresh(&mut self, client: Option<&GatewayClient>) -> Task<Event> {
        let Some(dialog) = self.dialog.as_ref() else { return Task::none() };
        let (product, chooser, manual) = (dialog.product, dialog.chooser, dialog.manual);
        let task = self.open(product, chooser, client);
        if let Some(dialog) = &mut self.dialog {
            dialog.manual = manual;
        }
        task
    }

    fn detected(
        &mut self,
        key: ReadKey,
        result: Result<NativeCliStatus, ReadError>,
        client: Option<&GatewayClient>,
    ) -> Task<Event> {
        if self.key() != Some(key) {
            return Task::none();
        }
        let Some(dialog) = &mut self.dialog else { return Task::none() };
        let status = match result {
            Ok(status) if matches_product(&status, key.product) => status,
            Ok(_) => {
                dialog.error = Some(ReadError::Mismatch);
                return Task::none();
            }
            Err(error) => {
                dialog.error = Some(error);
                dialog.chooser |= error == ReadError::Missing;
                return Task::none();
            }
        };
        let query = needs_releases(&status);
        dialog.path_input = default_path_input(&status);
        dialog.registering = false;
        dialog.registration_error = None;
        dialog.error = None;
        dialog.status = Some(status);
        if !query {
            return Task::none();
        }
        let Some(client) = client else {
            return Task::done(Event::Releases(key, Err(ReadError::Offline)));
        };
        let sdk = GatewayAppLifecycleClient::new(client.transport().clone());
        Task::perform(
            async move { sdk.native_cli_releases(HOST_ID, key.product).await.map_err(ReadError::from) },
            move |result| Event::Releases(key, result),
        )
    }

    fn register_path(
        &mut self,
        key: ReadKey,
        path: Option<String>,
        is_reset: bool,
        client: Option<&GatewayClient>,
        notice: &mut Option<Notice>,
    ) -> Task<Event> {
        if key.product == AppId::ShiJu {
            return Task::none();
        }
        if self
            .operations
            .get(&key.product)
            .is_some_and(|flow| flow.active() || flow.preview.is_some())
        {
            return Task::none();
        }
        let Some(dialog) = &mut self.dialog else { return Task::none() };
        if dialog.status.is_none() || dialog.registering || dialog.previewing {
            return Task::none();
        }
        let Some(client) = client else {
            dialog.registration_error = Some(ReadError::Offline);
            *notice = Some(Notice::Error(desktop_i18n::format::Message::new(
                ReadError::Offline.label(),
                vec![],
            )));
            return Task::none();
        };
        dialog.registering = true;
        dialog.registration_error = None;
        let sdk = GatewayAppLifecycleClient::new(client.transport().clone());
        let request = NativeCliRegistrationRequest { path };
        Task::perform(
            async move {
                sdk.register_native_cli(HOST_ID, key.product, &request)
                    .await
                    .map_err(registration_error)
            },
            move |result| Event::Registered(key, is_reset, result),
        )
    }

    fn handle(
        &mut self,
        event: Event,
        client: Option<GatewayClient>,
        notice: &mut Option<Notice>,
        invalidate: &mut bool,
    ) -> Task<Event> {
        if let Some(client) = &client {
            let current = AgentAppsContext {
                gateway: client.endpoint().base_url(),
                tenant: client.endpoint().tenant_scope().clone(),
                project: None,
            };
            if self.context.as_ref().is_some_and(|previous| previous != &current) {
                self.gateway_changed();
            }
            self.context = Some(current);
        }
        if client.is_none() && matches!(event, Event::Control(_, _, LifecycleMessage::Close)) {
            self.dismiss();
            return Task::none();
        }
        if client.is_none() && matches!(event, Event::Start(_) | Event::Control(..)) {
            *notice = Some(Notice::Error(desktop_i18n::format::Message::new("网关不可用", vec![])));
            return Task::none();
        }
        let key = self.key();
        let (product, event) = match event {
            Event::CheckSummary(product) => return self.check_summary(product, client.as_ref()),
            Event::Summary(request, result) => {
                if let Some((key, value)) = &mut self.summary
                    && *key == request
                {
                    *value = Some(if client.is_some() { result } else { Err(ReadError::Offline) });
                }
                return Task::none();
            }
            Event::Open(product) => return self.open(product, product.is_none(), client.as_ref()),
            Event::Close => {
                self.dismiss();
                return Task::none();
            }
            Event::Choose(product) => {
                if self.dialog.as_ref().is_some_and(|d| d.chooser)
                    && native_cli_products().any(|entry| entry.id == product)
                {
                    return self.open(Some(product), true, client.as_ref());
                }
                return Task::none();
            }
            Event::Refresh => return self.refresh(client.as_ref()),
            Event::Detected(request, result) => {
                return self.detected(request, result, client.as_ref());
            }
            Event::Releases(request, result) => {
                if key == Some(request)
                    && let Some(dialog) = &mut self.dialog
                {
                    dialog.releases = Some(result);
                }
                return Task::none();
            }
            Event::PathInputChanged(value) => {
                if let Some(dialog) = &mut self.dialog
                    && !dialog.registering
                {
                    dialog.path_input = value;
                    dialog.registration_error = None;
                }
                return Task::none();
            }
            Event::SubmitRegistration => {
                let Some(key) = key else { return Task::none() };
                let Some(path) = self
                    .dialog
                    .as_ref()
                    .map(|dialog| dialog.path_input.trim())
                    .filter(|path| !path.is_empty())
                    .map(str::to_owned)
                else {
                    return Task::none();
                };
                return self.register_path(key, Some(path), false, client.as_ref(), notice);
            }
            Event::RegisterInstallation(path) => {
                let Some(key) = key else { return Task::none() };
                let trimmed = path.trim();
                if trimmed.is_empty() {
                    return Task::none();
                }
                return self.register_path(
                    key,
                    Some(trimmed.to_owned()),
                    false,
                    client.as_ref(),
                    notice,
                );
            }
            Event::ResetRegistration => {
                let Some(key) = key else { return Task::none() };
                return self.register_path(key, None, true, client.as_ref(), notice);
            }
            Event::Registered(request, is_reset, result) => {
                if key != Some(request) {
                    return Task::none();
                }
                let Some(dialog) = &mut self.dialog else { return Task::none() };
                dialog.registering = false;
                let result = if client.is_some() { result } else { Err(ReadError::Offline) };
                match result {
                    Ok(status) if matches_product(&status, request.product) => {
                        dialog.path_input = default_path_input(&status);
                        dialog.registration_error = None;
                        dialog.error = None;
                        dialog.status = Some(status);
                        *invalidate = true;
                        let text = if is_reset {
                            "已清除手动路径并重新自动定位。"
                        } else {
                            "已保存原生 CLI 路径注册。"
                        };
                        *notice = Some(Notice::Success(desktop_i18n::format::Message::new(
                            text,
                            vec![],
                        )));
                    }
                    Ok(_) => {
                        dialog.registration_error = Some(ReadError::Mismatch);
                        *notice = Some(Notice::Error(desktop_i18n::format::Message::new(
                            ReadError::Mismatch.label(),
                            vec![],
                        )));
                    }
                    Err(error) => {
                        dialog.registration_error = Some(error);
                        *notice = Some(Notice::Error(desktop_i18n::format::Message::new(
                            error.label(),
                            vec![],
                        )));
                    }
                }
                return Task::none();
            }
            Event::Manual => {
                if let Some(dialog) = &mut self.dialog {
                    dialog.manual = !dialog.manual;
                }
                return Task::none();
            }
            Event::Start(request) if key == Some(request) => {
                let Some(dialog) = &mut self.dialog else { return Task::none() };
                if dialog.registering {
                    return Task::none();
                }
                let Some(preview) = dialog.request() else { return Task::none() };
                if self
                    .operations
                    .get(&request.product)
                    .is_some_and(|flow| flow.active() || flow.preview.is_some())
                {
                    return Task::none();
                }
                dialog.previewing = true;
                (request.product, LifecycleMessage::Preview(preview))
            }
            Event::Control(request, generation, event) if key == Some(request) => {
                let Some(flow) = self.operations.get(&request.product) else { return Task::none() };
                if flow.generation != generation {
                    return Task::none();
                }
                match event {
                    LifecycleMessage::Confirm => {
                        let Some(dialog) = &mut self.dialog else { return Task::none() };
                        if flow.preview.is_none()
                            || flow.request != dialog.request()
                            || !dialog.previewing
                        {
                            return Task::none();
                        }
                        dialog.previewing = false;
                    }
                    LifecycleMessage::Close => {
                        if let Some(dialog) = &mut self.dialog {
                            dialog.previewing = false;
                        }
                    }
                    LifecycleMessage::Refresh | LifecycleMessage::Cancel => {}
                    _ => return Task::none(),
                }
                (request.product, event)
            }
            Event::Finished(product, epoch, event @ LifecycleMessage::Finished { .. })
                if epoch == self.epoch =>
            {
                (product, event)
            }
            _ => return Task::none(),
        };
        let Some(flow) = self.operations.get_mut(&product) else { return Task::none() };
        let (Some(client), Some(context)) = (client, self.context.clone()) else {
            let previewing = self
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.product == Some(product) && dialog.previewing);
            flow.uncertain |= flow.busy && !previewing && flow.operation.is_none();
            flow.busy = false;
            flow.error = Some("网关不可用".into());
            *notice = Some(Notice::Error(desktop_i18n::format::Message::new("网关不可用", vec![])));
            return Task::none();
        };
        let installations = self
            .dialog
            .as_ref()
            .and_then(|d| d.status.as_ref())
            .filter(|status| status.entry.id == product)
            .map(|status| status.installations.as_slice())
            .unwrap_or_default();
        let epoch = self.epoch;
        let task = lifecycle_update::update(
            flow,
            installations,
            client.clone(),
            context,
            HOST_ID.into(),
            String::new(),
            event,
            notice,
            invalidate,
        )
        .map(move |event| Event::Finished(product, epoch, event));
        if key.is_some_and(|key| key.product == product) {
            if *invalidate {
                return Task::batch([task, self.refresh(Some(&client))]);
            }
            if !flow.busy
                && flow.preview.is_none()
                && let Some(dialog) = &mut self.dialog
            {
                dialog.previewing = false;
            }
        }
        task
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let mut notice = None;
    let mut invalidate = false;
    let task = app
        .native_cli
        .handle(event, crate::app::config::gateway_client().ok(), &mut notice, &mut invalidate)
        .map(message);
    let feedback = match notice {
        Some(Notice::Error(error)) => app.show_message_toast(ToastKind::Error, error),
        Some(Notice::Info(info)) => app.show_message_toast(ToastKind::Info, info),
        Some(Notice::Success(success)) => app.show_message_toast(ToastKind::Success, success),
        Some(Notice::Warning(warning)) => app.show_message_toast(ToastKind::Warning, warning),
        None => Task::none(),
    };
    if invalidate {
        app.native_cli.summary = None;
        return Task::batch([
            task,
            feedback,
            #[cfg(not(target_arch = "wasm32"))]
            crate::app::cli_workbench::refresh_projects(app),
        ]);
    }
    Task::batch([task, feedback])
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
