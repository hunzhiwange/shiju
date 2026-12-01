//! The official runtime owns the OAuth files in this connection's private home.
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use reqwest::{Client, Method, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use vw_api_app_auth::AuthRegion;

use super::super::Authorization;
use super::{ApiError, StatusCode, unavailable};

const PROVIDER: &str = "managed:kimi-code";
const START_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RESPONSE: usize = 1024 * 1024;

pub(super) fn runtime_missing() -> ApiError {
    ApiError::not_implemented(
        "Kimi native sessions require an isolated runtime bound to the connected account",
    )
}

pub(super) fn runtime_error() -> ApiError {
    ApiError { status: StatusCode::BAD_GATEWAY, message: "Kimi native runtime unavailable".into() }
}

pub(super) fn not_bound() -> ApiError {
    ApiError::conflict("Kimi native runtime needs independent authorization")
}

#[derive(Clone)]
pub(super) struct Launch {
    pub(super) root: PathBuf,
    program: Option<PathBuf>,
    path: OsString,
}

impl Launch {
    pub(super) fn resolve(authorization: &Authorization, id: &str) -> Result<Self, ApiError> {
        let root = authorization.host.credential_root.as_ref().ok_or_else(unavailable)?;
        let id = uuid::Uuid::parse_str(id).map_err(|_| unavailable())?;
        let paths = &authorization.host.search_paths;
        // These paths come from the execution host. Never accept a request path,
        // a project ACP override, or a package-manager command.
        let uid = unsafe { libc::geteuid() };
        let program = paths
            .iter()
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join("kimi"))
            .find(|candidate| candidate.is_file())
            .and_then(|candidate| candidate.canonicalize().ok())
            .filter(|candidate| {
                candidate.metadata().is_ok_and(|meta| {
                    meta.is_file()
                        && meta.mode() & 0o111 != 0
                        && meta.mode() & 0o022 == 0
                        && (meta.uid() == uid || meta.uid() == 0)
                })
            });
        let path = std::env::join_paths(paths.iter().filter(|item| item.is_absolute()))
            .map_err(|_| runtime_missing())?;
        Ok(Self { root: root.join("kimi-runtime").join(id.to_string()), program, path })
    }

    /// Prevent multiple gateway processes from using the same official home at once.
    pub(super) fn lock(&self) -> Result<fs::File, ApiError> {
        use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
        let parent = self.root.parent().ok_or_else(unavailable)?;
        check_directory(parent.parent().ok_or_else(unavailable)?)?;
        create_directory(parent)?;
        let mut name = self.root.file_name().ok_or_else(unavailable)?.to_owned();
        name.push(".lock");
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(parent.join(name))
            .map_err(|_| unavailable())?;
        let metadata = file.metadata().map_err(|_| unavailable())?;
        if !metadata.is_file()
            || metadata.uid() != unsafe { libc::geteuid() }
            || metadata.mode() & 0o077 != 0
        {
            return Err(unavailable());
        }
        // The lock lives outside the profile so revocation can remove the tree safely.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(ApiError::conflict("Kimi isolated runtime is busy on this host"));
        }
        Ok(file)
    }

    pub(super) fn prepare(&self) -> Result<(), ApiError> {
        let host_root = self.root.parent().and_then(Path::parent).ok_or_else(unavailable)?;
        check_directory(host_root)?;
        create_directory(self.root.parent().ok_or_else(unavailable)?)?;
        create_directory(&self.root)?;
        create_directory(&self.data())?;
        self.initialize_policy()
    }

    fn initialize_policy(&self) -> Result<(), ApiError> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        // Only seed a fresh directory. The official login owns subsequent model
        // and OAuth settings and must preserve the restricted runtime fields.
        let path = self.data().join("config.toml");
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path) {
            Ok(mut file) => file
                .write_all(b"[tools]\nenabled = [\"*\"]\n[workspace]\nrequire_trust = true\n")
                .and_then(|_| file.sync_all())
                .map_err(|_| unavailable())?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(unavailable()),
        }
        self.check_policy()
    }

    pub(super) fn check_policy(&self) -> Result<(), ApiError> {
        use std::{io::Read, os::unix::fs::OpenOptionsExt};
        let path = self.data().join("config.toml");
        let file = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .map_err(|_| runtime_error())?;
        let info = file.metadata().map_err(|_| runtime_error())?;
        if !info.is_file()
            || info.len() > MAX_RESPONSE as u64
            || info.uid() != unsafe { libc::geteuid() }
            || info.mode() & 0o022 != 0
        {
            return Err(runtime_error());
        }
        let mut data = String::new();
        file.take((MAX_RESPONSE + 1) as u64)
            .read_to_string(&mut data)
            .map_err(|_| runtime_error())?;
        if data.len() > MAX_RESPONSE {
            return Err(runtime_error());
        }
        let config = data.parse::<toml::Table>().map_err(|_| runtime_error())?;
        let tools = config
            .get("tools")
            .and_then(|tools| tools.get("enabled"))
            .and_then(toml::Value::as_array);
        let trusted = config
            .get("workspace")
            .and_then(|workspace| workspace.get("require_trust"))
            .and_then(toml::Value::as_bool);
        // The documented global allowlist blocks tool execution in the native
        // engine itself. The ACP permission mode guards host callbacks as well.
        if !tools.is_some_and(|tools| tools.len() == 1 && tools[0].as_str() == Some("*"))
            || trusted != Some(true)
            || config.get("hooks").is_some_and(|hooks| !hooks.as_array().is_some_and(Vec::is_empty))
        {
            return Err(ApiError::conflict("Kimi isolated runtime policy changed"));
        }
        Ok(())
    }

    fn program(&self) -> Result<&Path, ApiError> {
        self.program.as_deref().ok_or_else(runtime_missing)
    }

    fn data(&self) -> PathBuf {
        self.root.join("profile")
    }

    fn environment(&self) -> [(OsString, OsString); 6] {
        [
            ("HOME".into(), self.root.clone().into_os_string()),
            ("KIMI_CODE_HOME".into(), self.data().into_os_string()),
            ("PATH".into(), self.path.clone()),
            ("KIMI_DISABLE_TELEMETRY".into(), "1".into()),
            ("KIMI_CODE_WATCH".into(), "0".into()),
            ("KIMI_CODE_NO_AUTO_UPDATE".into(), "1".into()),
        ]
    }

    pub(super) fn acp_config(&self) -> Result<acp_types::AcpAgentConfig, ApiError> {
        self.check_policy()?;
        // Reuse ACP's permissions and lifecycle. env -i prevents process-wide
        // provider settings, hooks, keys, and proxies reaching the native runtime.
        let mut args = vec!["-i".into()];
        for (key, value) in self.environment() {
            let mut entry = key;
            entry.push(OsStr::new("="));
            entry.push(value);
            args.push(entry.into_string().map_err(|_| runtime_missing())?);
        }
        args.push(self.program()?.to_str().ok_or_else(runtime_missing)?.into());
        args.push("acp".into());
        Ok(acp_types::AcpAgentConfig { command: "/usr/bin/env".into(), args, env: HashMap::new() })
    }

    pub(super) fn erase(&self) -> Result<(), ApiError> {
        match self.root.symlink_metadata() {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => {
                check_directory(self.root.parent().ok_or_else(unavailable)?)?;
                check_directory(&self.root)?;
                fs::remove_dir_all(&self.root).map_err(|_| unavailable())
            }
        }
    }

    pub(super) fn was_bound(&self, generation: i64) -> bool {
        use std::{io::Read, os::unix::fs::OpenOptionsExt};
        let Ok(file) = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(self.root.join("bound"))
        else {
            return false;
        };
        let safe = file.metadata().is_ok_and(|entry| {
            entry.is_file()
                && entry.uid() == unsafe { libc::geteuid() }
                && entry.mode() & 0o077 == 0
                && entry.len() == 8
        });
        let mut bytes = [0; 8];
        safe && file.take(8).read_exact(&mut bytes).is_ok()
            && i64::from_be_bytes(bytes) == generation
    }

    pub(super) fn mark_bound(&self, generation: i64) -> Result<(), ApiError> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let mark = self.root.join("bound");
        match fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(mark) {
            Ok(mut file) => file
                .write_all(&generation.to_be_bytes())
                .and_then(|_| file.sync_all())
                .map_err(|_| unavailable()),
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && self.was_bound(generation) =>
            {
                Ok(())
            }
            Err(_) => Err(unavailable()),
        }
    }
}

fn check_directory(path: &Path) -> Result<(), ApiError> {
    let entry = path.symlink_metadata().map_err(|_| unavailable())?;
    let uid = unsafe { libc::geteuid() };
    if !entry.is_dir() || entry.uid() != uid || entry.mode() & 0o077 != 0 {
        return Err(unavailable());
    }
    Ok(())
}

fn create_directory(path: &Path) -> Result<(), ApiError> {
    match fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(_) => return Err(unavailable()),
    }
    check_directory(path)
}

#[derive(Deserialize)]
struct Startup {
    origin: Url,
    token: String,
    kimi_agent_protocol_version: String,
}

pub(super) struct Kap {
    child: Child,
    client: Client,
    origin: Url,
    token: String,
}

impl Kap {
    pub(super) fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub(super) async fn start(launch: &Launch) -> Result<Self, ApiError> {
        let mut child = Command::new(launch.program()?)
            .args(["web", "--json", "--host", "127.0.0.1", "--port", "0"])
            .env_clear()
            .envs(launch.environment())
            .current_dir(&launch.root)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| runtime_missing())?;
        let output = child.stdout.take().ok_or_else(runtime_error)?;
        let mut line = Vec::new();
        let mut reader = BufReader::new(output).take(8192);
        tokio::time::timeout(START_TIMEOUT, reader.read_until(b'\n', &mut line))
            .await
            .map_err(|_| runtime_error())?
            .map_err(|_| runtime_error())?;
        let Startup { origin, token, kimi_agent_protocol_version } =
            serde_json::from_slice(&line).map_err(|_| runtime_error())?;
        if origin.scheme() != "http"
            || origin.host_str() != Some("127.0.0.1")
            || origin.port().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !kimi_agent_protocol_version.starts_with("1.")
            || token.len() < 24
            || token.len() > 256
            || !token.bytes().all(|byte| byte.is_ascii_graphic())
        {
            return Err(runtime_error());
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(35))
            .build()
            .map_err(|_| runtime_error())?;
        Ok(Self { child, client, origin, token })
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, ApiError> {
        let url = self.origin.join(path).map_err(|_| runtime_error())?;
        let mut request = self.client.request(method, url).bearer_auth(&self.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let mut response = request.send().await.map_err(|_| runtime_error())?;
        if !response.status().is_success() {
            return Err(runtime_error());
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| runtime_error())? {
            if chunk.len() > MAX_RESPONSE.saturating_sub(bytes.len()) {
                return Err(runtime_error());
            }
            bytes.extend_from_slice(&chunk);
        }
        let mut result: Value = serde_json::from_slice(&bytes).map_err(|_| runtime_error())?;
        if result["code"].as_u64() != Some(0) {
            return Err(runtime_error());
        }
        Ok(result["data"].take())
    }

    pub(super) async fn start_login(&self, region: AuthRegion) -> Result<Value, ApiError> {
        self.call(
            Method::POST,
            "/api/v1/oauth/login",
            Some(json!({"provider":PROVIDER, "region":region})),
        )
        .await
    }

    pub(super) async fn poll_login(&self) -> Result<Value, ApiError> {
        self.call(Method::GET, "/api/v1/oauth/login", None).await
    }

    pub(super) async fn logout(&self) {
        let _ = self
            .call(Method::POST, "/api/v1/oauth/logout", Some(json!({"provider":PROVIDER})))
            .await;
    }

    pub(super) async fn stop(mut self) -> Result<(), ApiError> {
        if self.alive() {
            self.child.kill().await.map_err(|_| runtime_error())?;
        }
        Ok(())
    }

    pub(super) async fn verify(
        &self,
        region: AuthRegion,
        identity: &[u8; 32],
    ) -> Result<(), ApiError> {
        let result = self.call(Method::GET, "/api/v1/oauth/userinfo", None).await?;
        if result["kind"] != "ok" {
            return Err(not_bound());
        }
        let account = &result["userInfo"];
        let region = match region {
            AuthRegion::MainlandCn => "mainland-cn",
            AuthRegion::Global => "global",
        };
        // KAP projects the same regional user_id from the official account service
        // as camelCase userId. Use the original regional identity, never profile labels.
        if self.call(Method::GET, "/api/v1/oauth/region", None).await?["region"] != region {
            return Err(ApiError::conflict("Kimi isolated login belongs to another region"));
        }
        let subject = identity_field(&account["userId"]).ok_or_else(runtime_error)?;
        let actual: [u8; 32] = Sha256::digest(format!("{region}:{subject}")).into();
        if &actual != identity {
            return Err(ApiError::conflict("Kimi isolated login belongs to another account"));
        }
        Ok(())
    }

    pub(super) async fn models(&self) -> Result<Value, ApiError> {
        let data = self.call(Method::GET, "/api/v1/models", None).await?;
        let models = data["items"].as_array().ok_or_else(runtime_error)?;
        let models = models
            .iter()
            .filter(|model| model["provider"] == PROVIDER)
            .filter_map(|model| {
                let id = identity_field(&model["model"])?;
                let label = identity_field(&model["display_name"]).unwrap_or_else(|| id.clone());
                Some(json!({"id":id,"label":label,"context_tokens":model["max_context_size"].as_u64()}))
            })
            .collect::<Vec<_>>();
        Ok(json!(models))
    }

    pub(super) async fn quota(&self) -> Result<Value, ApiError> {
        let data = self.call(Method::GET, "/api/v1/oauth/usage", None).await?;
        if data["kind"] != "ok" {
            return Err(ApiError {
                status: StatusCode::BAD_GATEWAY,
                message: "Kimi quota unavailable".into(),
            });
        }
        let quota = &data["quota"];
        let mut windows = serde_json::Map::new();
        for key in ["limit5h", "limit7d", "monthTotal", "monthCode"] {
            let entry = &quota["usages"][key];
            if let Some(ratio) =
                entry["usedRatio"].as_f64().filter(|ratio| (0.0..=1.0).contains(ratio))
            {
                windows.insert(
                    key.into(),
                    json!({"usedRatio":ratio,"resetAt":identity_field(&entry["resetAt"])}),
                );
            }
        }
        Ok(json!({"windows":windows,"balanceCents":quota["extraUsage"]["balanceCents"].as_i64()}))
    }
}

fn identity_field(raw: &Value) -> Option<String> {
    match raw {
        Value::String(value) => {
            let value = value.trim();
            (!value.is_empty() && value.len() <= 256 && !value.chars().any(char::is_control))
                .then(|| value.into())
        }
        Value::Number(value) => Some(value.to_string()),
        _ => None,
    }
}
