//! 验证内置 OpenCode 的平台启动合约。

#[cfg(not(windows))]
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// 临时修改环境变量并在 drop 时恢复，避免测试污染同进程中的后续用例。
#[cfg(not(windows))]
struct EnvGuard {
    key: &'static str,
    original: Option<std::ffi::OsString>,
}

#[cfg(not(windows))]
impl EnvGuard {
    /// 设置指定环境变量并记录原值。
    fn set_os(key: &'static str, value: &std::ffi::OsStr) -> Self {
        let original = std::env::var_os(key);
        unsafe { std::env::set_var(key, value) };
        Self { key, original }
    }
}

#[cfg(not(windows))]
impl Drop for EnvGuard {
    /// 恢复环境变量到测试进入前的状态。
    fn drop(&mut self) {
        match &self.original {
            Some(value) => unsafe { std::env::set_var(self.key, value) },
            None => unsafe { std::env::remove_var(self.key) },
        }
    }
}

/// 生成唯一临时目录，用于放置测试专用的 opencode 可执行文件。
#[cfg(not(windows))]
fn unique_temp_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time should be after unix epoch")
        .as_nanos();
    std::env::temp_dir().join(format!("vw-acp-opencode-{nanos}-{}", std::process::id()))
}

/// 写入一个可执行文件；Unix 上额外设置执行位以匹配真实二进制发现条件。
#[cfg(not(windows))]
fn write_file(path: &Path, contents: &str) {
    fs::create_dir_all(path.parent().expect("temp file parent should exist"))
        .expect("temp file parent should be created");
    fs::write(path, contents).expect("temp file should be written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        // 环境变量可能指向真实可执行文件，测试文件也需要执行位才能覆盖该路径。
        let mut perms = fs::metadata(path).expect("temp file metadata should exist").permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).expect("temp file permissions should be updated");
    }
}

/// 验证 `OPENCODE_BIN` 指向的路径会成为内置 opencode agent 的命令。
#[cfg(not(windows))]
#[test]
fn built_in_opencode_prefers_configured_binary_env() {
    let temp_dir = unique_temp_dir();
    let opencode_path = temp_dir.join("opencode");
    write_file(&opencode_path, "#!/bin/sh\nexit 0\n");

    let _config_guard = EnvGuard::set_os("VIBEWINDOW_CONFIG_DIR", temp_dir.as_os_str());
    let _opencode_bin_guard = EnvGuard::set_os("OPENCODE_BIN", opencode_path.as_os_str());

    let specs = vw_acp::built_in_agent_specs();
    let spec = specs.get("opencode").expect("opencode spec should exist");

    assert_eq!(spec.command, opencode_path.to_string_lossy().to_string());
    assert_eq!(spec.args, vec!["acp".to_string()]);

    let _ = fs::remove_dir_all(temp_dir);
}

#[cfg(windows)]
#[test]
fn windows_opencode_install_identity_does_not_open_model_sources() {
    use acp_agent_registry::{
        verify_windows_acp_installation, verify_windows_acp_launch, windows_acp_model_sources,
    };

    let directory = tempfile::tempdir().unwrap();
    let executable = directory.path().join("opencode.exe");
    std::fs::write(&executable, b"unreviewed npm launcher").unwrap();
    let executable = executable.to_str().unwrap();
    let args = ["acp", "--hostname", "127.0.0.1", "--port", "0", "--no-mdns"].map(str::to_owned);
    assert_eq!(windows_acp_model_sources("opencode"), (false, false));
    assert!(verify_windows_acp_installation("opencode", executable, &args).is_err());
    for session_model in [false, true] {
        let error = verify_windows_acp_launch("opencode", executable, &args, session_model)
            .unwrap_err();
        assert_eq!(error, "Windows ACP has no reviewed launch for the selected model source");
    }
    assert!(vw_acp::AcpClient::ensure_desktop_native_access("opencode", false).is_err());
}
