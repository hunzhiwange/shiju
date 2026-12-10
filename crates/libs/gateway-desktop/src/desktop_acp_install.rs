//! 在网关主机安装固定白名单中的 ACP 包。
use axum::{
    body::Bytes,
    Json,
    extract::{Path, Query},
    response::{IntoResponse, Response},
};
use acp_agent_registry::builtin_agent_install_unavailable_reason;
use acp_agent_registry::python;
use gateway_desktop_settings::{
    AcpInstallInstructions, AcpInstallReport, AcpInstallTerms, AcpPythonInterpreter, AcpPythonStatus,
};
use gateway_types::ApiError;
use std::sync::{Arc, Mutex};
use tokio_util::sync::CancellationToken;

#[path = "desktop_acp_versions.rs"]
mod versions;

struct AgentInstall {
    agent: String,
    id: Option<String>,
    cancellation: CancellationToken,
    progress: Arc<Mutex<acp_agent_registry::InstallProgress>>,
}

enum ActiveInstall {
    Agent(AgentInstall),
    Python,
}

static INSTALLING: Mutex<Option<ActiveInstall>> = Mutex::new(None);

struct InstallGuard;

impl InstallGuard {
    fn acquire(install: ActiveInstall) -> Result<Self, ApiError> {
        let mut active = INSTALLING.lock().unwrap();
        if active.is_some() {
            return Err(ApiError::bad_request("网关正在安装 ACP 或 Python，请稍后重试"));
        }
        *active = Some(install);
        Ok(Self)
    }
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        *INSTALLING.lock().unwrap() = None;
    }
}

pub(super) async fn python_status() -> Json<AcpPythonStatus> {
    let interpreter = python::check_environment().await.map(|python| AcpPythonInterpreter {
        executable: python.executable,
        version: python.version,
    });
    Json(AcpPythonStatus {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        install_version: python::MANAGED_VERSION.into(),
        install_supported: python::install_supported(),
        restart_required: interpreter.is_some() && python::restart_required(),
        interpreter,
    })
}

pub(super) async fn python_install(_: Json<()>) -> Result<Json<AcpInstallReport>, ApiError> {
    let _guard = InstallGuard::acquire(ActiveInstall::Python)?;
    let mut log = acp_agent_registry::InstallLog::default();
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(600),
        python::install_python(&mut log),
    )
    .await
    .unwrap_or_else(|_| Err("安装 Python 超时".into()));
    Ok(Json(AcpInstallReport {
        success: result.is_ok(),
        message: result.err().unwrap_or_else(|| {
            if python::restart_required() {
                "Python 已安装，请重启网关后再安装 ACP".into()
            } else {
                "网关 Python 环境已就绪".into()
            }
        }),
        steps: log.steps,
    }))
}

#[derive(Default, serde::Deserialize)]
pub(super) struct InstructionsQuery {
    #[serde(default)]
    check_upstream: bool,
}

pub(super) async fn install_get(
    Path(agent): Path<String>,
    Query(query): Query<InstructionsQuery>,
) -> Json<AcpInstallInstructions> {
    let unavailable_reason = builtin_agent_install_unavailable_reason(&agent);
    Json(AcpInstallInstructions {
        supported: unavailable_reason.is_none(),
        shell: if cfg!(windows) { "PowerShell" } else { "POSIX shell" }.into(),
        commands: acp_agent_registry::manual_install_commands(&agent),
        unavailable_reason,
        terms: acp_agent_registry::builtin_agent_install_terms(&agent).map(|terms| AcpInstallTerms {
            agent: terms.agent, version: terms.version, architecture: terms.architecture,
            archive_sha256: terms.archive_sha256, terms_url: terms.terms_url,
        }),
        note: (cfg!(all(target_os = "macos", target_arch = "aarch64")) && agent == "harn")
            .then(|| "在 Apple 芯片的 Mac 上，网关会下载固定版本的 Harn Rust 源码，应用 ShiJu 的 ACP 补丁，再用 Cargo 逐个编译数百个依赖。首次编译可能需要十几分钟。".into()),
        version_info: versions::version_info(&agent, query.check_upstream).await,
    })
}

#[derive(Default, serde::Deserialize)]
pub(super) struct InstallQuery {
    #[serde(default)]
    report: bool,
    install_id: Option<String>,
}

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InstallRequest {
    consent: Option<acp_agent_registry::InstallConsent>,
}

pub(super) async fn install_post(
    Path(agent): Path<String>,
    Query(query): Query<InstallQuery>,
    body: Bytes,
) -> Result<Response, ApiError> {
    if let Some(message) = builtin_agent_install_unavailable_reason(&agent) {
        return Err(ApiError::bad_request(message));
    }
    // Preserve legacy empty-body installers. Any supplied body must be valid,
    // strict JSON; malformed or partial consent is never silently ignored.
    let request: InstallRequest = if body.is_empty() {
        InstallRequest::default()
    } else {
        serde_json::from_slice(&body)
            .map_err(|_| ApiError::bad_request("Invalid ACP installation consent body"))?
    };
    acp_agent_registry::validate_install_consent(&agent, request.consent.as_ref())
        .map_err(ApiError::bad_request)?;
    let cancellation = CancellationToken::new();
    let mut log = acp_agent_registry::InstallLog::default();
    let _guard = InstallGuard::acquire(ActiveInstall::Agent(AgentInstall {
        agent: agent.clone(),
        id: query.install_id,
        cancellation: cancellation.clone(),
        progress: Arc::clone(&log.progress),
    }))?;
    let result = cancellation
        .run_until_cancelled(acp_agent_registry::install_builtin_agent_with_consent(&agent, &mut log, request.consent.as_ref()))
        .await
        .unwrap_or_else(|| Err(gateway_desktop_settings::ACP_INSTALL_CANCELLED.into()));
    let success_message = || format!("{agent} 安装完成，请测试连接；首次使用可能需要登录");
    if query.report {
        let success = result.is_ok();
        let message = result.map_or_else(|error| error, |()| success_message());
        return Ok(Json(AcpInstallReport { success, message, steps: log.steps }).into_response());
    }
    result.map_err(ApiError::bad_request)?;
    Ok(Json(success_message()).into_response())
}

pub(super) async fn install_progress(
    Path(agent): Path<String>,
    Query(query): Query<InstallQuery>,
) -> Json<Option<acp_agent_registry::InstallProgress>> {
    let active = INSTALLING.lock().unwrap();
    let progress = match active.as_ref() {
        Some(ActiveInstall::Agent(install))
            if install.agent == agent && query.install_id.is_some() && install.id == query.install_id =>
        {
            Some(install.progress.lock().unwrap().clone())
        }
        _ => None,
    };
    Json(progress)
}

pub(super) async fn install_delete(
    Path(agent): Path<String>,
    Query(query): Query<InstallQuery>,
) -> Json<bool> {
    let active = INSTALLING.lock().unwrap();
    if let Some(ActiveInstall::Agent(install)) = active.as_ref()
        && install.agent == agent
        && query.install_id.is_some()
        && install.id == query.install_id
    {
        install.cancellation.cancel();
        return Json(true);
    }
    Json(false)
}

#[cfg(test)]
#[path = "desktop_acp_install_tests.rs"]
mod tests;
