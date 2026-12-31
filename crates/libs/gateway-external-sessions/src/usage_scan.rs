use std::{
    collections::{HashMap, HashSet},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use vw_agent_apps::{
    sessions::{providers as p, rollout, source::SourceRegistry},
    usage::{self, scan_jobs::*},
};
use {vw_api_external_session::*, vw_api_transport::ProjectScope};

const ERROR_RETRY_BACKOFF: Duration = Duration::from_secs(60);

static SCHEDULES: OnceLock<Mutex<HashMap<ScanOwner, usage::scan_schedule::ScanSchedule>>> =
    OnceLock::new();
static TIMINGS: OnceLock<Mutex<HashMap<ScanOwner, ScheduleTiming>>> = OnceLock::new();
static SCHEDULE_NOTIFY: OnceLock<tokio::sync::Notify> = OnceLock::new();

#[derive(Debug, Clone, Default)]
struct ScheduleTiming {
    paused: bool,
    preferences: Option<usage::source_settings::UsageScanPreferences>,
    refresh_seconds: u32,
    has_enabled_source: bool,
    last_scan: Option<Instant>,
    pending_immediate: bool,
}

impl ScheduleTiming {
    fn next_due(&self, now: Instant) -> Option<Instant> {
        if self.pending_immediate {
            return Some(now);
        }
        if !self.has_enabled_source
            || self.paused
            || self.preferences.is_some_and(|preferences| !preferences.enabled)
        {
            return None;
        }
        let interval_secs = self
            .preferences
            .map(|preferences| preferences.refresh_seconds)
            .unwrap_or(self.refresh_seconds);
        let interval = Duration::from_secs(u64::from(interval_secs.max(1)));
        Some(match self.last_scan {
            Some(last) => last + interval,
            None => now,
        })
    }
}

pub fn schedules() -> &'static Mutex<HashMap<ScanOwner, usage::scan_schedule::ScanSchedule>> {
    SCHEDULES.get_or_init(Default::default)
}

fn timings() -> &'static Mutex<HashMap<ScanOwner, ScheduleTiming>> {
    TIMINGS.get_or_init(Default::default)
}

fn schedule_notify() -> &'static tokio::sync::Notify {
    SCHEDULE_NOTIFY.get_or_init(tokio::sync::Notify::new)
}

pub fn notify_schedule_changed() {
    schedule_notify().notify_one();
}

pub async fn run() {
    let mut rev_rx = agent_usage::events::revision_channel().subscribe();
    let notify = schedule_notify();
    let mut next_due: Option<Instant> = Some(Instant::now());
    loop {
        wait_for_next_cycle(next_due, notify, &mut rev_rx).await;
        let _ = rev_rx.borrow_and_update();
        match tokio::task::spawn_blocking(cycle).await {
            Ok(due) => next_due = due,
            Err(_) => {
                tracing::warn!("usage scan worker failed");
                next_due = Some(Instant::now() + ERROR_RETRY_BACKOFF);
            }
        }
    }
}

async fn wait_for_next_cycle(
    next_due: Option<Instant>,
    notify: &tokio::sync::Notify,
    rev_rx: &mut tokio::sync::watch::Receiver<u64>,
) {
    match next_due {
        Some(deadline) => {
            let now = Instant::now();
            if deadline <= now {
                return;
            }
            let sleep = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline));
            tokio::pin!(sleep);
            tokio::select! {
                _ = &mut sleep => {}
                _ = notify.notified() => {}
                changed = rev_rx.changed() => {
                    if changed.is_err() {
                        notify.notified().await;
                    }
                }
            }
        }
        None => {
            tokio::select! {
                _ = notify.notified() => {}
                changed = rev_rx.changed() => {
                    if changed.is_err() {
                        notify.notified().await;
                    }
                }
            }
        }
    }
}

fn cycle() -> Option<Instant> {
    match cycle_inner() {
        Ok(next_due) => next_due,
        Err(_) => {
            tracing::debug!("usage scan unavailable or unauthorized");
            Some(Instant::now() + ERROR_RETRY_BACKOFF)
        }
    }
}

fn compute_next_due_from_timings(
    timings: &HashMap<ScanOwner, ScheduleTiming>,
    now: Instant,
) -> Option<Instant> {
    timings.values().filter_map(|timing| timing.next_due(now)).min()
}

fn cycle_inner() -> anyhow::Result<Option<Instant>> {
    let mut scopes: HashSet<_> = schedules()
        .lock()
        .map_err(|_| anyhow::anyhow!("usage schedule unavailable"))?
        .keys()
        .map(|owner| owner.scope.clone())
        .collect();
    scopes.insert(agent_usage::context::local_scope(vw_api_transport::TenantScope::default()));
    let mut targets = Vec::new();
    for scope in scopes {
        targets.extend(
            app_access_service::access::usage_scan_targets(&scope)
                .map_err(|_| anyhow::anyhow!("local usage sources unavailable"))?,
        );
    }
    let database = agent_usage::context::database(&agent_paths::paths().home)?;
    agent_usage::context::ensure_usage_store_schema(&database)?;
    let host = agent_usage::context::local_host()?;
    let mut groups: HashMap<ScanOwner, Vec<_>> = HashMap::new();
    for (scope, principal, home, instance) in targets {
        groups
            .entry(ScanOwner { scope, principal, target_host: host.clone() })
            .or_default()
            .push((home, instance));
    }

    let executions = database.with_sqlite_connection(|connection| {
        let mut schedules =
            schedules().lock().map_err(|_| anyhow::anyhow!("usage schedule unavailable"))?;
        let mut timings =
            timings().lock().map_err(|_| anyhow::anyhow!("usage timing unavailable"))?;
        for owner in schedules.keys() {
            groups.entry(owner.clone()).or_default();
        }
        let mut executions = Vec::new();
        for (owner, instances) in groups {
            let schedule = schedules.entry(owner.clone()).or_insert_with(|| {
                usage::scan_schedule::ScanSchedule::new(ScanJobs::default(), owner.clone())
            });
            let timing = timings.entry(owner.clone()).or_default();
            let preferences =
                usage::source_settings::load_scan_preferences(connection, &owner.scope, &host)?;
            schedule.set_preferences(preferences);
            timing.preferences = preferences;

            let mut has_enabled_source = false;
            let mut loaded_settings = Vec::with_capacity(ADAPTERS.len());
            for (adapter, app, provider) in ADAPTERS {
                let settings = usage::source_settings::load_source_settings(
                    connection,
                    &owner.scope,
                    &host,
                    app,
                )?
                .settings;
                has_enabled_source |= settings.scan_enabled
                    && instances.iter().any(|(_, source)| source.provider == provider);
                loaded_settings.push(settings.clone());
                schedule.set_source(adapter, settings);
            }
            timing.has_enabled_source = has_enabled_source;
            timing.refresh_seconds =
                usage::source_settings::scan_refresh_seconds(loaded_settings.into_iter());
            timing.pending_immediate = false;

            let now = Instant::now();
            if let Some(job) = schedule
                .tick(now, has_enabled_source)
                .map_err(|_| anyhow::anyhow!("scan unavailable"))?
            {
                timing.last_scan = Some(now);
                executions.push((owner, instances, schedule.clone(), job));
            }
        }
        Ok(executions)
    })?;

    if !executions.is_empty() {
        database.with_sqlite_connection_mut(|connection| {
            for (owner, instances, schedule, job) in executions {
                let mut codex = None;
                let mut pending: HashMap<ScanAdapter, std::vec::IntoIter<Work>> = HashMap::new();
                schedule
                    .execute(&job, |adapter| {
                        let Some((_, app, provider)) =
                            ADAPTERS.iter().find(|(a, _, _)| *a == adapter)
                        else {
                            return ScanStep::Failed(ScanFailure::InvalidSource);
                        };
                        if let std::collections::hash_map::Entry::Vacant(e) = pending.entry(adapter)
                        {
                            let discovered = discover(&owner.scope, &host, *provider, &instances);
                            match discovered {
                                Ok(files) => {
                                    if adapter == ScanAdapter::Codex {
                                        let paths =
                                            files.iter().map(|work| work.path.clone()).collect();
                                        codex =
                                            Some(usage::codex_lineage::CodexLineage::new(paths));
                                    }
                                    e.insert(files.into_iter());
                                }
                                Err(_) => return ScanStep::Failed(ScanFailure::SourceUnavailable),
                            }
                        }
                        let Some(work) = pending.get_mut(&adapter).and_then(Iterator::next) else {
                            return ScanStep::End;
                        };
                        let key = usage::cursors::UsageCursorKey {
                            target_host: host.clone(),
                            app: (*app).into(),
                            instance_id: work.identity.instance_id.clone(),
                            file_identity: match &work.identity.source {
                                SessionSource::Sqlite { database, .. } => database.clone(),
                                SessionSource::File { relative_path }
                                    if adapter == ScanAdapter::Codex =>
                                {
                                    work.path
                                        .file_name()
                                        .map(|name| name.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| relative_path.clone())
                                }
                                SessionSource::File { relative_path } => relative_path.clone(),
                            },
                        };
                        match dispatch(connection, &owner.scope, &key, &work, codex.as_mut()) {
                            Ok(imported) => ScanStep::Committed(ScanCounts {
                                imported: imported as u64,
                                files_scanned: 1,
                                ..Default::default()
                            }),
                            Err(error) if adapter == ScanAdapter::Codex => {
                                use usage::cursors::UsageCursorError;
                                match error.downcast_ref::<UsageCursorError>() {
                                    Some(
                                        UsageCursorError::Io(_)
                                        | UsageCursorError::SourceChangedDuringScan,
                                    ) => ScanStep::FileFailed(ScanFailure::SourceUnavailable),
                                    Some(UsageCursorError::InvalidRecord) => {
                                        ScanStep::FileFailed(ScanFailure::InvalidSource)
                                    }
                                    Some(UsageCursorError::Storage(_)) => {
                                        ScanStep::Failed(ScanFailure::StorageUnavailable)
                                    }
                                    _ => ScanStep::Failed(ScanFailure::SourceUnavailable),
                                }
                            }
                            Err(_) => ScanStep::Failed(ScanFailure::SourceUnavailable),
                        }
                    })
                    .map_err(|_| anyhow::anyhow!("scan execution unavailable"))?;
            }
            Ok(())
        })?;
    }

    let next_due = {
        let timings = timings().lock().map_err(|_| anyhow::anyhow!("usage timing unavailable"))?;
        compute_next_due_from_timings(&timings, Instant::now())
    };
    Ok(next_due)
}

pub const ADAPTERS: [(ScanAdapter, &str, SessionProvider); 11] = [
    (ScanAdapter::Claude, "claude", SessionProvider::Claude),
    (ScanAdapter::Codex, "codex", SessionProvider::Codex),
    (ScanAdapter::Gemini, "gemini", SessionProvider::Gemini),
    (ScanAdapter::OpenCode, "opencode", SessionProvider::Opencode),
    (ScanAdapter::GrokBuild, "grokbuild", SessionProvider::Grokbuild),
    (ScanAdapter::Pi, "pi", SessionProvider::Pi),
    (ScanAdapter::Omp, "omp", SessionProvider::Omp),
    (ScanAdapter::MCode, "mcode", SessionProvider::Mcode),
    (ScanAdapter::Agy, "agy", SessionProvider::Agy),
    (ScanAdapter::Kimi, "kimi", SessionProvider::Kimi),
    (ScanAdapter::Dsh, "dsh", SessionProvider::Dsh),
];

pub struct Work {
    pub path: PathBuf,
    root: PathBuf,
    pub identity: ExternalSessionIdentity,
    registry: SourceRegistry,
}

struct DiscoveredSource {
    path: PathBuf,
    session_id: String,
    source: SessionSource,
}

fn validate_instance_root(root: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(root.is_absolute(), "instance root must be absolute");
    for ancestor in root.ancestors() {
        match std::fs::symlink_metadata(ancestor) {
            Ok(meta) if meta.file_type().is_symlink() => {
                anyhow::bail!("invalid symlink in instance root");
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => anyhow::bail!("instance root unavailable"),
        }
    }
    Ok(())
}

fn file_stem_or(path: &Path, fallback: &str) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty() && !stem.contains('\0'))
        .map(str::to_owned)
        .unwrap_or_else(|| fallback.to_owned())
}

fn collect_claude_files(dir: &Path, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect_claude_files(&path, files)?;
        } else if kind.is_file()
            && path.extension().and_then(|ext| ext.to_str()) == Some("jsonl")
            && !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("agent-") || name == "journal.jsonl")
        {
            files.push(path);
        }
    }
    Ok(())
}

fn claude_session_id_fast(path: &Path) -> String {
    if let Ok(file) = std::fs::File::open(path) {
        for line in BufReader::new(file).lines().take(5).map_while(Result::ok) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&line)
                && let Some(id) = value
                    .get("sessionId")
                    .and_then(serde_json::Value::as_str)
                    .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
            {
                return id.to_owned();
            }
        }
    }
    file_stem_or(path, "claude")
}

fn collect_codex_files(dir: &Path, depth: usize, files: &mut Vec<PathBuf>) -> anyhow::Result<()> {
    anyhow::ensure!(depth <= 32 && files.len() < 100_000, "Codex discovery limit exceeded");
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_dir() {
            collect_codex_files(&path, depth + 1, files)?;
        } else if kind.is_file() && rollout::is_rollout_file(&path) {
            files.push(path);
        }
    }
    Ok(())
}

fn codex_session_id_fast(path: &Path) -> String {
    if let Some(name) = path.file_name().and_then(|v| v.to_str())
        && let Some(found) = name
            .as_bytes()
            .windows(36)
            .filter_map(|v| std::str::from_utf8(v).ok())
            .find(|s| uuid::Uuid::parse_str(s).is_ok())
    {
        return found.to_owned();
    }
    file_stem_or(path, "codex")
}

fn dsh_generation(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix("session.v")?
        .strip_suffix(".jsonl.zstd")
        .or_else(|| name.strip_prefix("session.v")?.strip_suffix(".jsonl"))?
        .parse()
        .ok()
}

fn dsh_session_id_fast(path: &Path, fallback_dir_name: &str) -> String {
    if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl")
        && let Ok(file) = std::fs::File::open(path)
    {
        let mut first = String::new();
        if BufReader::new(file).read_line(&mut first).is_ok()
            && let Ok(header) = serde_json::from_str::<serde_json::Value>(&first)
            && matches!(
                header.get("type").and_then(serde_json::Value::as_str),
                Some("session" | "header")
            )
            && let Some(id) = header
                .get("id")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
        {
            return id.to_owned();
        }
    }
    if !fallback_dir_name.trim().is_empty() && !fallback_dir_name.contains('\0') {
        fallback_dir_name.to_owned()
    } else {
        file_stem_or(path, "dsh")
    }
}

fn is_valid_agy_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn is_valid_kimi_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', '\0'])
}

fn discover_provider_sources(
    provider: SessionProvider,
    instance_root: &Path,
    home: &Path,
) -> anyhow::Result<(PathBuf, Vec<DiscoveredSource>)> {
    validate_instance_root(instance_root)?;
    let relative_string = |root: &Path, path: &Path| -> anyhow::Result<String> {
        let relative = path.strip_prefix(root)?;
        Ok(relative.to_string_lossy().into_owned())
    };

    match provider {
        SessionProvider::Claude => {
            let mut paths = Vec::new();
            collect_claude_files(&instance_root.join("projects"), &mut paths)?;
            paths.sort();
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(instance_root, &path)?;
                let session_id = claude_session_id_fast(&path);
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Codex => {
            let mut paths = Vec::new();
            collect_codex_files(&instance_root.join("sessions"), 0, &mut paths)?;
            collect_codex_files(&instance_root.join("archived_sessions"), 0, &mut paths)?;
            paths.sort();
            let paths = rollout::dedupe_siblings(paths);
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(instance_root, &path)?;
                let session_id = codex_session_id_fast(&path);
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Gemini => {
            let tmp = instance_root.join("tmp");
            let mut paths = Vec::new();
            match std::fs::symlink_metadata(&tmp) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                    for project in std::fs::read_dir(&tmp)? {
                        let project = project?;
                        if !project.file_type()?.is_dir() {
                            continue;
                        }
                        let chats = project.path().join("chats");
                        match std::fs::symlink_metadata(&chats) {
                            Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {}
                            Ok(_) => anyhow::bail!("invalid Gemini chats directory"),
                            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                            Err(err) => return Err(err.into()),
                        }
                        for entry in std::fs::read_dir(&chats)? {
                            let entry = entry?;
                            if entry.file_type()?.is_file()
                                && p::gemini::is_session_file(&entry.path())
                            {
                                paths.push(entry.path());
                            }
                        }
                    }
                }
                Ok(_) => anyhow::bail!("invalid Gemini tmp directory"),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            paths.sort();
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(instance_root, &path)?;
                let session_id = file_stem_or(&path, "gemini");
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Opencode => {
            let db_path = instance_root.join("opencode.db");
            let mut out = Vec::new();
            match std::fs::symlink_metadata(&db_path) {
                Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
                    out.push(DiscoveredSource {
                        path: db_path,
                        session_id: "opencode".to_owned(),
                        source: SessionSource::Sqlite {
                            database: "opencode.db".to_owned(),
                            record_id: "opencode".to_owned(),
                        },
                    });
                }
                Ok(_) => anyhow::bail!("invalid OpenCode database"),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Grokbuild => {
            let paths = match usage::grokbuild::collect_grokbuild_session_files(instance_root) {
                Ok(paths) => paths,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(err) => return Err(err.into()),
            };
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(instance_root, &path)?;
                let session_id = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|v| v.to_str())
                    .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
                    .map(str::to_owned)
                    .unwrap_or_else(|| "grokbuild".to_owned());
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Pi => {
            let context = p::pi::PiSessionContext {
                home,
                configured_agent_dir: Some(instance_root),
                env_agent_dir: None,
                env_session_dir: None,
                project_dir: None,
            };
            let root = match p::pi::session_roots(&context) {
                p::pi::SessionRootResolution::Available { root, .. } => root,
                _ => anyhow::bail!("Pi source unavailable"),
            };
            let paths = p::pi::session_files(&context)?;
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(&root, &path)?;
                let session_id = file_stem_or(&path, "pi");
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((root, out))
        }
        SessionProvider::Omp => {
            let context = p::omp::OmpSessionContext {
                agent_dir: instance_root,
                native_agent_dir: instance_root,
                profile: None,
                xdg_data_home: None,
                env_session_dir: None,
            };
            let root = match p::omp::session_roots(&context) {
                p::pi::SessionRootResolution::Available { root, .. } => root,
                _ => anyhow::bail!("OMP source unavailable"),
            };
            let paths = p::omp::session_files(&context).map_err(anyhow::Error::msg)?;
            let mut out = Vec::with_capacity(paths.len());
            for path in paths {
                let relative_path = relative_string(&root, &path)?;
                let session_id = file_stem_or(&path, "omp");
                out.push(DiscoveredSource {
                    path,
                    session_id,
                    source: SessionSource::File { relative_path },
                });
            }
            Ok((root, out))
        }
        SessionProvider::Mcode => {
            let db_path = p::mcode::database_path(instance_root).map_err(anyhow::Error::msg)?;
            let mut out = Vec::new();
            match std::fs::symlink_metadata(&db_path) {
                Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
                    out.push(DiscoveredSource {
                        path: db_path,
                        session_id: "mcode".to_owned(),
                        source: SessionSource::Sqlite {
                            database: "v2/sqlite/runtime-state.sqlite".to_owned(),
                            record_id: "mcode".to_owned(),
                        },
                    });
                }
                Ok(_) => anyhow::bail!("invalid MCode database"),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Agy => {
            let mut out = Vec::new();
            let entries = match std::fs::read_dir(instance_root) {
                Ok(entries) => Some(entries),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
                Err(err) => return Err(err.into()),
            };
            if let Some(entries) = entries {
                let canonical_root = instance_root.canonicalize().ok();
                for entry in entries {
                    let entry = entry?;
                    if !entry.file_type()?.is_dir() {
                        continue;
                    }
                    let Some(id) = entry
                        .file_name()
                        .to_str()
                        .filter(|id| is_valid_agy_id(id))
                        .map(str::to_owned)
                    else {
                        continue;
                    };
                    let path = entry.path().join(".system_generated/logs/transcript_full.jsonl");
                    let Ok(meta) = std::fs::symlink_metadata(&path) else {
                        continue;
                    };
                    if !meta.is_file() || meta.file_type().is_symlink() {
                        continue;
                    }
                    if !path
                        .canonicalize()
                        .ok()
                        .zip(canonical_root.as_ref())
                        .is_some_and(|(canonical, root)| canonical.starts_with(root))
                    {
                        continue;
                    }
                    let relative_path = relative_string(instance_root, &path)?;
                    out.push(DiscoveredSource {
                        path,
                        session_id: id,
                        source: SessionSource::File { relative_path },
                    });
                }
            }
            out.sort_by(|a, b| a.path.cmp(&b.path));
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Kimi => {
            let sessions_root = instance_root.join("sessions");
            let mut out = Vec::new();
            match std::fs::symlink_metadata(&sessions_root) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                    for workspace in std::fs::read_dir(&sessions_root)? {
                        let workspace = workspace?;
                        if !workspace.file_type()?.is_dir() {
                            continue;
                        }
                        for session in std::fs::read_dir(workspace.path())? {
                            let session = session?;
                            if !session.file_type()?.is_dir() {
                                continue;
                            }
                            let Some(id) = session
                                .file_name()
                                .to_str()
                                .filter(|id| is_valid_kimi_id(id))
                                .map(str::to_owned)
                            else {
                                continue;
                            };
                            let wire = session.path().join("agents/main/wire.jsonl");
                            let Ok(meta) = std::fs::symlink_metadata(&wire) else {
                                continue;
                            };
                            if !meta.is_file() || meta.file_type().is_symlink() {
                                continue;
                            }
                            let relative_path = relative_string(instance_root, &wire)?;
                            out.push(DiscoveredSource {
                                path: wire,
                                session_id: id,
                                source: SessionSource::File { relative_path },
                            });
                        }
                    }
                }
                Ok(_) => anyhow::bail!("invalid Kimi sessions directory"),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            out.sort_by(|a, b| a.path.cmp(&b.path));
            Ok((instance_root.to_path_buf(), out))
        }
        SessionProvider::Dsh => {
            let sessions_root = instance_root.join("sessions");
            let mut out = Vec::new();
            match std::fs::symlink_metadata(&sessions_root) {
                Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
                    for project in std::fs::read_dir(&sessions_root)? {
                        let project = project?;
                        if !project.file_type()?.is_dir() {
                            continue;
                        }
                        for session in std::fs::read_dir(project.path())? {
                            let session = session?;
                            if !session.file_type()?.is_dir() {
                                continue;
                            }
                            let fallback_id = session.file_name().to_string_lossy().into_owned();
                            let selected = std::fs::read_dir(session.path())?
                                .filter_map(Result::ok)
                                .filter(|file| file.file_type().is_ok_and(|kind| kind.is_file()))
                                .map(|file| file.path())
                                .filter_map(|path| {
                                    dsh_generation(&path).map(|version| (version, path))
                                })
                                .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                            if let Some((_, path)) = selected {
                                let relative_path = relative_string(instance_root, &path)?;
                                let session_id = dsh_session_id_fast(&path, &fallback_id);
                                out.push(DiscoveredSource {
                                    path,
                                    session_id,
                                    source: SessionSource::File { relative_path },
                                });
                            }
                        }
                    }
                }
                Ok(_) => anyhow::bail!("invalid DSH sessions directory"),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
            out.sort_by(|a, b| a.path.cmp(&b.path));
            Ok((instance_root.to_path_buf(), out))
        }
        _ => anyhow::bail!("unsupported usage source"),
    }
}

pub fn discover(
    scope: &ProjectScope,
    host: &str,
    provider: SessionProvider,
    instances: &[(PathBuf, app_access_service::access::ExternalHistoryInstance)],
) -> anyhow::Result<Vec<Work>> {
    let mut files = Vec::new();
    for (home, instance) in instances.iter().filter(|(_, i)| i.provider == provider) {
        let (root, discovered) = discover_provider_sources(provider, &instance.root, home)?;
        let shared_pi_omp = matches!(provider, SessionProvider::Pi | SessionProvider::Omp)
            && instances.iter().any(|(_, other)| {
                other.root == instance.root
                    && other.provider != provider
                    && matches!(other.provider, SessionProvider::Pi | SessionProvider::Omp)
            });
        let mut seen = HashSet::new();
        for item in discovered {
            if shared_pi_omp
                && usage::omp::opens_with_title_slot(&item.path)?
                    != (provider == SessionProvider::Omp)
            {
                continue;
            }
            if !seen.insert(item.path.clone()) {
                continue;
            }
            let identity = ExternalSessionIdentity {
                scope: scope.clone(),
                target_host: host.into(),
                instance_id: instance.instance_id.clone(),
                provider,
                session_id: ExternalSessionId(item.session_id),
                source: item.source,
            };
            let meta = SessionMeta {
                identity: identity.clone(),
                capabilities: SessionCapabilities {
                    read: true,
                    delete: false,
                    resume: false,
                    export_markdown: false,
                },
                title: None,
                summary: None,
                project_dir: None,
                created_at: None,
                last_active_at: None,
                source_path: Some(item.path.to_string_lossy().into_owned()),
            };
            let mut registry = SourceRegistry::new(
                scope.clone(),
                host.into(),
                instance.instance_id.clone(),
                provider,
                vec![root.clone()],
            )?;
            registry.register(&meta, item.path.clone())?;
            registry.resolve(&identity)?;
            files.push(Work { path: item.path, root: instance.root.clone(), identity, registry });
        }
    }
    Ok(files)
}

fn dispatch(
    connection: &mut rusqlite::Connection,
    scope: &ProjectScope,
    key: &usage::cursors::UsageCursorKey,
    work: &Work,
    codex: Option<&mut std::io::Result<usage::codex_lineage::CodexLineage>>,
) -> anyhow::Result<usize> {
    let source = work.registry.resolve(&work.identity)?;
    let path = source.path();
    let file = || std::fs::File::open(path);
    Ok(match work.identity.provider {
        SessionProvider::Claude => {
            usage::claude_scan::scan_session(connection, &work.registry, &work.identity)?.records
        }
        SessionProvider::Codex => {
            let lineage = codex
                .ok_or_else(|| anyhow::anyhow!("missing Codex index"))?
                .as_mut()
                .map_err(|error| usage::cursors::UsageCursorError::Io(error.kind().into()))?;
            usage::snapshot_scan::scan_codex_indexed(connection, scope, key, path, lineage)?
        }
        SessionProvider::Pi | SessionProvider::Omp => {
            usage::snapshot_scan::scan_pi(connection, scope, key, path)?
        }
        SessionProvider::Gemini => {
            usage::gemini::scan_gemini_file(connection, scope, key, &mut file()?, |_| Ok(None))?
                .imported
        }
        SessionProvider::Grokbuild => {
            usage::grokbuild::scan_grokbuild_file(
                connection,
                scope,
                key,
                &mut file()?,
                runtime_time::unix_seconds(),
                |_| Ok(None),
            )?
            .imported
        }
        SessionProvider::Kimi => {
            let agent = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|s| s.to_str())
                .ok_or_else(|| anyhow::anyhow!("Kimi agent unavailable"))?;
            usage::kimi::scan_kimi_file(
                connection,
                scope,
                key,
                &mut file()?,
                &work.identity.session_id.0,
                agent,
                |_| Ok(None),
            )?
            .imported
        }
        SessionProvider::Dsh => {
            usage::dsh::scan_dsh_file(
                connection,
                scope,
                key,
                &work.identity.session_id.0,
                &mut file()?,
                path.extension().is_some_and(|s| s == "zst" || s == "zstd"),
            )?
            .records
        }
        SessionProvider::Mcode => {
            usage::mcode::scan_mcode_database(connection, scope, key, &work.root, |_| Ok(None))?
                .imported
        }
        SessionProvider::Opencode => {
            usage::opencode::scan_opencode_database(connection, scope, key, &work.root, |_| {
                Ok(None)
            })?
            .imported
        }
        SessionProvider::Agy => {
            usage::agy::scan_agy_transcript(connection, scope, key, path, |_| Ok(None))?.imported
        }
        _ => anyhow::bail!("unsupported usage source"),
    })
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Activity {
    active: Option<bool>,
    paused: Option<bool>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ScanRequest {}

pub(super) fn router() -> axum::Router {
    axum::Router::new()
        .route("/usage/activity", axum::routing::post(page_activity))
        .route("/usage/scans", axum::routing::post(manual_scan))
}
pub fn authorized_owner(
    policy: Option<&Path>,
    tenant: vw_api_transport::TenantScope,
    headers: &axum::http::HeaderMap,
) -> Result<ScanOwner, axum::http::StatusCode> {
    let scope = agent_usage::context::local_scope(tenant);
    let target_host = agent_usage::context::local_host()
        .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
    let (principal, _, _) = app_access_service::access::authorize_external_history(
        policy,
        headers,
        &scope,
        &target_host,
    )?;
    let owner = ScanOwner { scope, principal, target_host };
    let inserted = {
        let mut map =
            schedules().lock().map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
        let newly_added = !map.contains_key(&owner);
        map.entry(owner.clone()).or_insert_with(|| {
            usage::scan_schedule::ScanSchedule::new(ScanJobs::default(), owner.clone())
        });
        newly_added
    };
    if inserted {
        notify_schedule_changed();
    }
    Ok(owner)
}
async fn page_activity(
    axum::Extension(policy): axum::Extension<super::catalog::Policy>,
    axum::Extension(tenant): axum::Extension<vw_api_transport::TenantScope>,
    headers: axum::http::HeaderMap,
    axum::Json(activity): axum::Json<Activity>,
) -> Result<axum::http::StatusCode, axum::http::StatusCode> {
    tokio::task::spawn_blocking(move || {
        let owner = authorized_owner(policy.0.as_deref(), tenant, &headers)?;
        {
            let mut schedules =
                schedules().lock().map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
            let schedule =
                schedules.get_mut(&owner).ok_or(axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
            if let Some(active) = activity.active {
                schedule.set_page_active(active);
            }
            if let Some(paused) = activity.paused {
                schedule.set_paused(paused);
            }
        }
        if let Ok(mut timings) = timings().lock() {
            let timing = timings.entry(owner).or_default();
            if let Some(paused) = activity.paused {
                if timing.paused && !paused {
                    timing.pending_immediate = true;
                }
                timing.paused = paused;
            }
            if activity.active == Some(true) {
                timing.pending_immediate = true;
            }
        }
        notify_schedule_changed();
        Ok(axum::http::StatusCode::NO_CONTENT)
    })
    .await
    .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?
}
async fn manual_scan(
    axum::Extension(policy): axum::Extension<super::catalog::Policy>,
    axum::Extension(tenant): axum::Extension<vw_api_transport::TenantScope>,
    headers: axum::http::HeaderMap,
    axum::Json(_): axum::Json<ScanRequest>,
) -> Result<(axum::http::StatusCode, axum::Json<ScanJob>), axum::http::StatusCode> {
    tokio::task::spawn_blocking(move || {
        let owner = authorized_owner(policy.0.as_deref(), tenant, &headers)?;
        let now = Instant::now();
        let job = {
            let mut schedules =
                schedules().lock().map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
            let schedule =
                schedules.get_mut(&owner).ok_or(axum::http::StatusCode::SERVICE_UNAVAILABLE)?;
            schedule.manual_sync(now).map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?
        };
        if let Ok(mut timings) = timings().lock() {
            let timing = timings.entry(owner).or_default();
            timing.last_scan = Some(now);
            timing.pending_immediate = true;
        }
        notify_schedule_changed();
        Ok((axum::http::StatusCode::ACCEPTED, axum::Json(job)))
    })
    .await
    .map_err(|_| axum::http::StatusCode::SERVICE_UNAVAILABLE)?
}

#[cfg(test)]
#[path = "usage_scan_tests.rs"]
mod usage_scan_tests;
