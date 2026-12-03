use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    time::Duration,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use vw_agent::provider::model_connection_test_support::acp_bound as suite;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_cursor_macos.rs"]
mod cursor_macos;

#[path = "acp_bound_deepagents_macos.rs"]
mod deepagents_macos;

#[path = "acp_bound_gemini_macos.rs"]
mod gemini_macos;

#[path = "acp_bound_droid_macos.rs"]
mod droid_macos;

#[path = "acp_bound_kiro_macos.rs"]
mod kiro_macos;

#[path = "acp_bound_qoder_macos.rs"]
mod qoder_macos;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_nova_macos.rs"]
mod nova_macos;

#[cfg(all(any(unix, windows), feature = "employee-acp-test-support", debug_assertions))]
#[path = "employee_acp_roundtrip.rs"]
mod employee_fixture;

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[path = "acp_bound_mimo_macos.rs"]
mod mimo_macos;

const CHILD_CASE: &str = "SHIJU_ACP_BOUND_CHILD_CASE";
const CHILD_STAGE: &str = "SHIJU_ACP_BOUND_CHILD_STAGE";
const RUNTIME_ROOT: &str = "SHIJU_ACP_BOUND_RUNTIME_ROOT";
const CROSS_BACKEND_CHILD: &str = "SHIJU_ACP_BOUND_CROSS_BACKEND_CHILD";

pub async fn cross_backend_regression() {
    if std::env::var_os(CROSS_BACKEND_CHILD).is_some() {
        suite::cross_backend_regression().await;
        return;
    }
    let registrations = super::ACP_BOUND_CASES;
    for &(_, platform, key) in registrations {
        let path = fixture_path(platform, key);
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let card = parse_card(&bytes, platform, key)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert_eq!(
            card.hosts.len(),
            2,
            "{} must cover both release architectures",
            path.display()
        );
    }
    #[cfg(windows)]
    {
        let stage = tempfile::tempdir().unwrap();
        let source = stage.path().join("source");
        fs::create_dir_all(source.join("windows")).unwrap();
        fs::write(source.join("windows/probe"), b"fixture").unwrap();
        let target = stage.path().join("config/acp-runtime");
        copy_runtime(&source, &target).unwrap();
        drop(
            config_runtime_paths::windows_private_dir::DirectoryGuard::open_private(
                &target.join("windows"),
                false,
            )
            .expect("staged ACP runtime must have a private DACL"),
        );
        assert_eq!(fs::read(target.join("windows/probe")).unwrap(), b"fixture");
    }
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().canonicalize().unwrap();
    fs::write(home.join("models.json"), "{}").unwrap();
    let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
    command
        .env_clear()
        .args(["acp_bound_connection_cross_backend_regression", "--exact", "--nocapture"])
        .env(CROSS_BACKEND_CHILD, "1");
    isolated_env(&mut command, &home, &home);
    let output = tokio::time::timeout(Duration::from_secs(100), command.output())
        .await
        .expect("cross-backend gateway regression timed out")
        .expect("start isolated cross-backend regression");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "isolated cross-backend regression exited with {}\n{stdout}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Card {
    platform: String,
    key: String,
    hosts: BTreeMap<String, Host>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Host {
    runtime: Option<Runtime>,
    scenario: Scenario,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Scenario {
    Bound { cases: Vec<suite::Case> },
    Employee,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Runtime {
    discovery: Discovery,
    entry: PathBuf,
    #[serde(default)]
    version: String,
    #[serde(default)]
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeReview {
    host: String,
    version: String,
    sha256: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Discovery {
    Reviewed,
    Installed,
    Employee,
}

fn fixture_path(platform: &str, key: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/acp-model-connections")
        .join(platform)
        .join(format!("{key}.json"))
}

fn relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|part| matches!(part, Component::Normal(_)))
}

fn host_platform(host: &str) -> Option<&'static str> {
    match host {
        "aarch64-apple-darwin" | "x86_64-apple-darwin" => Some("macos"),
        "aarch64-unknown-linux-gnu" | "x86_64-unknown-linux-gnu" => Some("linux"),
        "aarch64-pc-windows-msvc" | "x86_64-pc-windows-msvc" => Some("windows"),
        _ => None,
    }
}

fn native_host() -> Option<String> {
    let suffix = match std::env::consts::OS {
        "macos" => "apple-darwin",
        "linux" if cfg!(target_env = "gnu") => "unknown-linux-gnu",
        "windows" if cfg!(target_env = "msvc") => "pc-windows-msvc",
        _ => return None,
    };
    let host = format!("{}-{suffix}", std::env::consts::ARCH);
    host_platform(&host).map(|_| host)
}

fn reviewed_metadata(version: &str, sha256: &str) -> bool {
    !version.is_empty()
        && version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".+_-".contains(&byte))
        && sha256.len() == 64
        && sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn parse_card(bytes: &[u8], platform: &str, key: &str) -> Result<Card, &'static str> {
    let card: Card = serde_json::from_slice(bytes).map_err(|_| "invalid card schema")?;
    if card.platform != platform || card.key != key || card.hosts.is_empty() {
        return Err("card platform, key or host mismatch");
    }
    for (host, spec) in &card.hosts {
        if host_platform(host) != Some(platform) {
            return Err("host belongs to a different platform");
        }
        let Some(runtime) = &spec.runtime else {
            if let Scenario::Bound { cases } = &spec.scenario
                && key != "employee-acp"
            {
                suite::validate_prelaunch_rejections(cases)?;
                continue;
            }
            return Err("missing reviewed runtime metadata");
        };
        let local_review = runtime.discovery == Discovery::Employee
            && runtime.version.is_empty()
            && runtime.sha256.is_empty();
        if !relative(&runtime.entry)
            || !(runtime.entry.starts_with("bin")
                || runtime.entry.starts_with("config/acp-runtime"))
            || (!local_review && !reviewed_metadata(&runtime.version, &runtime.sha256))
        {
            return Err("invalid reviewed runtime entry, version or digest");
        }
        match (&spec.scenario, key, runtime.discovery) {
            (Scenario::Employee, "employee-acp", Discovery::Employee) => {}
            (Scenario::Bound { cases }, key, Discovery::Installed | Discovery::Reviewed)
                if key != "employee-acp" =>
            {
                suite::validate_cases(cases)?;
            }
            _ => return Err("scenario does not match the registered ACP backend"),
        }
    }
    Ok(card)
}

fn employee_runtime_review(root: &Path, native: &str) -> RuntimeReview {
    let path = root
        .join("bin/employee-acp-runtime.json")
        .canonicalize()
        .expect("review the native ShiJu runtime and supply bin/employee-acp-runtime.json");
    assert!(path.starts_with(root) && path.is_file(), "runtime review escaped its isolated root");
    let review: RuntimeReview = serde_json::from_slice(&fs::read(path).unwrap())
        .expect("invalid Employee ACP runtime review");
    assert_eq!(review.host, native, "runtime review belongs to a different architecture");
    assert!(reviewed_metadata(&review.version, &review.sha256), "invalid runtime review metadata");
    review
}

fn verified_entry(root: &Path, key: &str, runtime: &Runtime) -> PathBuf {
    let expected =
        root.join(&runtime.entry).canonicalize().expect("reviewed runtime entry missing");
    assert!(
        expected.starts_with(root) && expected.is_file(),
        "runtime entry escaped its isolated root"
    );
    let mut digest = Sha256::new();
    let mut artifact = fs::File::open(&expected).unwrap();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = artifact.read(&mut buffer).unwrap();
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    assert!(
        hex::encode(digest.finalize()).eq_ignore_ascii_case(&runtime.sha256),
        "runtime digest mismatch"
    );

    if runtime.discovery == Discovery::Employee {
        return expected;
    }
    let command = acp_agent_registry::resolve_agent_spec(key)
        .expect("installed ACP entry unavailable")
        .command;
    let discovered = Path::new(&command);
    assert!(
        discovered.is_absolute(),
        "ACP discovery returned an install fallback or an empty command"
    );
    assert_eq!(
        discovered.canonicalize().ok().as_ref(),
        Some(&expected),
        "discovered ACP entry mismatch"
    );
    if runtime.discovery == Discovery::Reviewed {
        let (reviewed, _) = acp_agent_registry::reviewed_agent_command(key)
            .expect("reviewed ACP installation is invalid")
            .expect("reviewed ACP installation unavailable");
        assert_eq!(
            Path::new(&reviewed).canonicalize().ok().as_ref(),
            Some(&expected),
            "reviewed and launch entries differ"
        );
    }
    expected
}

fn copy_runtime(source: &Path, target: &Path) -> std::io::Result<()> {
    for entry in walkdir::WalkDir::new(source) {
        let entry = entry?;
        let destination = target.join(entry.path().strip_prefix(source).unwrap());
        let kind = entry.file_type();
        if kind.is_dir() {
            #[cfg(windows)]
            if destination == target.join("windows") && target.ends_with("config/acp-runtime") {
                config_runtime_paths::windows_private_dir::create_or_verify(&destination)?;
                continue;
            }
            fs::create_dir_all(&destination)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), destination)?;
        } else if kind.is_symlink() {
            let link = fs::read_link(entry.path())?;
            let resolved = entry.path().canonicalize()?;
            if link.is_absolute() || !resolved.starts_with(source) {
                return Err(std::io::Error::other("runtime link escapes its staging root"));
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(link, destination)?;
            #[cfg(windows)]
            if resolved.is_dir() {
                std::os::windows::fs::symlink_dir(link, destination)?;
            } else {
                std::os::windows::fs::symlink_file(link, destination)?;
            }
        } else {
            return Err(std::io::Error::other(
                "runtime staging accepts only files and directories",
            ));
        }
    }
    Ok(())
}

fn isolated_env(command: &mut tokio::process::Command, home: &Path, workspace: &Path) {
    let temp = home.join("t");
    fs::create_dir_all(&temp).unwrap();
    let mut paths = vec![home.join("bin")];
    #[cfg(unix)]
    paths.extend(["/usr/bin", "/bin"].map(PathBuf::from));
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        command.env("SystemRoot", &root);
        paths.push(PathBuf::from(root).join("System32"));
    }
    command
        .env("PATH", std::env::join_paths(paths).unwrap())
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("LOCALAPPDATA", home)
        .env("APPDATA", home)
        .env("TMPDIR", &temp)
        .env("TEMP", &temp)
        .env("TMP", &temp)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("VIBEWINDOW_TEST_ROOT", home)
        .env("VIBEWINDOW_CONFIG_DIR", home.join("config"))
        .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
        .env("VIBEWINDOW_MODELS_PATH", home.join("models.json"))
        .current_dir(workspace)
        .kill_on_drop(true);
}

fn fixture_workspace(stage: &Path, platform: &str, key: &str) -> PathBuf {
    if (platform, key) == ("macos", "opencode") {
        return stage.join("workspace");
    }

    if (platform, key) == ("macos", "openclaw") {
        return stage.join("workspace");
    }

    if matches!(
        (platform, key),
        ("macos", "cursor" | "gemini" | "kilocode" | "kiro" | "qoder" | "trae")
    ) {
        return stage.join("workspace");
    }
    // Restricted Auggie rejects workspaces containing HOME or the staged runtime.
    // Corust and Cortex also reject HOME. Keep Nova's consent and the staged
    // Hermes runtime outside their fixture workspaces.
    if platform == "macos"
        && matches!(
            key,
            "aionrs" | "auggie" | "corust-agent" | "cortex-code" | "deepagents" | "droid"
                | "hermes" | "nova" | "omp" | "stakpak" | "vtcode"
        )
    {
        return stage.join("workspace");
    }
    stage.to_path_buf()
}

fn fixture_layout(stage: &Path, platform: &str, key: &str) -> (PathBuf, PathBuf) {
    if matches!((platform, key), ("macos", "mimo-code" | "junie") | ("windows", "gemini")) {
        // MiMo checks runtime overlap. Junie's launcher grants writes under workspace.
        return (stage.join("home"), stage.join("workspace"));
    }
    (stage.to_path_buf(), fixture_workspace(stage, platform, key))
}

pub async fn run(test: &str, platform: &str, key: &str) {
    let path = fixture_path(platform, key);
    run_from(test, platform, key, path).await;
}

pub async fn run_gemini_windows_positive(test: &str) {
    run_from(test, "windows", "gemini", fixture_path("windows", "gemini-positive")).await;
}

async fn run_from(test: &str, platform: &str, key: &str, path: PathBuf) {
    let mut bytes =
        fs::read(&path).unwrap_or_else(|error| panic!("card fixture {}: {error}", path.display()));
    let deepagents = (platform, key) == ("macos", "deepagents");
    let droid = (platform, key) == ("macos", "droid");
    let kiro = (platform, key) == ("macos", "kiro") && cfg!(target_arch = "aarch64");
    let qoder = (platform, key) == ("macos", "qoder") && cfg!(target_arch = "aarch64");
    let child_case = std::env::var_os(CHILD_CASE);
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if (platform, key) == ("macos", "cursor") && child_case.is_some() {
        bytes = cursor_macos::prepare(&bytes, &std::env::current_dir().unwrap())
            .expect("prepare the isolated Cursor skill fixture");
    }
    if deepagents && child_case.is_some() {
        bytes = deepagents_macos::resolve_tool_path(&bytes, &std::env::current_dir().unwrap())
            .expect("resolve the isolated DeepAgents fixture tool path");
    }
    if droid && child_case.is_some() && cfg!(target_arch = "aarch64") {
        bytes = droid_macos::resolve_tool_path(&bytes, &std::env::current_dir().unwrap())
            .expect("resolve the isolated Droid fixture tool path");
    }
    if kiro && child_case.is_some() {
        bytes = kiro_macos::resolve_tool_path(&bytes, &std::env::current_dir().unwrap())
            .expect("resolve the isolated Kiro fixture tool path");
    }
    if qoder && child_case.is_some() {
        bytes = qoder_macos::resolve_tool_path(&bytes, &std::env::current_dir().unwrap())
            .expect("resolve the isolated Qoder fixture tool path");
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    if (platform, key) == ("macos", "mimo-code") && child_case.is_some() {
        let stage = PathBuf::from(std::env::var_os(CHILD_STAGE).expect("MiMo staging root"));
        bytes = mimo_macos::prepare(&bytes, &stage.join("home"))
            .expect("verify the source-built MiMo fixture provenance");
    }
    let mut card = parse_card(&bytes, platform, key).expect("ACP connection fixture");
    let native = native_host().expect("a native release target is required");
    assert_eq!(host_platform(&native), Some(platform), "run this fixture on its native platform");
    let host = card.hosts.get_mut(&native).expect("card has no case for this native target");
    if let Some(index) = child_case {
        let stage = PathBuf::from(std::env::var_os(CHILD_STAGE).expect("isolated ACP staging root"));
        let (home, workspace) = fixture_layout(&stage, platform, key);
        assert_eq!(
            std::env::var_os("VIBEWINDOW_TEST_ROOT").as_deref(),
            Some(home.as_os_str()),
            "child must use its isolated fixture HOME"
        );
        assert_eq!(
            std::env::current_dir().unwrap().canonicalize().unwrap(),
            workspace,
            "child must run in its isolated workspace"
        );
        println!("\nacp-bound-stage process");
        let entry = host.runtime.as_mut().map(|runtime| {
            if runtime.version.is_empty() {
                let review = employee_runtime_review(&home, &native);
                runtime.version = review.version;
                runtime.sha256 = review.sha256;
            }
            verified_entry(&home, key, runtime)
        });
        let _ = rustls::crypto::ring::default_provider().install_default();
        let index: usize = index.to_str().unwrap().parse().unwrap();
        match &host.scenario {
            Scenario::Bound { cases } => {
                if let Err(reason) = suite::run(&cases[index], key).await {
                    println!("acp-bound-failure {reason}");
                    panic!("ACP bound gateway assertions failed");
                }
            }
            Scenario::Employee => {
                #[cfg(all(
                    any(unix, windows),
                    feature = "employee-acp-test-support",
                    debug_assertions
                ))]
                {
                    let submissions = employee_fixture::run_bound(entry.as_deref().unwrap()).await;
                    assert!(submissions > 0, "employee upstream did not receive a turn");
                    println!(
                        "acp-bound-result external_model_cleared=true external_inference_requests=0"
                    );
                    println!(
                        "acp-bound-result protocol=employee_account authenticated=true submissions={submissions} continuation=true cancellation=true revocation=true"
                    );
                }
                #[cfg(not(all(
                    any(unix, windows),
                    feature = "employee-acp-test-support",
                    debug_assertions
                )))]
                {
                    drop(entry);
                    println!(
                        "acp-bound-failure Employee ACP requires employee-acp-test-support and a debug native ShiJu binary"
                    );
                    panic!("Employee fixture support disabled");
                }
            }
        }
        if let Some(runtime) = &host.runtime {
            println!(
                "acp-bound-runtime host={native} key={key} reviewed_version={} sha256={}",
                runtime.version, runtime.sha256
            );
        } else {
            println!("acp-bound-runtime host={native} key={key} artifact=unavailable");
        }
        return;
    }
    let source = host.runtime.as_ref().map(|runtime| {
        let source = PathBuf::from(std::env::var_os(RUNTIME_ROOT).expect(
            "set SHIJU_ACP_BOUND_RUNTIME_ROOT to a dedicated, credential-free installation tree",
        ))
        .canonicalize()
        .expect("ACP runtime staging tree missing");
        if runtime.version.is_empty() {
            employee_runtime_review(&source, &native);
        }
        source
    });
    let case_count = match &host.scenario {
        Scenario::Bound { cases } => cases.len(),
        Scenario::Employee => 1,
    };
    let mut receipts = Vec::new();
    for index in 0..case_count {
        let directory = if (platform, key) == ("macos", "aionrs") {
            tempfile::Builder::new().prefix("s").tempdir_in("/tmp")
        } else {
            tempfile::tempdir()
        }
        .expect("create isolated ACP staging tree");
        let stage = directory.path().canonicalize().unwrap();
        let (home, workspace) = fixture_layout(&stage, platform, key);
        fs::create_dir_all(&home).unwrap();
        // Copy executable material only. Never inherit the caller's config or accounts.
        if let Some(source) = &source {
            for part in ["bin", "config/acp-runtime"] {
                let from = source.join(part);
                if from.exists() {
                    let from = from.canonicalize().unwrap();
                    assert!(from.starts_with(source), "runtime staging directory escaped");
                    copy_runtime(&from, &home.join(part)).expect("copy isolated ACP installation");
                }
            }
        }
        fs::write(home.join("models.json"), "{}").unwrap();
        fs::create_dir_all(&workspace).unwrap();
        if native == "aarch64-apple-darwin" {
            match key {
                "omp" => fs::write(workspace.join("omp-fixture.txt"), b"OMP_FIXTURE_CONTENT"),
                "stakpak" => fs::write(
                    workspace.join("stakpak-bound-probe.txt"),
                    b"STAKPAK_BOUND_TOOL_RESULT",
                ),
                "vtcode" => fs::write(workspace.join("vtcode-bound-probe.txt"), b"fixture"),
                _ => Ok(()),
            }
            .expect("prepare the isolated workspace probe");
        }
        if (platform, key) == ("macos", "trae") && native == "aarch64-apple-darwin" {
            let skill = home.join(".agents/skills/trae-bound-probe");
            fs::create_dir_all(&skill).expect("prepare TRAE native skill directory");
            fs::write(
                skill.join("SKILL.md"),
                "---\nname: trae-bound-probe\ndescription: Synthetic TRAE regression skill\n---\nTRAE_BOUND_TOOL_RESULT\n",
            )
            .expect("prepare TRAE native skill probe");
        }
        if (platform, key) == ("macos", "openclaw") && native == "aarch64-apple-darwin" {
            fs::write(
                workspace.join("openclaw-bound-probe.txt"),
                b"OPENCLAW_BOUND_TOOL_RESULT\n",
            )
            .expect("prepare OpenClaw workspace probe");
        }
        if key == "gemini" && matches!(native.as_str(), "aarch64-apple-darwin" | "x86_64-pc-windows-msvc") {
            gemini_macos::prepare(&workspace).expect("prepare the Gemini workspace probes");
        }
        if deepagents {
            deepagents_macos::prepare(&workspace).expect("prepare the DeepAgents workspace probe");
        }
        if droid && native == "aarch64-apple-darwin" {
            droid_macos::prepare(&workspace).expect("prepare the Droid workspace probe");
        }
        if kiro {
            kiro_macos::prepare(&workspace).expect("prepare the Kiro workspace probe");
        }
        if qoder {
            qoder_macos::prepare(&workspace).expect("prepare the Qoder workspace probe");
        }
        if native == "aarch64-apple-darwin" && key == "auggie" {
            fs::write(workspace.join("auggie-bound-probe.txt"), b"AUGGIE_BOUND_TOOL_RESULT\n")
                .expect("prepare Auggie workspace probe");
        }
        if native == "aarch64-apple-darwin" && key == "cortex-code" {
            fs::write(workspace.join("cortex-bound-probe.txt"), b"CORTEX_BOUND_TOOL_RESULT")
                .expect("prepare Cortex workspace probe");
        }
        if native == "aarch64-apple-darwin" && key == "opencode" {
            fs::write(workspace.join("opencode-bound-probe.txt"), b"OPENCODE_BOUND_READ_PROBE\n")
                .expect("prepare OpenCode workspace probe");
        }
        if native == "aarch64-apple-darwin" && key == "kilocode" {
            fs::write(workspace.join("kilocode-bound-probe.txt"), b"Kilocode glob probe\n")
                .expect("prepare Kilocode workspace probe");
        }
        if native == "aarch64-apple-darwin" && key == "hermes" {
            let skill = workspace.join(".hermes/skills/hermes-bound-probe");
            fs::create_dir_all(&skill).expect("prepare Hermes native skill directory");
            fs::write(
                skill.join("SKILL.md"),
                "---\nname: hermes-bound-probe\ndescription: Synthetic Hermes regression skill\n---\nHERMES_BOUND_TOOL_RESULT\n",
            )
            .expect("prepare Hermes native skill probe");
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        if (platform, key) == ("macos", "nova") {
            nova_macos::prepare(&home, &workspace)
                .expect("prepare Nova using an authorized ACP_NOVA_TEST_CONSENT file");
        }
        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        command
            .env_clear()
            .args([test, "--ignored", "--exact", "--nocapture"])
            .env(CHILD_CASE, OsString::from(index.to_string()))
            .env(CHILD_STAGE, &stage);
        isolated_env(&mut command, &home, &workspace);
        let output = tokio::time::timeout(Duration::from_secs(240), command.output())
            .await
            .expect("isolated ACP gateway case timed out")
            .expect("start isolated ACP gateway case");
        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<_> = stdout
            .lines()
            .filter(|line| {
                [
                    "acp-bound-stage ",
                    "acp-bound-failure ",
                    "acp-bound-result ",
                    "acp-bound-runtime ",
                ]
                .iter()
                .any(|prefix| line.starts_with(prefix))
            })
            .collect();
        assert!(
            output.status.success()
                && lines.iter().any(|line| line.starts_with("acp-bound-result "))
                && lines.iter().any(|line| line.starts_with("acp-bound-runtime ")),
            "isolated ACP case {index} exited with {}; {}",
            output.status,
            lines.join("; ")
        );
        receipts.extend(
            lines
                .into_iter()
                .filter(|line| {
                    line.starts_with("acp-bound-result ") || line.starts_with("acp-bound-runtime ")
                })
                .map(str::to_owned),
        );
    }
    for receipt in receipts {
        println!("{receipt}");
    }
}

pub fn contract(registrations: &[(&str, &str, &str)]) {
    let registry = acp_agent_registry::built_in_agent_specs();
    assert_eq!(registry.len(), 42);
    assert_eq!(registrations.len(), 126);
    for platform in ["macos", "linux", "windows"] {
        let registered: BTreeSet<_> = registrations
            .iter()
            .filter_map(|(test, os, key)| {
                if *os != platform {
                    return None;
                }
                assert_eq!(*test, format!("acp_bound_{platform}_{}", key.replace('-', "_")));
                assert!(fixture_path(os, key).ends_with(Path::new(os).join(format!("{key}.json"))));
                Some(*key)
            })
            .collect();
        assert_eq!(registered, registry.keys().map(String::as_str).collect());
    }
    let stage = tempfile::tempdir().unwrap();
    for key in ["mimo-code", "junie"] {
        let (home, workspace) = fixture_layout(stage.path(), "macos", key);
        assert_eq!(home.parent(), Some(stage.path()));
        assert_eq!(workspace.parent(), Some(stage.path()));
        assert_ne!(home, workspace);
        let mut command = tokio::process::Command::new("unused");
        isolated_env(&mut command, &home, &workspace);
        let command = command.as_std();
        assert_eq!(command.get_current_dir(), Some(workspace.as_path()));
        for (name, expected) in [
            ("HOME", home.clone()),
            ("VIBEWINDOW_TEST_ROOT", home.clone()),
            ("TMPDIR", home.join("t")),
            ("VIBEWINDOW_CONFIG_DIR", home.join("config")),
        ] {
            let actual = command.get_envs().find_map(|(key, value)| (key == name).then_some(value));
            assert_eq!(actual.flatten(), Some(expected.as_os_str()));
        }
    }
    let card = serde_json::json!({"platform":"macos","key":"employee-acp","hosts":{
        "aarch64-apple-darwin": {"scenario":{"kind":"employee"},"runtime":{
            "discovery":"employee","entry":"bin/shiju","version":"1.0.0","sha256":"a".repeat(64)
        }}
    }});
    let bytes = serde_json::to_vec(&card).unwrap();
    assert!(parse_card(&bytes, "macos", "employee-acp").is_ok());
    assert!(parse_card(&bytes, "linux", "employee-acp").is_err());
    assert!(parse_card(&bytes, "macos", "codex").is_err());
    let macos_employee =
        include_bytes!("../fixtures/acp-model-connections/macos/employee-acp.json");
    let card = parse_card(macos_employee, "macos", "employee-acp").unwrap();
    assert_eq!(
        card.hosts.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64-apple-darwin", "x86_64-apple-darwin"]
    );
    let linux_employee = include_bytes!("../fixtures/acp-model-connections/linux/employee-acp.json");
    let card = parse_card(linux_employee, "linux", "employee-acp").unwrap();
    assert_eq!(
        card.hosts.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"]
    );
    let windows_employee =
        include_bytes!("../fixtures/acp-model-connections/windows/employee-acp.json");
    let card = parse_card(windows_employee, "windows", "employee-acp").unwrap();
    assert_eq!(
        card.hosts.keys().map(String::as_str).collect::<Vec<_>>(),
        ["aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc"]
    );
    for host in card.hosts.values() {
        let runtime = host.runtime.as_ref().unwrap();
        assert_eq!(runtime.entry.as_path(), Path::new("bin/shiju.exe"));
        assert!(runtime.version.is_empty() && runtime.sha256.is_empty());
    }
    assert!(!reviewed_metadata("0.8.10", ""));
    assert!(!relative(Path::new("../runtime")));
    suite::assert_receipt_contract();
    let macos_vibe = include_bytes!("../fixtures/acp-model-connections/macos/vibe.json");
    let card = parse_card(macos_vibe, "macos", "vibe").unwrap();
    assert!(card.hosts["aarch64-apple-darwin"].runtime.is_some());
    assert!(card.hosts["x86_64-apple-darwin"].runtime.is_none());
    let mut invalid: serde_json::Value = serde_json::from_slice(macos_vibe).unwrap();
    invalid["hosts"]["x86_64-apple-darwin"]["scenario"]["cases"][0]["expected"]["phase"] =
        "chat".into();
    assert!(parse_card(&serde_json::to_vec(&invalid).unwrap(), "macos", "vibe").is_err());
}
