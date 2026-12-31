#[cfg(not(target_arch = "wasm32"))]
use config_gateway::DEFAULT_GATEWAY_PORT;
#[cfg(not(target_arch = "wasm32"))]
use config_ui::{GatewayClientServerConfig, GatewayClientSystemSettingsConfig};
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{Read, Write};
#[cfg(not(target_arch = "wasm32"))]
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::process::Command;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
#[cfg(all(not(target_arch = "wasm32"), any(not(windows), test)))]
use std::time::Instant;
#[cfg(not(target_arch = "wasm32"))]
use vw_api_transport::id::TenantScope;

#[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
const MACOS_SERVICE_LABEL: &str = "com.vibewindow.daemon";
#[cfg(not(target_arch = "wasm32"))]
const GATEWAY_HEALTH_PATH: &str = "/v1/health";
#[cfg(not(target_arch = "wasm32"))]
const GATEWAY_HEALTH_CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
#[cfg(not(target_arch = "wasm32"))]
const GATEWAY_STARTUP_POLL_INTERVAL: Duration = Duration::from_millis(200);
#[cfg(not(target_arch = "wasm32"))]
const GATEWAY_STARTUP_TIMEOUT: Duration = Duration::from_secs(10);
#[cfg(not(target_arch = "wasm32"))]
const FILE_STREAM_BUFFER_SIZE: usize = 64 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const CLI_BOOTSTRAP_RECEIPT_FILE: &str = "cli-bootstrap-receipt.json";
#[cfg(all(not(target_arch = "wasm32"), any(windows, test)))]
#[path = "config_cli_bootstrap_windows.rs"]
mod windows_bootstrap;

#[cfg(all(not(target_arch = "wasm32"), any(windows, test)))]
#[path = "config_cli_install_windows.rs"]
mod windows_install;

#[cfg(target_os = "macos")]
#[path = "config_computer_use_install.rs"]
mod computer_use_install;

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq)]
struct GatewayRuntimeEndpoint {
    host: String,
    port: u16,
    tenant_scope: TenantScope,
}

#[cfg(not(target_arch = "wasm32"))]
impl GatewayRuntimeEndpoint {
    fn new(host: impl Into<String>, port: u16) -> Self {
        let host = host.into();
        let host = if host.trim().is_empty() { "127.0.0.1".to_string() } else { host };
        Self { host, port: port.max(1), tenant_scope: TenantScope::default() }
    }

    fn with_tenant_scope(mut self, tenant_scope: TenantScope) -> Self {
        self.tenant_scope = tenant_scope;
        self
    }

    fn connect_host(&self) -> String {
        match self.host.trim().trim_matches(|ch| ch == '[' || ch == ']') {
            "" | "0.0.0.0" => "127.0.0.1".to_string(),
            "::" => "::1".to_string(),
            host => host.to_string(),
        }
    }

    fn describe(&self) -> String {
        format!("{}:{}", self.connect_host(), self.port)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn bootstrap_cli_service_async(
    config: GatewayClientSystemSettingsConfig,
    cache_path: Option<PathBuf>,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        #[cfg(windows)]
        windows_bootstrap::record_startup("begin Windows direct-daemon-v3 log-failure-nonfatal");
        let result = bootstrap_cli_service(config, cache_path);
        #[cfg(windows)]
        match &result {
            Ok(()) => windows_bootstrap::record_startup("ready"),
            Err(error) => windows_bootstrap::record_startup(&format!("failed: {error}")),
        }
        result
    })
    .await
    .map_err(|err| format!("CLI 服务引导任务失败: {err}"))?
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct CliBootstrapReceipt {
    source_path: PathBuf,
    source_len: u64,
    source_mtime_ns: i64,
    build_id: String,
    #[serde(default)]
    target_path: Option<PathBuf>,
    #[serde(default)]
    target_len: Option<u64>,
    #[serde(default)]
    target_mtime_ns: Option<i64>,
}

#[cfg(not(target_arch = "wasm32"))]
fn system_time_to_nanos(time: std::time::SystemTime) -> i64 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_nanos()).unwrap_or(i64::MAX),
        Err(err) => i64::try_from(err.duration().as_nanos()).unwrap_or(i64::MAX).saturating_neg(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn file_stamp(path: &Path) -> Result<(u64, i64), String> {
    let meta = fs::metadata(path)
        .map_err(|err| format!("读取文件元数据失败 {}: {err}", path.display()))?;
    let modified =
        meta.modified().map_err(|err| format!("读取文件修改时间失败 {}: {err}", path.display()))?;
    Ok((meta.len(), system_time_to_nanos(modified)))
}

#[cfg(not(target_arch = "wasm32"))]
fn cli_bootstrap_receipt_path(config_dir: &Path) -> PathBuf {
    config_dir.join(CLI_BOOTSTRAP_RECEIPT_FILE)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_cli_bootstrap_receipt(config_dir: &Path) -> Option<CliBootstrapReceipt> {
    let content = fs::read_to_string(cli_bootstrap_receipt_path(config_dir)).ok()?;
    serde_json::from_str(&content).ok()
}

#[cfg(not(target_arch = "wasm32"))]
fn save_cli_bootstrap_receipt(
    config_dir: &Path,
    source_bin: &Path,
    target_bin: &Path,
    build_id: &str,
) -> Result<(), String> {
    let (source_len, source_mtime_ns) = file_stamp(source_bin)?;
    let target_stamp = file_stamp(target_bin).ok();
    let receipt = CliBootstrapReceipt {
        source_path: source_bin.to_path_buf(),
        source_len,
        source_mtime_ns,
        build_id: build_id.to_string(),
        target_path: target_stamp.map(|_| target_bin.to_path_buf()),
        target_len: target_stamp.map(|(len, _)| len),
        target_mtime_ns: target_stamp.map(|(_, mtime_ns)| mtime_ns),
    };
    fs::create_dir_all(config_dir).map_err(|err| err.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(config_dir).map_err(|err| err.to_string())?;
    serde_json::to_writer(file.as_file_mut(), &receipt).map_err(|err| err.to_string())?;
    file.persist(cli_bootstrap_receipt_path(config_dir)).map_err(|err| err.to_string())?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn fast_bootstrap_health_matches(
    home: &Path,
    config_dir: &Path,
    source_bin: &Path,
    target_bin: &Path,
    health: &serde_json::Value,
) -> bool {
    let Some(running_build_id) = health_build_id(health).filter(|value| !value.is_empty()) else {
        return false;
    };
    #[cfg(windows)]
    if health.pointer("/runtime/components/daemon/status").and_then(serde_json::Value::as_str)
        != Some("ok")
    {
        return false;
    }
    #[cfg(not(windows))]
    if !service_installed(home) {
        return false;
    }
    #[cfg(windows)]
    let _ = home;

    let Some(receipt) = load_cli_bootstrap_receipt(config_dir) else {
        return false;
    };
    if receipt.build_id != running_build_id || receipt.source_path != source_bin {
        return false;
    }
    let Ok((source_len, source_mtime_ns)) = file_stamp(source_bin) else {
        return false;
    };
    if receipt.source_len != source_len || receipt.source_mtime_ns != source_mtime_ns {
        return false;
    }
    let Ok((target_len, target_mtime_ns)) = file_stamp(target_bin) else {
        return false;
    };
    if let (Some(expected_path), Some(expected_len), Some(expected_mtime_ns)) =
        (receipt.target_path.as_deref(), receipt.target_len, receipt.target_mtime_ns)
        && (expected_path != target_bin
            || expected_len != target_len
            || expected_mtime_ns != target_mtime_ns)
    {
        return false;
    }
    #[cfg(target_os = "macos")]
    if installed_package_helper(source_bin).is_some()
        && !computer_use_install::is_installed(config_dir)
    {
        return false;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if source_bin
        .with_file_name("aionrs-acp")
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file())
        && !target_bin
            .with_file_name("aionrs-acp")
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_file())
    {
        return false;
    }
    true
}

#[cfg(not(target_arch = "wasm32"))]
fn bootstrap_cli_service(
    config: GatewayClientSystemSettingsConfig,
    cache_path: Option<PathBuf>,
) -> Result<(), String> {
    if cfg!(debug_assertions) {
        tracing::debug!(target: "vw_desktop", "development build uses a manually started gateway");
        return Ok(());
    }

    let home = resolve_home_dir()?;
    let config_dir = config_runtime_paths::home_config_dir(&home);
    let source_bin = resolve_agent_binary_path()
        .map_err(|error| format!("{error}。请重新安装包含 shiju 的完整安装包。"))?;
    let target_bin = config_dir.join("bin").join(cli_binary_name());

    let fast_endpoint = load_gateway_runtime_endpoint(&home)?;
    let initial_health = gateway_health(&fast_endpoint);
    if let Some(health) = initial_health.as_ref()
        && fast_bootstrap_health_matches(&home, &config_dir, &source_bin, &target_bin, health)
    {
        let _ = sync_gateway_client_bootstrap_from_runtime_config(
            &home,
            config,
            cache_path.as_deref(),
        )?;
        return Ok(());
    }

    let (cli, cli_build_id) = ensure_cli_installed_with_build_id(&home, &source_bin)?;
    let endpoint =
        sync_gateway_client_bootstrap_from_runtime_config(&home, config, cache_path.as_deref())?;
    #[cfg(windows)]
    {
        windows_bootstrap::bootstrap(&cli, &config_dir, &endpoint, &cli_build_id)?;
        let _ = save_cli_bootstrap_receipt(&config_dir, &source_bin, &cli, &cli_build_id);
        return Ok(());
    }

    #[cfg(not(windows))]
    {
        // launchd 会在网关组件重试期间保持守护进程存活，反复重装会中断恢复。
        #[cfg(target_os = "macos")]
        use std::sync::atomic::{AtomicBool, Ordering};
        #[cfg(target_os = "macos")]
        static START_PENDING: AtomicBool = AtomicBool::new(false);

        let installed = service_installed(&home);
        let health =
            if endpoint == fast_endpoint { initial_health } else { gateway_health(&endpoint) };
        let running = service_running(&home);
        #[cfg(target_os = "macos")]
        let start_pending = START_PENDING.load(Ordering::Relaxed);
        #[cfg(not(target_os = "macos"))]
        let start_pending = false;
        // 先给已有服务一次完整的就绪等待时间，再决定是否替换无响应的旧进程。
        #[cfg(target_os = "macos")]
        if installed
            && running
            && !start_pending
            && health.is_none()
            && wait_for_gateway_build(&endpoint, &cli_build_id, GATEWAY_STARTUP_TIMEOUT)
        {
            let _ = save_cli_bootstrap_receipt(&config_dir, &source_bin, &cli, &cli_build_id);
            return Ok(());
        }

        let install = service_install_required(
            installed,
            running,
            health.as_ref(),
            &cli_build_id,
            start_pending,
        );
        if install {
            if installed {
                tracing::info!(
                    target: "vw_desktop",
                    running_build_id = ?health.as_ref().and_then(health_build_id),
                    cli_build_id = %cli_build_id,
                    "local service is unavailable or uses a different build; reinstalling the local service"
                );
            }
            run_cli_command(&cli, &config_dir, &["service", "install"])?;
        }

        if install || !running {
            run_cli_command(&cli, &config_dir, &["service", "start"])?;
            #[cfg(target_os = "macos")]
            START_PENDING.store(true, Ordering::Relaxed);
        }

        if !wait_for_gateway_build(&endpoint, &cli_build_id, GATEWAY_STARTUP_TIMEOUT) {
            return Err(format!("Gateway 服务启动后构建版本未就绪: {}", endpoint.describe()));
        }
        #[cfg(target_os = "macos")]
        START_PENDING.store(false, Ordering::Relaxed);
        let _ = save_cli_bootstrap_receipt(&config_dir, &source_bin, &cli, &cli_build_id);
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_cli_installed_with_build_id(
    home: &Path,
    source_bin: &Path,
) -> Result<(PathBuf, String), String> {
    let config_dir = config_runtime_paths::home_config_dir(home);
    let install_dir = config_dir.join("bin");
    let target_bin = install_dir.join(cli_binary_name());
    #[cfg(target_os = "macos")]
    if let Some(source_app) = installed_package_helper(source_bin)
        && let Err(error) = computer_use_install::install(&source_app, &config_dir)
    {
        tracing::warn!(target: "vw_desktop", %error, "failed to install the bundled computer use app");
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if let Err(error) = sync_aionrs_bridge(source_bin, &target_bin) {
        tracing::warn!(target: "vw_desktop", %error, "failed to install the bundled aionrs ACP bridge");
    }
    if let Some(build_id) = installed_cli_matches_source_with_build_id(&target_bin, source_bin) {
        return Ok((target_bin, build_id));
    }

    fs::create_dir_all(&install_dir).map_err(|err| format!("创建 CLI 安装目录失败: {err}"))?;
    #[cfg(windows)]
    if target_bin.is_file() {
        run_cli_command(
            &target_bin,
            &config_runtime_paths::home_config_dir(home),
            &["service", "stop"],
        )?;
        windows_install::stop_installed_daemon(&target_bin, &load_gateway_runtime_endpoint(home)?)?;
    }
    let build_id = install_cli_from_source_with_build_id(source_bin, &target_bin)?;
    let _ = ensure_path_profiles(home, &install_dir).map_err(|err| {
        tracing::warn!(target: "vw_desktop", error = %err, "failed to persist CLI PATH profile");
        err
    });
    verify_cli_binary(&target_bin)?;
    Ok((target_bin, build_id))
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
fn sync_aionrs_bridge(source_cli: &Path, target_cli: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;

    let source = source_cli.with_file_name("aionrs-acp");
    match source.symlink_metadata() {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return Err(std::io::Error::other("bundled aionrs-acp is not a regular file")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    let target = target_cli.with_file_name("aionrs-acp");
    if target
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o100 != 0)
        && same_file_contents(&source, &target).unwrap_or(false)
    {
        return Ok(());
    }

    let install_dir =
        target.parent().ok_or_else(|| std::io::Error::other("missing CLI install directory"))?;
    fs::create_dir_all(install_dir)?;
    let mut staged = tempfile::NamedTempFile::new_in(install_dir)?;
    std::io::copy(&mut fs::File::open(source)?, staged.as_file_mut())?;
    staged.as_file().set_permissions(fs::Permissions::from_mode(0o755))?;
    staged.persist(target)?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn install_computer_use_from_bundle() -> Result<PathBuf, String> {
    let launcher =
        std::env::current_exe().map_err(|error| format!("无法定位识矩安装包：{error}"))?;
    let source_app = installed_package_helper(&launcher).ok_or_else(|| {
        "当前识矩安装包缺少 ShiJu Computer Use.app，请安装完整的 macOS 版本。".to_string()
    })?;
    let config_dir = config_runtime_paths::home_config_dir(resolve_home_dir()?);
    computer_use_install::install(&source_app, &config_dir)
        .map_err(|error| format!("无法为本机网关安装执行应用：{error}"))
}

#[cfg(target_os = "macos")]
pub fn installed_computer_use_app() -> Result<PathBuf, String> {
    use config_runtime_paths::{BUNDLED_COMPUTER_USE_APP_NAME, BUNDLED_COMPUTER_USE_EXECUTABLE};
    let app = config_runtime_paths::home_config_dir(resolve_home_dir()?)
        .join("Helpers")
        .join(BUNDLED_COMPUTER_USE_APP_NAME);
    if fs::symlink_metadata(&app).is_ok_and(|metadata| metadata.is_dir())
        && app.join(BUNDLED_COMPUTER_USE_EXECUTABLE).is_file()
    {
        return Ok(app);
    }
    Err("请先从识矩安装包安装 ShiJu Computer Use。".into())
}

#[cfg(target_os = "macos")]
pub fn installed_gateway_executable() -> Result<PathBuf, String> {
    let executable = config_runtime_paths::home_config_dir(resolve_home_dir()?)
        .join("bin")
        .join(cli_binary_name());
    if executable.symlink_metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Ok(executable);
    }
    Err("找不到本机 ShiJu 网关程序。".into())
}

#[cfg(target_os = "macos")]
fn installed_package_helper(launcher: &Path) -> Option<PathBuf> {
    let app = config_runtime_paths::bundled_computer_use_app(launcher)?;
    app.join(config_runtime_paths::BUNDLED_COMPUTER_USE_EXECUTABLE).is_file().then_some(app)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn install_cli_from_source(source: &Path, target: &Path) -> Result<(), String> {
    install_cli_from_source_with_build_id(source, target).map(|_| ())
}

#[cfg(not(target_arch = "wasm32"))]
fn install_cli_from_source_with_build_id(source: &Path, target: &Path) -> Result<String, String> {
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("CLI 安装路径无效: {}", target.display()))?;
    let staged = target.with_file_name(format!(".{file_name}.installing-{}", std::process::id()));
    let _ = fs::remove_file(&staged);

    let install_result = (|| {
        let build_id = copy_file_and_hash(source, &staged)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&staged, fs::Permissions::from_mode(0o755))
                .map_err(|err| format!("设置 CLI 临时文件权限失败: {err}"))?;
        }

        verify_cli_binary(&staged)?;
        replace_staged_cli(&staged, target)?;
        Ok(build_id)
    })();

    if install_result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    install_result
}

#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn replace_staged_cli(staged: &Path, target: &Path) -> Result<(), String> {
    fs::rename(staged, target)
        .map_err(|err| format!("原子替换 CLI 可执行文件失败 {}: {err}", target.display()))
}

#[cfg(all(not(target_arch = "wasm32"), windows))]
fn replace_staged_cli(staged: &Path, target: &Path) -> Result<(), String> {
    windows_install::replace_staged_cli(staged, target)
}

#[cfg(all(not(target_arch = "wasm32"), any(not(windows), test)))]
fn service_install_required(
    installed: bool,
    running: bool,
    health: Option<&serde_json::Value>,
    expected_build: &str,
    start_pending: bool,
) -> bool {
    if !installed || !running {
        return !installed;
    }
    match health {
        Some(body) => health_build_id(body) != Some(expected_build),
        None => !start_pending,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn health_build_id(body: &serde_json::Value) -> Option<&str> {
    body.get("build_id").and_then(serde_json::Value::as_str)
}

#[cfg(not(target_arch = "wasm32"))]
fn verify_cli_binary(path: &Path) -> Result<(), String> {
    cli_version(path).map(|_| ())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
fn installed_cli_matches_source(target: &Path, source: &Path) -> bool {
    installed_cli_matches_source_with_build_id(target, source).is_some()
}

#[cfg(not(target_arch = "wasm32"))]
fn installed_cli_matches_source_with_build_id(target: &Path, source: &Path) -> Option<String> {
    let build_id = compare_files_and_hash_left(target, source).ok()??;
    let target_version = cli_version(target).ok()?;
    let source_version = cli_version(source).ok()?;
    (target_version == source_version).then_some(build_id)
}

#[cfg(not(target_arch = "wasm32"))]
fn read_chunk(file: &mut fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match file.read(&mut buf[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(filled)
}

#[cfg(not(target_arch = "wasm32"))]
fn same_file_contents(left: &Path, right: &Path) -> Result<bool, String> {
    let left_meta = fs::metadata(left)
        .map_err(|err| format!("读取文件元数据失败 {}: {err}", left.display()))?;
    let right_meta = fs::metadata(right)
        .map_err(|err| format!("读取文件元数据失败 {}: {err}", right.display()))?;
    if left_meta.len() != right_meta.len() {
        return Ok(false);
    }

    let mut left_file =
        fs::File::open(left).map_err(|err| format!("读取文件失败 {}: {err}", left.display()))?;
    let mut right_file =
        fs::File::open(right).map_err(|err| format!("读取文件失败 {}: {err}", right.display()))?;
    let mut left_buf = vec![0_u8; FILE_STREAM_BUFFER_SIZE];
    let mut right_buf = vec![0_u8; FILE_STREAM_BUFFER_SIZE];

    loop {
        let left_n = read_chunk(&mut left_file, &mut left_buf)
            .map_err(|err| format!("读取文件失败 {}: {err}", left.display()))?;
        let right_n = read_chunk(&mut right_file, &mut right_buf)
            .map_err(|err| format!("读取文件失败 {}: {err}", right.display()))?;
        if left_n != right_n || left_buf[..left_n] != right_buf[..right_n] {
            return Ok(false);
        }
        if left_n == 0 {
            return Ok(true);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn compare_files_and_hash_left(left: &Path, right: &Path) -> Result<Option<String>, String> {
    let left_meta = fs::metadata(left)
        .map_err(|err| format!("读取文件元数据失败 {}: {err}", left.display()))?;
    let right_meta = fs::metadata(right)
        .map_err(|err| format!("读取文件元数据失败 {}: {err}", right.display()))?;
    if left_meta.len() != right_meta.len() {
        return Ok(None);
    }

    let mut left_file =
        fs::File::open(left).map_err(|err| format!("读取文件失败 {}: {err}", left.display()))?;
    let mut right_file =
        fs::File::open(right).map_err(|err| format!("读取文件失败 {}: {err}", right.display()))?;
    let mut left_buf = vec![0_u8; FILE_STREAM_BUFFER_SIZE];
    let mut right_buf = vec![0_u8; FILE_STREAM_BUFFER_SIZE];
    let mut hasher = StreamingSha256::new();

    loop {
        let left_n = read_chunk(&mut left_file, &mut left_buf)
            .map_err(|err| format!("读取文件失败 {}: {err}", left.display()))?;
        let right_n = read_chunk(&mut right_file, &mut right_buf)
            .map_err(|err| format!("读取文件失败 {}: {err}", right.display()))?;
        if left_n != right_n || left_buf[..left_n] != right_buf[..right_n] {
            return Ok(None);
        }
        if left_n == 0 {
            return Ok(Some(hasher.finalize_hex()));
        }
        hasher.update(&left_buf[..left_n]);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn copy_file_and_hash(source: &Path, dest: &Path) -> Result<String, String> {
    let mut reader = fs::File::open(source).map_err(|err| {
        format!("复制 CLI 可执行文件失败: {} -> {}: {err}", source.display(), dest.display())
    })?;
    let mut writer = fs::File::create(dest).map_err(|err| {
        format!("复制 CLI 可执行文件失败: {} -> {}: {err}", source.display(), dest.display())
    })?;
    let mut buf = vec![0_u8; FILE_STREAM_BUFFER_SIZE];
    let mut hasher = StreamingSha256::new();

    loop {
        let read = read_chunk(&mut reader, &mut buf).map_err(|err| {
            format!("复制 CLI 可执行文件失败: {} -> {}: {err}", source.display(), dest.display())
        })?;
        if read == 0 {
            break;
        }
        writer.write_all(&buf[..read]).map_err(|err| {
            format!("复制 CLI 可执行文件失败: {} -> {}: {err}", source.display(), dest.display())
        })?;
        hasher.update(&buf[..read]);
    }
    writer.flush().map_err(|err| {
        format!("复制 CLI 可执行文件失败: {} -> {}: {err}", source.display(), dest.display())
    })?;
    Ok(hasher.finalize_hex())
}

#[cfg(not(target_arch = "wasm32"))]
struct StreamingSha256 {
    state: [u32; 8],
    block: [u8; 64],
    block_len: usize,
    total_len: u64,
}

#[cfg(not(target_arch = "wasm32"))]
impl StreamingSha256 {
    const INIT_STATE: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    fn new() -> Self {
        Self { state: Self::INIT_STATE, block: [0_u8; 64], block_len: 0, total_len: 0 }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.block_len > 0 {
            let take = (64 - self.block_len).min(data.len());
            self.block[self.block_len..self.block_len + take].copy_from_slice(&data[..take]);
            self.block_len += take;
            data = &data[take..];
            if self.block_len == 64 {
                let block = self.block;
                self.compress(&block);
                self.block_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0_u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.block[..data.len()].copy_from_slice(data);
            self.block_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.block[self.block_len] = 0x80;
        self.block_len += 1;
        if self.block_len > 56 {
            self.block[self.block_len..64].fill(0);
            let block = self.block;
            self.compress(&block);
            self.block_len = 0;
        }
        self.block[self.block_len..56].fill(0);
        self.block[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.block;
        self.compress(&block);

        use std::fmt::Write as _;
        let mut hex = String::with_capacity(64);
        for word in self.state {
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0_u32; 64];
        for (i, chunk) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 =
                h.wrapping_add(s1).wrapping_add(ch).wrapping_add(Self::K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn background_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let command = Command::new(program);
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        command.creation_flags(0x0800_0000);
        command
    };
    command
}

#[cfg(not(target_arch = "wasm32"))]
fn cli_version(path: &Path) -> Result<String, String> {
    let output = background_command(path)
        .arg("--version")
        .output()
        .map_err(|err| format!("执行 {} --version 失败: {err}", path.display()))?;
    if !output.status.success() {
        return Err(command_failure_message(path, &["--version"], output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn run_cli_command(cli: &Path, config_dir: &Path, args: &[&str]) -> Result<String, String> {
    let output = background_command(cli)
        .arg("--config-dir")
        .arg(config_dir)
        .args(args)
        .output()
        .map_err(|err| format!("执行 {} 失败: {err}", format_cli_command(cli, args)))?;
    if output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        return Ok(stdout);
    }
    Err(command_failure_message(cli, args, output))
}

#[cfg(not(target_arch = "wasm32"))]
fn command_failure_message(cli: &Path, args: &[&str], output: std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let detail = if stderr.is_empty() { stdout } else { stderr };
    if detail.is_empty() {
        format!("{} 退出状态异常: {}", format_cli_command(cli, args), output.status)
    } else {
        format!("{} 失败: {detail}", format_cli_command(cli, args))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn format_cli_command(cli: &Path, args: &[&str]) -> String {
    let mut command = cli.display().to_string();
    for arg in args {
        command.push(' ');
        command.push_str(arg);
    }
    command
}

#[cfg(not(target_arch = "wasm32"))]
fn sync_gateway_client_bootstrap_from_runtime_config(
    home: &Path,
    mut cfg: GatewayClientSystemSettingsConfig,
    cache_path: Option<&Path>,
) -> Result<GatewayRuntimeEndpoint, String> {
    let endpoint = load_gateway_runtime_endpoint(home)?;
    let active = cfg.active_server();

    if !should_refresh_gateway_client_bootstrap(&active, &endpoint) {
        return Ok(endpoint);
    }

    let mut next = active.clone();
    if next.id.trim().is_empty() {
        next.id = "local".to_string();
    }
    if next.name.trim().is_empty() {
        next.name = "本地网关".to_string();
    }
    next.host = endpoint.host.clone();
    next.port = endpoint.port;

    let mut servers = cfg.normalized_servers();
    let mut replaced = false;
    for server in &mut servers {
        if server.id == next.id {
            *server = next.clone();
            replaced = true;
        } else if server.id == "local" && is_local_gateway_host(&server.host) {
            server.host = endpoint.host.clone();
            server.port = endpoint.port;
        }
    }
    if !replaced {
        servers.insert(0, next.clone());
    }

    cfg.set_servers(servers, next.id);
    let path = cache_path.ok_or("missing gateway bootstrap path")?;
    let parent = path.parent().ok_or("missing gateway bootstrap directory")?;
    fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|err| err.to_string())?;
    serde_json::to_writer(file.as_file_mut(), &cfg).map_err(|err| err.to_string())?;
    file.persist(path).map_err(|err| err.to_string())?;
    crate::config_system_settings::refresh_gateway_client_bootstrap_cache(path, &cfg);
    Ok(endpoint)
}

#[cfg(not(target_arch = "wasm32"))]
fn should_refresh_gateway_client_bootstrap(
    active: &GatewayClientServerConfig,
    endpoint: &GatewayRuntimeEndpoint,
) -> bool {
    if !is_local_gateway_host(&active.host) {
        return false;
    }

    let tenant_scope = TenantScope::new(active.platform_id.clone(), active.company_id.clone())
        .expect("gateway client tenant IDs are validated when loading bootstrap config");
    let active_endpoint = GatewayRuntimeEndpoint::new(active.host.clone(), active.port)
        .with_tenant_scope(tenant_scope);
    active_endpoint != *endpoint && !gateway_health_ready(&active_endpoint)
}

#[cfg(not(target_arch = "wasm32"))]
fn load_gateway_runtime_endpoint(home: &Path) -> Result<GatewayRuntimeEndpoint, String> {
    let config_dir = config_runtime_paths::home_config_dir(home);
    let config_path = config_dir.join("gateway-client-bootstrap.json");
    let config =
        crate::config_system_settings::load_gateway_client_bootstrap_from_path(&config_path);
    let servers = config.normalized_servers();
    let local = servers
        .iter()
        .find(|server| server.id == "local" && is_local_gateway_host(&server.host))
        .or_else(|| servers.iter().find(|server| is_local_gateway_host(&server.host)))
        .cloned()
        .unwrap_or_default();
    let port = if local.port == 0 { DEFAULT_GATEWAY_PORT } else { local.port };
    let tenant_scope = TenantScope::new(local.platform_id, local.company_id)
        .expect("gateway client tenant IDs are validated when loading bootstrap config");
    Ok(GatewayRuntimeEndpoint::new(local.host, port).with_tenant_scope(tenant_scope))
}

#[cfg(not(target_arch = "wasm32"))]
fn is_local_gateway_host(host: &str) -> bool {
    matches!(
        host.trim().trim_matches(|ch| ch == '[' || ch == ']').to_ascii_lowercase().as_str(),
        "" | "127.0.0.1" | "localhost" | "::1" | "0.0.0.0" | "::"
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn gateway_health_ready(endpoint: &GatewayRuntimeEndpoint) -> bool {
    gateway_health(endpoint).is_some()
}

#[cfg(all(not(target_arch = "wasm32"), any(not(windows), test)))]
fn gateway_build_id(endpoint: &GatewayRuntimeEndpoint) -> Option<String> {
    health_build_id(&gateway_health(endpoint)?).map(str::to_string)
}

#[cfg(all(not(target_arch = "wasm32"), any(not(windows), test)))]
fn wait_for_gateway_build(
    endpoint: &GatewayRuntimeEndpoint,
    expected_build_id: &str,
    timeout: Duration,
) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if gateway_build_id(endpoint).as_deref() == Some(expected_build_id) {
            return true;
        }
        std::thread::sleep(GATEWAY_STARTUP_POLL_INTERVAL);
    }
    false
}

#[cfg(not(target_arch = "wasm32"))]
fn gateway_health(endpoint: &GatewayRuntimeEndpoint) -> Option<serde_json::Value> {
    let address = resolve_gateway_socket_address(endpoint)?;

    let mut stream = match TcpStream::connect_timeout(&address, GATEWAY_HEALTH_CONNECT_TIMEOUT) {
        Ok(stream) => stream,
        Err(_) => return None,
    };
    let _ = stream.set_read_timeout(Some(GATEWAY_HEALTH_CONNECT_TIMEOUT));
    let _ = stream.set_write_timeout(Some(GATEWAY_HEALTH_CONNECT_TIMEOUT));

    let request = format!(
        "GET {GATEWAY_HEALTH_PATH} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        endpoint.describe(),
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return None;
    }

    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        return None;
    }

    let status_line = response.lines().next()?;
    if !status_line.contains(" 200 ") {
        return None;
    }
    let (_, body) = response.split_once("\r\n\r\n")?;
    let body = serde_json::from_str::<serde_json::Value>(body).ok()?;
    (body.get("status").and_then(serde_json::Value::as_str) == Some("ok")).then_some(body)
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_gateway_socket_address(endpoint: &GatewayRuntimeEndpoint) -> Option<SocketAddr> {
    format!("{}:{}", endpoint.connect_host(), endpoint.port)
        .to_socket_addrs()
        .ok()?
        .find(|addr| addr.is_ipv4() || addr.is_ipv6())
}

#[cfg(all(not(target_arch = "wasm32"), not(windows)))]
fn service_installed(_home: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        _home
            .join("Library")
            .join("LaunchAgents")
            .join(format!("{MACOS_SERVICE_LABEL}.plist"))
            .exists()
    }

    #[cfg(target_os = "linux")]
    {
        return _home
            .join(".config")
            .join("systemd")
            .join("user")
            .join("vibewindow.service")
            .exists()
            || Path::new("/etc/init.d/vibewindow").exists();
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = _home;
        false
    }
}

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "windows")))]
fn service_running(home: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        let _ = home;
        background_command("launchctl")
            .arg("list")
            .output()
            .ok()
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .is_some_and(|text| launchd_service_loaded(&text))
    }

    #[cfg(target_os = "linux")]
    {
        let systemd_active = background_command("systemctl")
            .args(["--user", "is-active", "--quiet", "vibewindow.service"])
            .status()
            .is_ok_and(|status| status.success());
        if systemd_active {
            return true;
        }
        if Path::new("/etc/init.d/vibewindow").exists() {
            return background_command("rc-service")
                .args(["vibewindow", "status"])
                .status()
                .is_ok_and(|status| status.success());
        }
        let _ = home;
        false
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = home;
        false
    }
}

#[cfg(target_os = "macos")]
fn launchd_service_loaded(list: &str) -> bool {
    // KeepAlive 任务在 launchd 重新拉起进程期间可能暂时没有 PID。
    list.lines().any(|line| line.split_whitespace().nth(2) == Some(MACOS_SERVICE_LABEL))
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_home_dir() -> Result<PathBuf, String> {
    if let Some(user_dirs) = directories::UserDirs::new() {
        return Ok(user_dirs.home_dir().to_path_buf());
    }
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return Ok(PathBuf::from(home));
    }
    if let Ok(home) = std::env::var("USERPROFILE")
        && !home.trim().is_empty()
    {
        return Ok(PathBuf::from(home));
    }
    Err("无法定位用户主目录".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn cli_binary_name() -> &'static str {
    if cfg!(windows) { "shiju.exe" } else { "shiju" }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_agent_binary_path() -> Result<PathBuf, String> {
    let current_exe =
        std::env::current_exe().map_err(|err| format!("获取当前可执行文件失败: {err}"))?;
    let exe_dir = current_exe.parent().ok_or_else(|| "无法定位当前可执行文件目录".to_string())?;
    let agent_names =
        if cfg!(windows) { ["shiju.exe", "vibe-agent.exe"] } else { ["shiju", "vibe-agent"] };
    let candidates = agent_names.iter().map(|name| exe_dir.join(name)).collect::<Vec<_>>();

    for candidate in candidates {
        if candidate.exists() && candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err("未找到内置 CLI 可执行文件 shiju（兼容名 vibe-agent）".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_path_profiles(home: &Path, install_dir: &Path) -> Result<Vec<String>, String> {
    #[cfg(windows)]
    let profiles = vec![
        home.join("Documents").join("WindowsPowerShell").join("Microsoft.PowerShell_profile.ps1"),
        home.join("Documents").join("PowerShell").join("Microsoft.PowerShell_profile.ps1"),
    ];
    #[cfg(not(windows))]
    let profiles = vec![home.join(".zshrc"), home.join(".bashrc"), home.join(".profile")];

    let mut updated = Vec::new();
    for profile in profiles {
        if ensure_profile_contains_path(&profile, install_dir)? {
            updated.push(profile.display().to_string());
        }
    }
    Ok(updated)
}

#[cfg(not(target_arch = "wasm32"))]
fn ensure_profile_contains_path(profile: &Path, install_dir: &Path) -> Result<bool, String> {
    #[cfg(windows)]
    let export_line = format!(r#"$env:Path = "{};$env:Path""#, install_dir.display());
    #[cfg(not(windows))]
    let export_line = format!("export PATH={}:$PATH", install_dir.display());

    if let Some(parent) = profile.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("创建配置文件目录失败 {}: {err}", parent.display()))?;
    }

    let install_path_text = install_dir.to_string_lossy();
    let existing = fs::read_to_string(profile).unwrap_or_default();
    if existing.contains(export_line.as_str()) || existing.contains(install_path_text.as_ref()) {
        return Ok(false);
    }

    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(profile)
        .map_err(|err| format!("打开配置文件失败 {}: {err}", profile.display()))?;

    if !existing.ends_with('\n') && !existing.is_empty() {
        file.write_all(b"\n")
            .map_err(|err| format!("写入配置文件失败 {}: {err}", profile.display()))?;
    }
    file.write_all(export_line.as_bytes())
        .map_err(|err| format!("写入配置文件失败 {}: {err}", profile.display()))?;
    file.write_all(b"\n")
        .map_err(|err| format!("写入配置文件失败 {}: {err}", profile.display()))?;
    Ok(true)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "config_cli_bootstrap_unit_tests.rs"]
mod tests;

#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "config_cli_bootstrap_tests.rs"]
mod config_cli_bootstrap_tests;
