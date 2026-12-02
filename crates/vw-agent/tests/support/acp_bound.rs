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

#[cfg(all(any(unix, windows), feature = "employee-acp-test-support", debug_assertions))]
#[path = "employee_acp_roundtrip.rs"]
mod employee_fixture;

const CHILD_CASE: &str = "SHIJU_ACP_BOUND_CHILD_CASE";
const RUNTIME_ROOT: &str = "SHIJU_ACP_BOUND_RUNTIME_ROOT";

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
    runtime: Runtime,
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
    version: String,
    entry: PathBuf,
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

fn parse_card(bytes: &[u8], platform: &str, key: &str) -> Result<Card, &'static str> {
    let card: Card = serde_json::from_slice(bytes).map_err(|_| "invalid card schema")?;
    if card.platform != platform || card.key != key || card.hosts.is_empty() {
        return Err("card platform, key or host mismatch");
    }
    for (host, spec) in &card.hosts {
        if host_platform(host) != Some(platform) {
            return Err("host belongs to a different platform");
        }
        let runtime = &spec.runtime;
        if !relative(&runtime.entry)
            || !(runtime.entry.starts_with("bin")
                || runtime.entry.starts_with("config/acp-runtime"))
            || runtime.version.is_empty()
            || !runtime
                .version
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b".+_-".contains(&byte))
            || runtime.sha256.len() != 64
            || !runtime.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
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

fn isolated_env(command: &mut tokio::process::Command, home: &Path) {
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
        .env("TMPDIR", home)
        .env("TEMP", home)
        .env("TMP", home)
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env("VIBEWINDOW_TEST_ROOT", home)
        .env("VIBEWINDOW_CONFIG_DIR", home.join("config"))
        .env("VIBEWINDOW_DISABLE_MODELS_FETCH", "1")
        .env("VIBEWINDOW_MODELS_PATH", home.join("models.json"))
        .current_dir(home)
        .kill_on_drop(true);
}

pub async fn run(test: &str, platform: &str, key: &str) {
    let path = fixture_path(platform, key);
    let bytes =
        fs::read(&path).unwrap_or_else(|error| panic!("card fixture {}: {error}", path.display()));
    let card = parse_card(&bytes, platform, key).expect("ACP connection fixture");
    let native = native_host().expect("a native release target is required");
    assert_eq!(host_platform(&native), Some(platform), "run this fixture on its native platform");
    let host =
        card.hosts.get(&native).expect("card has no reviewed runtime for this native target");
    if let Some(index) = std::env::var_os(CHILD_CASE) {
        let stage = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(
            std::env::var_os("VIBEWINDOW_TEST_ROOT").map(PathBuf::from).as_ref(),
            Some(&stage),
            "child must run in its isolated root"
        );
        println!("\nacp-bound-stage process");
        let entry = verified_entry(&stage, key, &host.runtime);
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
                    let submissions = employee_fixture::run(&entry).await;
                    assert!(submissions > 0, "employee upstream did not receive a turn");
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
        println!(
            "acp-bound-runtime host={native} key={key} reviewed_version={} sha256={}",
            host.runtime.version, host.runtime.sha256
        );
        return;
    }
    let source = PathBuf::from(std::env::var_os(RUNTIME_ROOT).expect(
        "set SHIJU_ACP_BOUND_RUNTIME_ROOT to a dedicated, credential-free installation tree",
    ))
    .canonicalize()
    .expect("ACP runtime staging tree missing");
    let case_count = match &host.scenario {
        Scenario::Bound { cases } => cases.len(),
        Scenario::Employee => 1,
    };
    let mut receipts = Vec::new();
    for index in 0..case_count {
        let directory = tempfile::tempdir().unwrap();
        let home = directory.path().canonicalize().unwrap();
        // Copy executable material only. Never inherit the caller's config or accounts.
        for part in ["bin", "config/acp-runtime"] {
            let from = source.join(part);
            if from.exists() {
                let from = from.canonicalize().unwrap();
                assert!(from.starts_with(&source), "runtime staging directory escaped");
                copy_runtime(&from, &home.join(part)).expect("copy isolated ACP installation");
            }
        }
        fs::write(home.join("models.json"), "{}").unwrap();
        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        command
            .env_clear()
            .args([test, "--ignored", "--exact", "--nocapture"])
            .env(CHILD_CASE, OsString::from(index.to_string()));
        isolated_env(&mut command, &home);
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
    let card = serde_json::json!({"platform":"macos","key":"employee-acp","hosts":{
        "aarch64-apple-darwin": {"scenario":{"kind":"employee"},"runtime":{
            "discovery":"employee","entry":"bin/shiju","version":"1.0.0","sha256":"a".repeat(64)
        }}
    }});
    let bytes = serde_json::to_vec(&card).unwrap();
    assert!(parse_card(&bytes, "macos", "employee-acp").is_ok());
    assert!(parse_card(&bytes, "linux", "employee-acp").is_err());
    assert!(parse_card(&bytes, "macos", "codex").is_err());
    assert!(!relative(Path::new("../runtime")));
    suite::assert_receipt_contract();
}
