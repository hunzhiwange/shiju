use axum::{
    Extension, Json,
    http::{HeaderMap, StatusCode},
};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;
use vw_agent_apps::sessions::{
    cache, providers as p, rollout,
    source::{SourceRegistry, ValidatedSource},
    utils::{TITLE_MAX_CHARS, extract_text, parse_timestamp_to_ms, truncate_summary},
};
use {vw_api_external_session::*, vw_api_transport::TenantScope};

const MAX_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;
const MAX_MESSAGES: usize = 100_000;
pub(super) type Failure = (StatusCode, Json<ExternalSessionError>);
pub(super) fn failure(status: StatusCode, code: ExternalSessionErrorCode) -> Failure {
    (
        status,
        Json(ExternalSessionError {
            code,
            message: match code {
                ExternalSessionErrorCode::Forbidden => "Session read is not authorized",
                ExternalSessionErrorCode::NotFound => "Session is no longer available",
                ExternalSessionErrorCode::Unsupported => "Session read is unsupported",
                ExternalSessionErrorCode::InvalidInput => "Invalid session read request",
                ExternalSessionErrorCode::Conflict => "Session exceeds one-shot read limits",
                _ => "Session source is unavailable or changed; retry the read",
            }
            .into(),
            correlation_id: uuid::Uuid::new_v4().to_string(),
        }),
    )
}
pub(super) async fn read(
    Extension(policy): Extension<super::catalog::Policy>,
    Extension(tenant): Extension<TenantScope>,
    headers: HeaderMap,
    Json(request): Json<SessionMessagesRequest>,
) -> Result<Json<SessionMessagesResponse>, Failure> {
    tokio::task::spawn_blocking(move || execute(policy, tenant, headers, request)).await.map_err(
        |_| failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable),
    )?
}
fn execute(
    policy: super::catalog::Policy,
    tenant: TenantScope,
    headers: HeaderMap,
    request: SessionMessagesRequest,
) -> Result<Json<SessionMessagesResponse>, Failure> {
    let (session, transcript, cached) = resolve(policy, tenant, headers, request)?;
    let id = &session.identity;
    if transcript.approx_bytes() > MAX_PAYLOAD_BYTES || transcript.messages().len() > MAX_MESSAGES {
        return Err(failure(StatusCode::PAYLOAD_TOO_LARGE, ExternalSessionErrorCode::Conflict));
    }
    Ok(Json(SessionMessagesResponse {
        turns: vw_agent_apps::sessions::turns::build_turn_index(
            &vw_agent_apps::sessions::turns::project(transcript.messages(), id.provider),
        ),
        messages: transcript.messages().to_vec(),
        session,
        cached,
        payload_bytes: transcript.approx_bytes(),
        max_payload_bytes: MAX_PAYLOAD_BYTES,
        max_messages: MAX_MESSAGES,
    }))
}
pub(super) fn resolve(
    policy: super::catalog::Policy,
    tenant: TenantScope,
    headers: HeaderMap,
    request: SessionMessagesRequest,
) -> Result<(SessionMeta, std::sync::Arc<cache::Transcript>, bool), Failure> {
    resolve_with_cancel(policy, tenant, headers, request, None)
}

pub(super) fn resolve_with_cancel(
    policy: super::catalog::Policy,
    tenant: TenantScope,
    headers: HeaderMap,
    request: SessionMessagesRequest,
    operation: Option<&vw_agent_apps::apps::lifecycle::operations::Operation>,
) -> Result<(SessionMeta, std::sync::Arc<cache::Transcript>, bool), Failure> {
    resolve_source(policy, tenant, headers, request, operation)
        .map(|(session, transcript, cached, _, _)| (session, transcript, cached))
}

pub(super) fn resolve_source(
    policy: super::catalog::Policy,
    tenant: TenantScope,
    headers: HeaderMap,
    request: SessionMessagesRequest,
    operation: Option<&vw_agent_apps::apps::lifecycle::operations::Operation>,
) -> Result<
    (SessionMeta, std::sync::Arc<cache::Transcript>, bool, ValidatedSource, cache::Fingerprint),
    Failure,
> {
    let checkpoint = || {
        if operation.is_some_and(|op| op.is_cancelled()) {
            Err(failure(StatusCode::CONFLICT, ExternalSessionErrorCode::Cancelled))
        } else {
            Ok(())
        }
    };
    checkpoint()?;
    let id = request.identity;
    if id.scope.tenant_scope() != &tenant {
        return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
    }
    vw_agent_apps::sessions::identity::validate_identity(&id)
        .map_err(|_| failure(StatusCode::BAD_REQUEST, ExternalSessionErrorCode::InvalidInput))?;
    let (_, home, instances) = app_access_service::access::authorize_external_history(
        policy.0.as_deref(),
        &headers,
        &id.scope,
        &id.target_host,
    )
    .map_err(|s| {
        failure(
            s,
            if s == StatusCode::FORBIDDEN {
                ExternalSessionErrorCode::Forbidden
            } else {
                ExternalSessionErrorCode::HostUnreachable
            },
        )
    })?;
    let instance = instances
        .into_iter()
        .find(|i| i.provider == id.provider && i.instance_id == id.instance_id)
        .ok_or_else(|| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    checkpoint()?;
    let (session, root, target) = resolve_direct_session_for_instance(&instance.root, &home, &id)?;
    checkpoint()?;
    if !session.capabilities.read {
        return Err(failure(StatusCode::NOT_IMPLEMENTED, ExternalSessionErrorCode::Unsupported));
    }
    let mut registry = SourceRegistry::new(
        id.scope.clone(),
        id.target_host.clone(),
        id.instance_id.clone(),
        id.provider,
        vec![root],
    )
    .map_err(|_| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    registry
        .register(&session, target)
        .map_err(|_| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    let source = registry
        .resolve(&id)
        .map_err(|_| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    checkpoint()?;
    let fingerprint = cache::source_fingerprint(&source)
        .map_err(|_| failure(StatusCode::CONFLICT, ExternalSessionErrorCode::SourceChanged))?;
    let (transcript, cached) = cache::global()
        .get_or_load(&source, || load(&source, &instance.root, &home))
        .map_err(|_| {
            failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable)
        })?;
    checkpoint()?;
    Ok((session, transcript, cached, source, fingerprint))
}

const MAX_DIRECT_JSON_META_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PI_SESSION_BYTES: u64 = 128 * 1024 * 1024;

pub(super) fn resolve_direct_session_for_instance(
    instance_root: &Path,
    home: &Path,
    id: &ExternalSessionIdentity,
) -> Result<(SessionMeta, PathBuf, PathBuf), Failure> {
    vw_agent_apps::sessions::identity::validate_identity(id)
        .map_err(|_| failure(StatusCode::BAD_REQUEST, ExternalSessionErrorCode::InvalidInput))?;
    validate_root_no_symlinks(instance_root)?;

    let (root, layout) = match id.provider {
        SessionProvider::Pi => {
            let pi = p::pi::PiSessionContext {
                home,
                configured_agent_dir: Some(instance_root),
                env_agent_dir: None,
                env_session_dir: None,
                project_dir: None,
            };
            match p::pi::session_roots(&pi) {
                p::pi::SessionRootResolution::Available { root, layout } => (root, Some(layout)),
                _ => {
                    return Err(failure(
                        StatusCode::NOT_IMPLEMENTED,
                        ExternalSessionErrorCode::Unsupported,
                    ));
                }
            }
        }
        SessionProvider::Omp => {
            let omp = p::omp::OmpSessionContext {
                agent_dir: instance_root,
                native_agent_dir: instance_root,
                profile: None,
                xdg_data_home: None,
                env_session_dir: None,
            };
            match p::omp::session_roots(&omp) {
                p::pi::SessionRootResolution::Available { root, layout } => (root, Some(layout)),
                _ => {
                    return Err(failure(
                        StatusCode::NOT_IMPLEMENTED,
                        ExternalSessionErrorCode::Unsupported,
                    ));
                }
            }
        }
        _ => (instance_root.to_path_buf(), None),
    };

    if id.provider == SessionProvider::Agy
        && let SessionSource::Sqlite { database, .. } = &id.source
    {
        if database != "conversation_summaries.db" {
            return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
        }
        return Err(failure(StatusCode::NOT_IMPLEMENTED, ExternalSessionErrorCode::Unsupported));
    }

    let (relative, allow_dir) = validate_provider_source_layout(id, layout)?;
    let target = validate_direct_path(&root, relative, allow_dir)?;
    let session = load_direct_session_meta(id, instance_root, &root, &target)?;
    Ok((session, root, target))
}

fn validate_root_no_symlinks(path: &Path) -> Result<(), Failure> {
    if !path.is_absolute()
        || path.components().any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) => {
                return Err(failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    ExternalSessionErrorCode::StorageUnavailable,
                ));
            }
        }
    }
    Ok(())
}

fn validate_no_symlinks(path: &Path) -> Result<(), Failure> {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound));
            }
            Err(_) => {
                return Err(failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    ExternalSessionErrorCode::StorageUnavailable,
                ));
            }
        }
    }
    Ok(())
}

fn validate_direct_path(root: &Path, relative: &str, allow_dir: bool) -> Result<PathBuf, Failure> {
    let rel = Path::new(relative);
    if !root.is_absolute()
        || relative.is_empty()
        || relative.contains('\0')
        || rel.components().any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(failure(StatusCode::BAD_REQUEST, ExternalSessionErrorCode::InvalidInput));
    }
    validate_no_symlinks(root)?;
    let target = root.join(rel);
    validate_no_symlinks(&target)?;
    let metadata = std::fs::metadata(&target).map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound)
        } else {
            failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable)
        }
    })?;
    if !metadata.is_file() && !(allow_dir && metadata.is_dir()) {
        return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
    }
    let canonical_root = std::fs::canonicalize(root)
        .map_err(|_| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    let canonical_target = std::fs::canonicalize(&target)
        .map_err(|_| failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden))?;
    if !canonical_target.starts_with(&canonical_root) || canonical_target == canonical_root {
        return Err(failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden));
    }
    Ok(target)
}

fn normal_parts(relative: &str) -> Result<Vec<&str>, Failure> {
    let mut parts = Vec::new();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_str().ok_or_else(|| {
                    failure(StatusCode::BAD_REQUEST, ExternalSessionErrorCode::InvalidInput)
                })?;
                parts.push(text);
            }
            _ => {
                return Err(failure(
                    StatusCode::BAD_REQUEST,
                    ExternalSessionErrorCode::InvalidInput,
                ));
            }
        }
    }
    Ok(parts)
}

fn is_dsh_session_filename(name: &str) -> bool {
    name.strip_prefix("session.v")
        .and_then(|rest| rest.strip_suffix(".jsonl.zstd").or_else(|| rest.strip_suffix(".jsonl")))
        .and_then(|ver| ver.parse::<u64>().ok())
        .is_some()
}

fn is_valid_agy_session_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_valid_kimi_session_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', '\0'])
}

fn validate_provider_source_layout<'a>(
    id: &'a ExternalSessionIdentity,
    layout: Option<p::pi::SessionLayout>,
) -> Result<(&'a str, bool), Failure> {
    let forbidden = || failure(StatusCode::FORBIDDEN, ExternalSessionErrorCode::Forbidden);
    match (&id.provider, &id.source) {
        (SessionProvider::Claude, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            let name = parts.last().copied().unwrap_or_default();
            if parts.len() < 2
                || parts[0] != "projects"
                || !name.ends_with(".jsonl")
                || name.starts_with("agent-")
                || name == "journal.jsonl"
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Codex, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            if parts.len() < 2
                || !matches!(parts[0], "sessions" | "archived_sessions")
                || !rollout::is_rollout_file(Path::new(relative_path))
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Opencode, SessionSource::Sqlite { database, record_id }) => {
            if database != "opencode.db" || record_id != &id.session_id.0 {
                return Err(forbidden());
            }
            Ok((database, false))
        }
        (SessionProvider::Opencode, SessionSource::File { relative_path }) => {
            let expected = format!("message/{}", id.session_id.0);
            if relative_path != &expected {
                return Err(forbidden());
            }
            Ok((relative_path, true))
        }
        (SessionProvider::Hermes, SessionSource::Sqlite { database, record_id }) => {
            if database != "state.db" || record_id != &id.session_id.0 {
                return Err(forbidden());
            }
            Ok((database, false))
        }
        (SessionProvider::Hermes, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            let ext = Path::new(relative_path).extension().and_then(|v| v.to_str());
            if parts.len() != 2 || parts[0] != "sessions" || !matches!(ext, Some("jsonl" | "json"))
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Pi | SessionProvider::Omp, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            let ext = Path::new(relative_path).extension().and_then(|v| v.to_str());
            let expected_len = match layout {
                Some(p::pi::SessionLayout::Flat) => 1,
                Some(p::pi::SessionLayout::ProjectDirectories) => 2,
                None => return Err(forbidden()),
            };
            if parts.len() != expected_len || ext != Some("jsonl") {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Gemini, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            let ext = Path::new(relative_path).extension().and_then(|v| v.to_str());
            if parts.len() != 4
                || parts[0] != "tmp"
                || parts[2] != "chats"
                || !matches!(ext, Some("json" | "jsonl"))
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Openclaw, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            let ext = Path::new(relative_path).extension().and_then(|v| v.to_str());
            if parts.len() != 4
                || parts[0] != "agents"
                || parts[2] != "sessions"
                || ext != Some("jsonl")
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Grokbuild, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            if parts.len() < 2
                || !matches!(parts[0], "sessions" | "archived_sessions")
                || parts.last().copied() != Some("summary.json")
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Kimi, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            if parts.len() != 6
                || parts[0] != "sessions"
                || parts[2] != id.session_id.0
                || !is_valid_kimi_session_id(parts[2])
                || parts[3] != "agents"
                || parts[4] != "main"
                || parts[5] != "wire.jsonl"
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Mcode, SessionSource::Sqlite { database, record_id }) => {
            if database != "v2/sqlite/runtime-state.sqlite" || record_id != &id.session_id.0 {
                return Err(forbidden());
            }
            Ok((database, false))
        }
        (SessionProvider::Dsh, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            if parts.len() != 4 || parts[0] != "sessions" || !is_dsh_session_filename(parts[3]) {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        (SessionProvider::Agy, SessionSource::File { relative_path }) => {
            let parts = normal_parts(relative_path)?;
            if parts.len() != 4
                || parts[0] != id.session_id.0
                || !is_valid_agy_session_id(parts[0])
                || parts[1] != ".system_generated"
                || parts[2] != "logs"
                || parts[3] != "transcript_full.jsonl"
            {
                return Err(forbidden());
            }
            Ok((relative_path, false))
        }
        _ => Err(forbidden()),
    }
}

fn load_direct_session_meta(
    id: &ExternalSessionIdentity,
    instance_root: &Path,
    root: &Path,
    target: &Path,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);

    match id.provider {
        SessionProvider::Claude => {
            let meta = p::claude::scan_session_file(target, id)
                .map_err(|_| unavailable())?
                .ok_or_else(not_found)?;
            if meta.identity != *id {
                return Err(not_found());
            }
            Ok(meta)
        }
        SessionProvider::Codex => load_direct_codex_meta(target, id),
        SessionProvider::Opencode => match &id.source {
            SessionSource::Sqlite { .. } => load_direct_opencode_sqlite_meta(instance_root, id),
            SessionSource::File { .. } => Ok(SessionMeta {
                identity: id.clone(),
                capabilities: SessionCapabilities {
                    read: true,
                    delete: true,
                    resume: true,
                    export_markdown: true,
                },
                title: None,
                summary: None,
                project_dir: None,
                created_at: None,
                last_active_at: None,
                source_path: Some(target.to_string_lossy().into_owned()),
            }),
        },
        SessionProvider::Hermes => match &id.source {
            SessionSource::Sqlite { .. } => load_direct_hermes_sqlite_meta(target, id),
            SessionSource::File { .. } => {
                let meta = p::hermes::parse_jsonl_session(target, id).ok_or_else(not_found)?;
                if meta.identity != *id {
                    return Err(not_found());
                }
                Ok(meta)
            }
        },
        SessionProvider::Pi => load_direct_pi_or_omp_meta(target, id, false),
        SessionProvider::Omp => load_direct_pi_or_omp_meta(target, id, true),
        SessionProvider::Gemini => load_direct_gemini_meta(target, id),
        SessionProvider::Openclaw => {
            let meta = p::openclaw::parse_session(target, None, id).ok_or_else(not_found)?;
            if meta.identity != *id {
                return Err(not_found());
            }
            Ok(meta)
        }
        SessionProvider::Grokbuild => load_direct_grokbuild_meta(target, id),
        SessionProvider::Kimi => load_direct_kimi_meta(target, id),
        SessionProvider::Mcode => load_direct_mcode_meta(instance_root, id),
        SessionProvider::Dsh => load_direct_dsh_meta(target, id),
        SessionProvider::Agy => load_direct_agy_meta(root, target, id),
    }
}

fn infer_uuid_from_filename(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    name.as_bytes()
        .windows(36)
        .filter_map(|v| std::str::from_utf8(v).ok())
        .find(|s| uuid::Uuid::parse_str(s).is_ok())
        .map(str::to_owned)
}

fn load_direct_codex_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let reader = rollout::open_reader(target).map_err(|_| unavailable())?;

    let mut session_id: Option<String> = None;
    let mut project_dir: Option<String> = None;
    let mut created_at: Option<i64> = None;
    let mut first_user_message: Option<String> = None;

    for line in reader.lines().take(10) {
        let Ok(line) = line else {
            break;
        };
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if created_at.is_none() {
            created_at = value.get("timestamp").and_then(parse_timestamp_to_ms);
        }
        if value.get("type").and_then(Value::as_str) == Some("session_meta")
            && let Some(payload) = value.get("payload")
        {
            if payload
                .get("source")
                .and_then(Value::as_object)
                .is_some_and(|source| source.contains_key("subagent"))
            {
                return Err(not_found());
            }
            if session_id.is_none() {
                session_id = payload.get("id").and_then(Value::as_str).map(str::to_owned);
            }
            if project_dir.is_none() {
                project_dir = payload.get("cwd").and_then(Value::as_str).map(str::to_owned);
            }
            if let Some(ts) = payload.get("timestamp").and_then(parse_timestamp_to_ms) {
                created_at.get_or_insert(ts);
            }
        }
        if first_user_message.is_none()
            && value.get("type").and_then(Value::as_str) == Some("response_item")
            && let Some(payload) = value.get("payload")
            && payload.get("type").and_then(Value::as_str) == Some("message")
            && payload.get("role").and_then(Value::as_str) == Some("user")
        {
            let text = payload.get("content").map(extract_text).unwrap_or_default();
            let trimmed = text.trim();
            if !trimmed.is_empty()
                && !trimmed.starts_with("# AGENTS.md")
                && !trimmed.starts_with("<environment_context>")
            {
                first_user_message = Some(truncate_summary(trimmed, TITLE_MAX_CHARS));
            }
        }
        if session_id.is_some()
            && project_dir.is_some()
            && created_at.is_some()
            && first_user_message.is_some()
        {
            break;
        }
    }

    let resolved_id =
        session_id.or_else(|| infer_uuid_from_filename(target)).ok_or_else(not_found)?;
    if resolved_id != id.session_id.0 {
        return Err(not_found());
    }
    let last_active_at = std::fs::metadata(target)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
        .or(created_at);
    let title = first_user_message.or_else(|| {
        project_dir
            .as_deref()
            .and_then(|dir| Path::new(dir).file_name()?.to_str().map(str::to_owned))
    });
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: true,
            resume: true,
            export_markdown: true,
        },
        title,
        summary: None,
        project_dir,
        created_at,
        last_active_at,
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn sqlite_table_exists(conn: &Connection, table: &str) -> bool {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
        [table],
        |row| row.get(0),
    )
    .unwrap_or(false)
}

fn load_direct_opencode_sqlite_meta(
    instance_root: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let (conn, path) = p::opencode_sqlite::open(instance_root).map_err(|_| unavailable())?;
    let session_id = id.session_id.0.as_str();
    let row = if sqlite_table_exists(&conn, "session_v2")
        && sqlite_table_exists(&conn, "session_message")
    {
        conn.query_row(
            "SELECT COALESCE(s.title, ''), s.directory, s.time_created, \
             MAX(s.time_updated, COALESCE((SELECT MAX(m.time_updated) FROM session_message m WHERE m.session_id = s.id), s.time_updated)) \
             FROM session_v2 s WHERE s.id = ?1 LIMIT 1",
            [session_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
        )
        .optional()
        .map_err(|_| unavailable())?
        .or_else(|| {
            if !sqlite_table_exists(&conn, "session") {
                return None;
            }
            conn.query_row(
                "SELECT COALESCE(title, ''), directory, time_created, time_updated FROM session WHERE id = ?1 LIMIT 1",
                [session_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
            )
            .optional()
            .ok()
            .flatten()
        })
    } else if sqlite_table_exists(&conn, "session") {
        conn.query_row(
            "SELECT COALESCE(title, ''), directory, time_created, time_updated FROM session WHERE id = ?1 LIMIT 1",
            [session_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?)),
        )
        .optional()
        .map_err(|_| unavailable())?
    } else {
        return Err(unavailable());
    };

    let (title, directory, created, updated) = row.ok_or_else(not_found)?;
    let title = if title.trim().is_empty() {
        Path::new(&directory).file_name().map(|v| v.to_string_lossy().into_owned())
    } else {
        Some(title)
    };
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: true,
            resume: true,
            export_markdown: true,
        },
        summary: title.clone(),
        title,
        project_dir: (!directory.is_empty()).then_some(directory),
        created_at: Some(created),
        last_active_at: Some(updated),
        source_path: Some(path.to_string_lossy().into_owned()),
    })
}

fn load_direct_hermes_sqlite_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let conn = Connection::open_with_flags(
        target,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| unavailable())?;
    conn.busy_timeout(Duration::from_secs(2)).map_err(|_| unavailable())?;

    let columns: Vec<String> = {
        let mut stmt = conn.prepare("PRAGMA table_info(sessions)").map_err(|_| unavailable())?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(1)).map_err(|_| unavailable())?;
        rows.flatten().collect()
    };
    if columns.is_empty() {
        return Err(not_found());
    }

    let row_value: Option<Value> = conn
        .query_row("SELECT * FROM sessions WHERE id = ?1 LIMIT 1", [&id.session_id.0], |row| {
            let mut map = serde_json::Map::new();
            for (i, col) in columns.iter().enumerate() {
                if let Ok(val) = row.get::<_, String>(i) {
                    map.insert(col.clone(), Value::String(val));
                } else if let Ok(val) = row.get::<_, i64>(i) {
                    map.insert(col.clone(), Value::Number(val.into()));
                } else if let Ok(val) = row.get::<_, f64>(i) {
                    if let Some(n) = serde_json::Number::from_f64(val) {
                        map.insert(col.clone(), Value::Number(n));
                    }
                } else {
                    map.insert(col.clone(), Value::Null);
                }
            }
            Ok(Value::Object(map))
        })
        .optional()
        .map_err(|_| unavailable())?;
    let row = row_value.ok_or_else(not_found)?;
    let get_str = |name: &str| {
        row.get(name).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned)
    };
    let parse_ts = |value: &Value| -> Option<i64> {
        if let Some(n) = value.as_f64() {
            return if n > 1_000_000_000_000.0 {
                Some(n as i64)
            } else {
                Some((n * 1000.0) as i64)
            };
        }
        parse_timestamp_to_ms(value)
    };
    let created_at = row.get("started_at").or_else(|| row.get("created_at")).and_then(parse_ts);
    let last_active_at = row
        .get("last_activity_at")
        .filter(|v| !v.is_null())
        .or_else(|| row.get("ended_at"))
        .or_else(|| row.get("updated_at"))
        .and_then(parse_ts)
        .or(created_at);
    let title = get_str("title").map(|s| truncate_summary(&s, TITLE_MAX_CHARS));
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: true,
            resume: false,
            export_markdown: true,
        },
        title,
        summary: None,
        project_dir: get_str("cwd").or_else(|| get_str("directory")),
        created_at,
        last_active_at,
        source_path: Some(format!("sqlite:{}#{}", target.display(), id.session_id.0)),
    })
}

fn load_direct_pi_or_omp_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
    is_omp: bool,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let meta = std::fs::metadata(target).map_err(|_| unavailable())?;
    if meta.len() > MAX_PI_SESSION_BYTES {
        return Err(unavailable());
    }
    let file = std::fs::File::open(target).map_err(|_| unavailable())?;
    let mut explicit_title: Option<String> = None;
    let mut header_value: Option<Value> = None;
    for line in BufReader::new(file).lines().take(16) {
        let Ok(line) = line else {
            break;
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if is_omp && value.get("type").and_then(Value::as_str) == Some("title") {
            explicit_title = value
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            continue;
        }
        header_value = Some(value);
        break;
    }
    let header = header_value.ok_or_else(not_found)?;
    if header.get("type").and_then(Value::as_str) != Some("session") {
        return Err(not_found());
    }
    let header_id =
        header.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(not_found)?;
    if header_id != id.session_id.0 {
        return Err(not_found());
    }
    let cwd =
        header.get("cwd").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned);
    let created_at = header.get("timestamp").and_then(parse_timestamp_to_ms);
    let title = explicit_title.or_else(|| {
        header
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    });
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: !is_omp,
            resume: true,
            export_markdown: true,
        },
        title,
        summary: None,
        project_dir: cwd,
        created_at,
        last_active_at: created_at,
        source_path: target.to_str().map(str::to_owned),
    })
}

fn load_direct_gemini_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let data = std::fs::read_to_string(target).map_err(|_| unavailable())?;
    let value = p::gemini::parse_session_document(&data).ok_or_else(unavailable)?;
    let session_id = value
        .get("sessionId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(not_found)?;
    if session_id != id.session_id.0 {
        return Err(not_found());
    }
    let project_dir = target
        .parent()
        .and_then(Path::parent)
        .map(|project| project.join(".project_root"))
        .and_then(|root_file| {
            let meta = std::fs::symlink_metadata(&root_file).ok()?;
            if meta.is_file() && !meta.file_type().is_symlink() {
                std::fs::read_to_string(root_file).ok()
            } else {
                None
            }
        });
    let created_at = value.get("startTime").and_then(parse_timestamp_to_ms);
    let last_active_at = value.get("lastUpdated").and_then(parse_timestamp_to_ms).or(created_at);
    let title = value
        .get("messages")
        .and_then(Value::as_array)
        .and_then(|messages| {
            messages
                .iter()
                .filter(|m| m.get("type").and_then(Value::as_str) == Some("user"))
                .map(|m| m.get("content").map(extract_text).unwrap_or_default())
                .find(|text| {
                    let trimmed = text.trim();
                    !trimmed.is_empty()
                        && !trimmed.starts_with('/')
                        && !trimmed.starts_with('?')
                        && !trimmed.starts_with("<session_context>")
                        && !trimmed.starts_with("<hook_context>")
                })
        })
        .map(|text| truncate_summary(&text, 160));
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            resume: true,
            delete: true,
            export_markdown: true,
        },
        summary: title.clone(),
        title,
        project_dir,
        created_at,
        last_active_at,
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn load_direct_grokbuild_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    if std::fs::metadata(target).map_err(|_| unavailable())?.len() > MAX_DIRECT_JSON_META_BYTES {
        return Err(unavailable());
    }
    let text = std::fs::read_to_string(target).map_err(|_| unavailable())?;
    let value: Value = serde_json::from_str(&text).map_err(|_| unavailable())?;
    let info_id = value
        .pointer("/info/id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(not_found)?;
    if info_id != id.session_id.0 {
        return Err(not_found());
    }
    let generated_title =
        value.get("generated_title").and_then(Value::as_str).filter(|v| !v.trim().is_empty());
    let session_summary =
        value.get("session_summary").and_then(Value::as_str).filter(|v| !v.trim().is_empty());
    let title = generated_title.or(session_summary).map(|v| truncate_summary(v, TITLE_MAX_CHARS));
    let created_at = value.get("created_at").and_then(parse_timestamp_to_ms);
    let last_active_at = value
        .get("last_active_at")
        .or_else(|| value.get("updated_at"))
        .and_then(parse_timestamp_to_ms);
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: true,
            resume: true,
            export_markdown: true,
        },
        title,
        summary: session_summary.map(|v| truncate_summary(v, 160)),
        project_dir: value.pointer("/info/cwd").and_then(Value::as_str).map(str::to_owned),
        created_at,
        last_active_at,
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn load_direct_kimi_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let session_dir =
        target.parent().and_then(Path::parent).and_then(Path::parent).ok_or_else(not_found)?;
    let state = [session_dir.join("state.json"), session_dir.join("session-meta/state.json")]
        .into_iter()
        .find_map(|path| {
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.is_file()
                || meta.file_type().is_symlink()
                || meta.len() > MAX_DIRECT_JSON_META_BYTES
            {
                return None;
            }
            std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        })
        .ok_or_else(not_found)?;
    if state["archived"].as_bool() == Some(true)
        || state.pointer("/custom/session_kind").and_then(Value::as_str) == Some("child")
    {
        return Err(not_found());
    }
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: true,
            resume: true,
            export_markdown: true,
        },
        title: state.get("title").and_then(Value::as_str).map(str::to_owned),
        summary: state
            .get("lastPrompt")
            .and_then(Value::as_str)
            .map(|s| s.chars().take(200).collect()),
        project_dir: state
            .get("cwd")
            .or_else(|| state.get("workDir"))
            .or_else(|| state.pointer("/custom/cwd"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        created_at: state.get("createdAt").and_then(parse_timestamp_to_ms),
        last_active_at: state.get("updatedAt").and_then(parse_timestamp_to_ms),
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn load_direct_mcode_meta(
    instance_root: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let conn =
        p::mcode::open_database(instance_root).map_err(|_| unavailable())?.ok_or_else(not_found)?;
    let row = conn
        .query_row(
            "SELECT session_id, title, workspace_dir, created_at_ms, updated_at_ms \
             FROM local_runtime_sessions \
             WHERE session_id = ?1 AND visibility <> 'hidden' AND archived = 0 \
               AND parent_session_id IS NULL AND session_kind NOT IN ('peek', 'channel', 'cron') \
             LIMIT 1",
            [&id.session_id.0],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<i64>>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|_| unavailable())?;
    let (session_id, title, project_dir, created_at, last_active_at) = row.ok_or_else(not_found)?;
    let resume = !session_id.is_empty()
        && session_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: false,
            resume,
            export_markdown: true,
        },
        source_path: Some(format!("mcode:{session_id}")),
        title,
        summary: None,
        project_dir,
        created_at,
        last_active_at,
    })
}

fn load_direct_dsh_meta(
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let not_found = || failure(StatusCode::NOT_FOUND, ExternalSessionErrorCode::NotFound);
    let unavailable =
        || failure(StatusCode::SERVICE_UNAVAILABLE, ExternalSessionErrorCode::StorageUnavailable);
    let mut project_dir = None;
    let mut created_at = None;
    if target.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
        let file = std::fs::File::open(target).map_err(|_| unavailable())?;
        let mut first_line = String::new();
        BufReader::new(file).read_line(&mut first_line).map_err(|_| unavailable())?;
        let header: Value = serde_json::from_str(&first_line).map_err(|_| not_found())?;
        if !matches!(header.get("type").and_then(Value::as_str), Some("session" | "header")) {
            return Err(not_found());
        }
        let header_id = header
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(not_found)?;
        if header_id != id.session_id.0 {
            return Err(not_found());
        }
        project_dir = header.get("cwd").and_then(Value::as_str).map(str::to_owned);
        created_at = header.get("createdAt").and_then(Value::as_i64);
    }
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: false,
            resume: false,
            export_markdown: true,
        },
        title: None,
        summary: None,
        project_dir,
        created_at,
        last_active_at: None,
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn load_direct_agy_meta(
    root: &Path,
    target: &Path,
    id: &ExternalSessionIdentity,
) -> Result<SessionMeta, Failure> {
    let mut title = None;
    let mut summary = None;
    let summaries_db = root.parent().unwrap_or(root).join("conversation_summaries.db");
    if let Ok(meta) = std::fs::symlink_metadata(&summaries_db)
        && meta.is_file()
        && !meta.file_type().is_symlink()
        && let Ok(conn) = Connection::open_with_flags(&summaries_db, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(Some((db_title, db_preview))) = conn
            .query_row(
                "SELECT title, preview FROM conversation_summaries WHERE conversation_id = ?1 LIMIT 1",
                [&id.session_id.0],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
    {
        if !db_title.trim().is_empty() {
            title = Some(truncate_summary(&db_title, TITLE_MAX_CHARS));
        }
        if !db_preview.trim().is_empty() {
            summary = Some(truncate_summary(&db_preview, 160));
        }
    }
    Ok(SessionMeta {
        identity: id.clone(),
        capabilities: SessionCapabilities {
            read: true,
            delete: false,
            resume: true,
            export_markdown: true,
        },
        title,
        summary,
        project_dir: None,
        created_at: None,
        last_active_at: None,
        source_path: Some(target.to_string_lossy().into_owned()),
    })
}

fn load(
    source: &ValidatedSource,
    instance: &Path,
    home: &Path,
) -> Result<Vec<SessionMessage>, String> {
    let path = source.path();
    let id = &source.identity().session_id.0;
    match source.identity().provider {
        SessionProvider::Claude => p::claude::load_messages(path),
        SessionProvider::Codex => p::codex::load_messages(path),
        SessionProvider::Opencode if source.record_id().is_some() => {
            p::opencode_sqlite::load_messages(instance, id)
        }
        SessionProvider::Opencode => {
            p::opencode::load_messages(instance, id).map_err(|e| e.to_string())
        }
        SessionProvider::Hermes if source.record_id().is_some() => {
            p::hermes_sqlite::load_messages(instance, id)
        }
        SessionProvider::Hermes => p::hermes::load_messages(path),
        SessionProvider::Pi => p::pi::load_messages(
            &p::pi::PiSessionContext {
                home,
                configured_agent_dir: Some(instance),
                env_agent_dir: None,
                env_session_dir: None,
                project_dir: None,
            },
            path,
        ),
        SessionProvider::Omp => p::omp::load_messages(
            &p::omp::OmpSessionContext {
                agent_dir: instance,
                native_agent_dir: instance,
                profile: None,
                xdg_data_home: None,
                env_session_dir: None,
            },
            path,
        ),
        SessionProvider::Gemini => p::gemini::load_messages(
            instance,
            path.strip_prefix(instance).map_err(|_| "Invalid Gemini source")?,
        ),
        SessionProvider::Openclaw => p::openclaw::load_messages(instance, path),
        SessionProvider::Grokbuild => p::grokbuild::load_messages(path),
        SessionProvider::Kimi => p::kimi::load_messages(path),
        SessionProvider::Mcode => p::mcode::load_messages(instance, id),
        SessionProvider::Dsh => p::dsh::load_messages(path),
        SessionProvider::Agy => p::agy::load_messages(path),
    }
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod messages_tests;
