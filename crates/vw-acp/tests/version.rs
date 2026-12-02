//! 验证 vwacp 版本解析的优先级与缺省行为。
//!
//! 普通查询支持 npm 版本元数据，制品查询使用编译时版本。

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use vw_acp::{ResolveAcpxVersionParams, UNKNOWN_VERSION, resolve_vwacp_version};

static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

#[test]
fn acp_version_and_build_version_report_the_compiled_version_by_default() {
    let workspace = tempfile::tempdir().unwrap();
    for flag in ["--version", "-V", "--build-version"] {
        let output = Command::new(env!("CARGO_BIN_EXE_acp"))
            .current_dir(workspace.path())
            .env_remove("npm_package_name")
            .env_remove("npm_package_version")
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success(), "{flag}");
        assert_eq!(
            std::str::from_utf8(&output.stdout).unwrap().trim_end(),
            concat!("vw-acp ", env!("CARGO_PKG_VERSION")),
            "{flag}",
        );
        assert!(output.stderr.is_empty(), "{flag}");
    }
}

#[test]
fn acp_build_version_ignores_npm_package_metadata() {
    let workspace = tempfile::tempdir().unwrap();
    for (flag, expected) in [
        ("--version", "vw-acp 42.0.0"),
        ("--build-version", concat!("vw-acp ", env!("CARGO_PKG_VERSION"))),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_acp"))
            .current_dir(workspace.path())
            .env("npm_package_name", "vwacp")
            .env("npm_package_version", "42.0.0")
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success(), "{flag}");
        assert_eq!(std::str::from_utf8(&output.stdout).unwrap().trim_end(), expected);
        assert!(output.stderr.is_empty(), "{flag}");
    }
}

/// 生成版本解析测试使用的临时目录。
///
/// 返回值用于创建隔离的 package.json，调用方负责清理目录。
fn unique_temp_dir() -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let pid = std::process::id();
    let counter = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("vw-acp-version-{pid}-{nanos}-{counter}"))
}

#[test]
fn resolve_vwacp_version_prefers_matching_env_version() {
    let mut env = HashMap::new();
    env.insert("npm_package_name".to_string(), "vwacp".to_string());
    env.insert("npm_package_version".to_string(), "1.2.3".to_string());

    let version = resolve_vwacp_version(Some(ResolveAcpxVersionParams {
        env: Some(&env),
        package_json_path: None,
    }));

    assert_eq!(version, "1.2.3");
}

#[test]
fn resolve_vwacp_version_reads_explicit_package_json_path() {
    let dir = unique_temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let package_json_path = dir.join("package.json");
    fs::write(&package_json_path, r#"{"name":"vwacp","version":" 2.3.4 "}"#).unwrap();

    let version = resolve_vwacp_version(Some(ResolveAcpxVersionParams {
        env: None,
        package_json_path: Some(&package_json_path),
    }));

    assert_eq!(version, "2.3.4");

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn resolve_vwacp_version_returns_unknown_for_missing_package_json() {
    let dir = unique_temp_dir();
    fs::create_dir_all(&dir).unwrap();
    let missing_path = dir.join("missing-package.json");

    let version = resolve_vwacp_version(Some(ResolveAcpxVersionParams {
        env: None,
        package_json_path: Some(&missing_path),
    }));

    assert_eq!(version, UNKNOWN_VERSION);

    let _ = fs::remove_dir_all(dir);
}
