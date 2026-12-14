use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home_dir_from_env() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .or_else(|| env::var_os("USERPROFILE").filter(|value| !value.is_empty()))
        .map(PathBuf::from)
}

pub fn check_writable_dir(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path)
        .map_err(|err| format!("无法为能力探测创建目录 {}: {err}", path.display()))?;

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let probe_name = format!(".vibewindow-capability-probe-{}-{nanos}", std::process::id());
    let probe_path = path.join(probe_name);

    fs::write(&probe_path, b"probe")
        .map_err(|err| format!("无法写入探测文件 {}: {err}", probe_path.display()))?;

    if let Err(err) = fs::remove_file(&probe_path) {
        return Err(format!("无法清理探测文件 {}: {err}", probe_path.display()));
    }

    Ok(())
}

pub fn check_loopback_bind() -> Result<(), String> {
    TcpListener::bind("127.0.0.1:0")
        .map(|listener| {
            drop(listener);
        })
        .map_err(|err| format!("回环地址绑定不可用: {err}"))
}
#[cfg(test)]
#[path = "test_capabilities_tests.rs"]
mod test_capabilities_tests;
