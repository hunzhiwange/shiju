//! Windows native CLI lifecycle. The policy owns the local prefix and Node
//! distribution. Neither shell text nor an ACP launcher is an installer.
use crate::native_cli_windows_contract::{executable, package_bin, pe_matches, selection};
use app_discovery::{
    native_cli::{self as identity, LocalReadEnvironment},
    windows,
};
use app_lifecycle::{
    native_cli::{self, HostPlatform},
    operations,
};
use app_versions::latest::{self, UnknownReason};
use config_runtime_paths::windows_private_dir::{self as private, DirectoryGuard};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use vw_api_app_identity::{
    AppId, AppInstallation, AppInstallationEnvironment as Env,
    AppInstallationProbeFailure as Failure, AppInstallationRuntimeStatus as Status,
    AppInstallationSource as Source,
};
use vw_api_app_operations::{
    AppActionPreviewRequest, AppLifecycleAction as Action, NativeCliManualGuidance,
    NativeCliStatus, NativeCliVersionMode as Mode,
};
#[path = "native_cli_windows_assets.rs"]
mod assets;
#[path = "native_cli_windows_process.rs"]
pub(crate) mod process;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteEnvironment {
    pub prefix: PathBuf,
    pub npm: Option<PathBuf>,
    pub tools: Vec<PathBuf>,
}

impl WriteEnvironment {
    fn tool(&self, name: &str) -> Result<PathBuf, String> {
        let dirs = self
            .tools
            .iter()
            .filter(|dir| windows::local_path(dir) && DirectoryGuard::open(dir).is_ok())
            .cloned()
            .collect::<Vec<_>>();
        windows::find_executable(name, &dirs, Some(".EXE"))
            .filter(|p| is_host_pe(p))
            .ok_or_else(|| format!("matching Windows {name} required"))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub request: AppActionPreviewRequest,
    pub source: Source,
    host: String,
    root: Vec<(u32, u32, u32)>,
    previous: Option<Installed>,
    installer: Option<(String, String)>,
    helper: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct Installed {
    instance: AppInstallation,
    release: String,
    directory: Vec<(u32, u32, u32)>,
    digest: String,
}

fn platform() -> HostPlatform {
    HostPlatform::current().expect("checked Windows host architecture")
}

fn is_host_pe(path: &Path) -> bool {
    regular(path) && fs::File::open(path).is_ok_and(|file| pe_matches(file, platform()))
}

fn outside_acp(path: &Path) -> bool {
    !path.components().any(|part| part.as_os_str().eq_ignore_ascii_case("acp-runtime"))
}

fn path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn regular(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    windows::local_path(path)
        && outside_acp(path)
        && path
            .symlink_metadata()
            .is_ok_and(|meta| meta.is_file() && meta.file_attributes() & 0x400 == 0)
}

fn absent(path: &Path) -> bool {
    path.symlink_metadata().is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn digest(path: &Path) -> Result<String, String> {
    hash_file::<Sha256>(path)
}

fn hash_file<D: Digest>(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|_| "CLI file unavailable")?;
    let mut hash = D::new();
    let mut buffer = [0; 65536];
    loop {
        check_cancelled()?;
        let count = file.read(&mut buffer).map_err(|_| "CLI file read failed")?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hex::encode(&hash.finalize()[..]))
}

fn private_file(path: &Path) -> Result<fs::File, String> {
    let _parent = DirectoryGuard::open(path.parent().ok_or("missing parent")?)
        .map_err(|_| "unsafe CLI parent")?;
    private::open_credential_file(path, false).map_err(|_| "unsafe CLI file".into())
}

fn read_json(file: fs::File) -> Option<serde_json::Value> {
    if file.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_reader(file.take(1024 * 1024)).ok()
}

struct Npm {
    node: PathBuf,
    script: PathBuf,
}

impl Npm {
    fn resolve(write: &WriteEnvironment) -> Result<Self, String> {
        let npm = write
            .npm
            .as_deref()
            .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("npm.cmd")))
            .ok_or("trusted npm.cmd required")?;
        let dir = npm.parent().ok_or("missing npm parent")?;
        let node = dir.join("node.exe");
        let script = dir.join("node_modules/npm/bin/npm-cli.js");
        let _parent =
            DirectoryGuard::open(script.parent().unwrap()).map_err(|_| "unsafe npm directory")?;
        if !regular(npm) || !is_host_pe(&node) || !regular(&script) {
            return Err("matching Windows Node and npm required".into());
        }
        Ok(Self { node, script })
    }

    fn check(&self, app: AppId) -> Result<(), String> {
        if native_cli::npm_allows_scripts(app, platform()) {
            let temp = private::PrivateTempDir::new_in(&std::env::temp_dir(), "shiju-npm-")
                .map_err(|_| "private npm home unavailable")?;
            let mut cmd =
                process::isolated(&self.node, temp.path(), &[self.node.parent().unwrap().into()])?;
            cmd.arg(&self.script).arg("--version");
            let value = process::execute(cmd, false, false)?;
            let source = native_cli::npm_source(app, platform()).ok_or("missing npm source")?;
            if !source
                .version(value.trim())
                .is_some_and(|v| (v.major, v.minor, v.patch) >= (11, 19, 1))
            {
                return Err("npm 11.19.1 required for lifecycle script policy".into());
            }
        }
        Ok(())
    }

    fn install(
        &self,
        app: AppId,
        version: &str,
        home: &Path,
        destination: &Path,
    ) -> Result<(), String> {
        let mut cmd = process::isolated(&self.node, home, &[self.node.parent().unwrap().into()])?;
        cmd.arg(&self.script)
            .args(native_cli::npm_install_args(app, platform(), version)?)
            .env("npm_config_prefix", destination)
            .env("npm_config_cache", home.join("cache"))
            .env("npm_config_userconfig", home.join("user.npmrc"))
            .env("npm_config_globalconfig", home.join("global.npmrc"))
            .env("npm_config_audit", "false")
            .env("npm_config_fund", "false");
        process::execute(cmd, true, false).map(|_| ())
    }
}

fn npm_entry(app: AppId, tool: &str, root: &Path, managed: bool) -> Option<(PathBuf, String)> {
    let source = native_cli::npm_source(app, platform())?;
    let package = root.join("node_modules").join(source.package);
    let _parent = DirectoryGuard::open(&package).ok()?;
    let file = |path: &Path| {
        if managed {
            private_file(path).ok()
        } else if regular(path) {
            fs::File::open(path).ok()
        } else {
            None
        }
    };
    let manifest = read_json(file(&package.join("package.json"))?)?;
    let version = source.version(manifest["version"].as_str()?)?.to_string();
    let entry = package.join(package_bin(&manifest, source.package, tool)?);
    let _bin = DirectoryGuard::open(entry.parent()?).ok()?;
    file(&entry)?;
    if app == AppId::Nova
        && (entry != package.join("scripts/bin-wrapper.mjs")
            || !absent(&package.join("dist/shiju-session-model.mjs"))
            || !absent(&package.join("dist/shiju-session-mcp.mjs")))
    {
        return None;
    }
    let shim = file(&root.join(format!("{tool}.cmd")))?;
    if shim.metadata().ok()?.len() > 16384 {
        return None;
    }
    let mut content = String::new();
    shim.take(16384).read_to_string(&mut content).ok()?;
    let relative = entry.strip_prefix(root).ok()?.to_str()?.replace('/', "\\");
    if !content.replace('/', "\\").contains(&format!("\\{relative}\"")) {
        return None;
    }
    Some((entry, version))
}

fn observation(
    app: AppId,
    host: &str,
    path: &Path,
    real: &Path,
    source: Source,
    version: Option<String>,
) -> AppInstallation {
    let entry = path.to_string_lossy().to_string();
    AppInstallation {
        id: identity::installation_id(host, app, &path_key(path)),
        target_host_id: host.into(),
        app_id: app,
        environment: Env::Windows,
        path: entry,
        real_path: Some(real.to_string_lossy().into_owned()),
        source,
        is_path_default: false,
        runtime_status: if version.is_some() {
            Status::Runnable
        } else {
            Status::ProbeFailed { reason: Failure::InvalidVersionOutput }
        },
        version,
    }
}

fn external(
    app: AppId,
    tool: &str,
    env: &LocalReadEnvironment,
    write: Option<&WriteEnvironment>,
) -> Vec<AppInstallation> {
    let mut found = vec![];
    if app == AppId::ShiJu {
        if let Ok(path) = acp_agent_registry::employee_acp_executable()
            && is_host_pe(&path)
        {
            let version = process::probe(app, &path, None, None).ok();
            found.push(observation(app, &env.host_id, &path, &path, Source::Native, version));
        }
        return found;
    }
    // Never bypass a failed receipt check by rediscovering a managed entry via PATH.
    let private_root = write.map(|w| path_key(&w.prefix));
    let paths: Vec<_> = env
        .search_paths
        .iter()
        .filter(|p| {
            windows::local_path(p)
                && outside_acp(p)
                && !private_root
                    .as_ref()
                    .is_some_and(|root| Path::new(&path_key(p)).starts_with(root))
                && DirectoryGuard::open(p).is_ok()
        })
        .cloned()
        .collect();
    let node = windows::find_executable("node", &paths, Some(".EXE")).filter(|n| is_host_pe(n));
    for directory in &paths {
        let dirs = std::slice::from_ref(directory);
        let Some(path) = windows::find_executable(tool, dirs, Some(".EXE;.CMD")).or_else(|| {
            (app == AppId::Trae)
                .then(|| windows::find_executable("trae-cli", dirs, Some(".EXE")))
                .flatten()
        }) else {
            continue;
        };
        if !regular(&path) || DirectoryGuard::open(path.parent().unwrap()).is_err() {
            continue;
        }
        let (real, source, expected) =
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd")) {
                if app == AppId::Cursor
                    && is_host_pe(&directory.join("node.exe"))
                    && regular(&directory.join("index.js"))
                {
                    (directory.join("index.js"), Source::Native, None)
                } else if let Some((bin, v)) = npm_entry(app, tool, directory, false) {
                    (bin, Source::System, Some(v))
                } else {
                    continue;
                }
            } else if app != AppId::Nova && is_host_pe(&path) {
                (path.clone(), Source::Native, None)
            } else {
                continue;
            };
        if app == AppId::Junie && assets::identify(app, &real).is_none() {
            // The vendor shim can apply pending updates, even during --version.
            continue;
        }
        if app == AppId::Harn
            && (!absent(&directory.join("harn-native.exe"))
                || !absent(&directory.join("shiju_stdio.py")))
        {
            continue;
        }
        let sibling = directory.join("node.exe");
        let runtime = if is_host_pe(&sibling) { Some(sibling.as_path()) } else { node.as_deref() };
        let version = if app == AppId::CorustAgent {
            assets::identify(app, &real)
                .and_then(|v| process::probe(app, &real, None, Some(v)).ok())
        } else {
            process::probe(app, &real, runtime, expected.as_deref()).ok()
        };
        let mut inst = observation(app, &env.host_id, &path, &real, source, version);
        if !found.iter().any(|i| i.id == inst.id) {
            inst.is_path_default = found.is_empty();
            found.push(inst);
        }
    }
    found
}

fn owned(
    app: AppId,
    host: &str,
    tool: &str,
    root: &Path,
    write: &WriteEnvironment,
) -> Result<Option<Installed>, String> {
    if absent(root) {
        return Ok(None);
    }
    let guard =
        DirectoryGuard::open_private(root, false).map_err(|_| "untrusted Windows installation")?;
    let receipt =
        read_json(private_file(&root.join(".shiju-native.json"))?).ok_or("invalid CLI receipt")?;
    let version = receipt["version"].as_str().ok_or("missing CLI version")?;
    let (path, real, node, source) = if app == AppId::Vibe
        && assets::versions(app).contains(&version)
    {
        let path = root.join("Scripts/vibe.exe");
        private_file(&path)?;
        private_file(&root.join("pyvenv.cfg"))?;
        if !is_host_pe(&path) {
            return Err("invalid Vibe launcher".into());
        }
        (path.clone(), path, None, Source::System)
    } else if native_cli::npm_source(app, platform()).is_some() {
        let (entry, actual) =
            npm_entry(app, tool, root, true).ok_or("npm entry ownership mismatch")?;
        if actual != version {
            return Err("package version changed".into());
        }
        (root.join(format!("{tool}.cmd")), entry, Some(Npm::resolve(write)?.node), Source::System)
    } else {
        let asset = assets::find(app, version).ok_or("unreviewed Windows binary")?;
        let (entry, real, node) = assets::resolve(asset, root)?;
        (entry, real, node, Source::Native)
    };
    let hash = digest(&real)?;
    if receipt["app"] != serde_json::to_value(app).unwrap()
        || receipt["sha256"] != hash
        || receipt["entry"] != digest(&path)?
    {
        return Err("Windows CLI identity changed".into());
    }
    let observed = process::probe(app, &real, node.as_deref(), Some(version))?;
    let mut instance = observation(app, host, &path, &real, source, Some(observed));
    // The executable can live in a versioned subdirectory of the vendor bundle.
    instance.id = identity::installation_id(host, app, &path_key(root));
    Ok(Some(Installed {
        instance,
        release: version.to_owned(),
        directory: guard.identity().map_err(|_| "CLI directory changed")?,
        digest: hash,
    }))
}

pub async fn native_cli_releases(
    client: &reqwest::Client,
    app: AppId,
) -> Result<Vec<String>, UnknownReason> {
    HostPlatform::current().ok_or(UnknownReason::Unsupported)?;
    if app == AppId::ShiJu {
        return app_self_update::fetch_shiju_cli_release(
            client,
            app_self_update::OFFICIAL_RELEASE_API,
        )
        .await
        .map_err(|_| UnknownReason::Network)?
        .map(|r| vec![r.version().to_string()])
        .ok_or(UnknownReason::NoSuitableRelease);
    }
    if let Some(source) = native_cli::npm_source(app, platform()) {
        return latest::npm_source_releases(client, source).await;
    }
    let releases = assets::versions(app);
    if releases.is_empty() {
        return Err(UnknownReason::Unsupported);
    }
    Ok(releases.into_iter().map(str::to_owned).collect())
}

pub fn native_cli_status(
    app: AppId,
    env: &LocalReadEnvironment,
    write: Option<&WriteEnvironment>,
) -> Result<NativeCliStatus, String> {
    HostPlatform::current().ok_or("unsupported Windows host")?;
    let mut entry = identity::native_cli_entry(app).ok_or("unknown native CLI")?;
    let tool = executable(app, platform()).ok_or("unknown native command")?;
    entry.cli_command = Some(tool.clone());
    let mut installations = external(app, &tool, env, write);
    let mut managed_installation = None;
    let mut can_install = false;
    let mut can_update = false;
    let versions = assets::versions(app);
    let version_mode = if app == AppId::ShiJu {
        Mode::InPlace
    } else if native_cli::npm_source(app, platform()).is_some() {
        Mode::Selectable
    } else if !versions.is_empty() {
        Mode::FixedRelease
    } else {
        Mode::Unavailable
    };
    if let Some(write) = write
        && outside_acp(&write.prefix)
        && let Ok(_guard) = DirectoryGuard::open_private(&write.prefix, false)
        && matches!(version_mode, Mode::Selectable | Mode::FixedRelease)
    {
        let ready = absent(&write.prefix.join(format!(".previous-{tool}")))
            && if app == AppId::Vibe {
                write.tool("uv").is_ok() && write.tool("python").is_ok()
            } else if app == AppId::Kiro {
                write.tool("python").is_ok()
            } else {
                version_mode == Mode::FixedRelease
                    || Npm::resolve(write).and_then(|n| n.check(app)).is_ok()
            };
        let root = write.prefix.join(&tool);
        if let Ok(Some(installed)) = owned(app, &env.host_id, &tool, &root, write) {
            let inst = installed.instance;
            can_update = ready
                && (version_mode == Mode::Selectable
                    || versions.first().copied() != Some(installed.release.as_str()));
            managed_installation = Some(inst.id.clone());
            installations.push(inst);
        }
        can_install = ready && installations.is_empty() && absent(&root);
    }
    let official = match app {
        AppId::ShiJu => Some("https://github.com/hunzhiwange/shiju/releases/latest"),
        AppId::Poolside => Some("https://github.com/poolsideai/pool#install"),
        AppId::Hermes => {
            Some("https://hermes-agent.nousresearch.com/docs/getting-started/installation")
        }
        AppId::Vibe => Some("https://docs.mistral.ai/vibe/code/cli/"),
        AppId::Kiro => Some("https://kiro.dev/docs/getting-started/installation/"),
        AppId::Trae => Some("https://docs.trae.cn/cli_agent-client-protocol"),
        AppId::Agy => Some("https://antigravity.google/cli"),
        _ => None,
    };
    let command = official.map(|url| format!("Start-Process '{url}'")).or_else(|| {
        let source = native_cli::npm_source(app, platform())?;
        Some(format!("Start-Process 'https://www.npmjs.com/package/{}'", source.package))
    });
    let mut manual_guidance: Vec<_> = installations
        .iter()
        .filter(|inst| !can_update || Some(&inst.id) != managed_installation.as_ref())
        .map(|inst| NativeCliManualGuidance {
            installation_id: Some(inst.id.clone()),
            action: Action::Update,
            source: inst.source,
            command: command.clone(),
        })
        .collect();
    if installations.is_empty() && !can_install {
        manual_guidance.push(NativeCliManualGuidance {
            installation_id: None,
            action: Action::Install,
            source: Source::Unknown,
            command,
        });
    }
    Ok(NativeCliStatus {
        entry,
        workbench_installation: None,
        installations,
        managed_installation,
        environment: Env::Windows,
        version_mode,
        can_install,
        can_update,
        manual_guidance,
    })
}

pub fn preview(
    request: AppActionPreviewRequest,
    env: &LocalReadEnvironment,
    write: &WriteEnvironment,
) -> Result<Plan, String> {
    HostPlatform::current().ok_or("unsupported Windows host")?;
    let app = request.app_id;
    if !outside_acp(&write.prefix)
        || env.host_id.is_empty()
        || !windows::local_path(&env.home)
        || env.search_paths != [write.prefix.join("bin")]
    {
        return Err("isolated Windows host required".into());
    }
    let tool = executable(app, platform()).ok_or("unknown Windows native CLI")?;
    let guard = DirectoryGuard::open_private(&write.prefix, false)
        .map_err(|_| "private Windows prefix required")?;
    if !absent(&write.prefix.join(format!(".previous-{tool}"))) {
        return Err("previous Windows installation pending recovery".into());
    }
    let previous = owned(app, &env.host_id, &tool, &write.prefix.join(&tool), write)?;
    let current = previous.as_ref().map(|old| (old.instance.id.0.as_str(), old.release.as_str()));
    selection(&request, current, platform(), &assets::versions(app))?;
    let installer = if native_cli::npm_source(app, platform()).is_some() {
        let npm = Npm::resolve(write)?;
        npm.check(app)?;
        Some((digest(&npm.node)?, digest(&npm.script)?))
    } else {
        None
    };
    let helper = match app {
        AppId::Kiro => Some(digest(&write.tool("python")?)?),
        AppId::Vibe => {
            Some(format!("{}:{}", digest(&write.tool("uv")?)?, digest(&write.tool("python")?)?))
        }
        _ => None,
    };
    Ok(Plan {
        request,
        helper,
        source: if installer.is_some() || app == AppId::Vibe {
            Source::System
        } else {
            Source::Native
        },
        host: env.host_id.clone(),
        root: guard.identity().map_err(|_| "Windows prefix unavailable")?,
        previous,
        installer,
    })
}

fn check_cancelled() -> Result<(), String> {
    if operations::current().is_some_and(|o| o.is_cancelled()) {
        return Err("operation cancelled".into());
    }
    Ok(())
}

/// Install into a fresh private generation. Keep the previous one outside
/// automatic temp cleanup until the published entry has passed its own probe.
pub fn run(plan: Plan, env: LocalReadEnvironment, write: WriteEnvironment) -> Result<(), String> {
    check_cancelled()?;
    let _prefix = DirectoryGuard::open_private(&write.prefix, false)
        .map_err(|_| "private Windows prefix required")?;
    let revalidate = || {
        check_cancelled()?;
        if preview(plan.request.clone(), &env, &write)? != plan {
            return Err("installation changed since preview".to_owned());
        }
        Ok(())
    };
    revalidate()?;
    let app = plan.request.app_id;
    let tool = executable(app, platform()).ok_or("unknown Windows command")?;
    let version = plan.request.target.cli_version().ok_or("version required")?.0;
    let root = write.prefix.join(&tool);
    let stage = private::PrivateTempDir::new_in(&write.prefix, "stage-")
        .map_err(|_| "private staging unavailable")?;
    let destination = stage.path().join("payload");
    private::create_or_verify(&destination).map_err(|_| "private CLI directory required")?;
    let (path, real) = if app == AppId::Vibe {
        let uv = write.tool("uv")?;
        let python = write.tool("python")?;
        let home = stage.path();
        let command = || {
            let mut cmd = process::isolated(&uv, home, &[python.parent().unwrap().into()])?;
            cmd.env("UV_CACHE_DIR", home.join("cache"))
                .env("UV_LINK_MODE", "copy")
                .env("UV_PYTHON_DOWNLOADS", "never")
                .arg("--no-config");
            Ok::<_, String>(cmd)
        };
        let mut venv = command()?;
        venv.args(["venv", "--relocatable", "--python"]).arg(&python).arg(&destination);
        process::execute(venv, true, false)?;
        let mut install = command()?;
        install
            .args([
                "pip",
                "install",
                "--no-build",
                "--default-index",
                "https://pypi.org/simple",
                "--python",
            ])
            .arg(destination.join("Scripts/python.exe"))
            .arg(format!("mistral-vibe=={version}"));
        process::execute(install, true, false)?;
        let path = destination.join("Scripts/vibe.exe");
        private_file(&path)?;
        (path.clone(), path)
    } else if plan.installer.is_some() {
        Npm::resolve(&write)?.install(app, version, stage.path(), &destination)?;
        let (entry, actual) =
            npm_entry(app, &tool, &destination, true).ok_or("invalid installed npm package")?;
        if actual != version {
            return Err("unexpected npm version".into());
        }
        (destination.join(format!("{tool}.cmd")), entry)
    } else {
        let asset = assets::find(app, version).ok_or("unreviewed Windows asset")?;
        assets::install(asset, stage.path(), &destination, &write)?;
        let (entry, real, _) = assets::resolve(asset, &destination)?;
        (entry, real)
    };
    let receipt = serde_json::json!({"app":app,"version":version,"entry":digest(&path)?,"sha256":digest(&real)?});
    let file = fs::File::create_new(destination.join(".shiju-native.json"))
        .map_err(|_| "cannot create CLI receipt")?;
    serde_json::to_writer(file, &receipt).map_err(|_| "cannot write CLI receipt")?;
    owned(app, &env.host_id, &tool, &destination, &write)?.ok_or("staging probe failed")?;
    revalidate()?;
    check_cancelled()?;
    let backup = write.prefix.join(format!(".previous-{tool}"));
    if !absent(&backup) {
        return Err("previous Windows installation pending recovery".into());
    }
    if plan.previous.is_some() {
        fs::rename(&root, &backup).map_err(|_| "Windows CLI in use or changed")?;
    }
    let publish = fs::rename(&destination, &root);
    let activated = publish.is_ok();
    let result = publish.map_err(|_| "Windows CLI activation failed".to_owned()).and_then(|_| {
        let installed = owned(app, &env.host_id, &tool, &root, &write)?
            .ok_or("Windows CLI postflight failed")?;
        if plan.previous.as_ref().is_some_and(|old| old.instance.id != installed.instance.id) {
            return Err("Windows installation identity changed".into());
        }
        check_cancelled()
    });
    if let Err(error) = result {
        if activated {
            fs::rename(&root, &destination).map_err(|_| "Windows activation rollback failed")?;
        }
        if plan.previous.is_some() {
            fs::rename(&backup, &root).map_err(|_| "Windows installation recovery required")?;
        }
        check_cancelled()?;
        return Err(error);
    }
    if plan.previous.is_some() {
        fs::remove_dir_all(backup).map_err(|_| "previous installation cleanup failed")?;
    }
    Ok(())
}
