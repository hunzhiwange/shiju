use axum::{
    Json,
    extract::ConnectInfo,
    http::{HeaderMap, StatusCode, header},
};
use gateway_desktop_settings::FileManagerAction;
use gateway_types::ApiError;
use std::net::SocketAddr;

#[derive(serde::Deserialize)]
pub(super) struct OpenRequest {
    action: FileManagerAction,
    path: String,
}

pub(super) async fn open_post(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<OpenRequest>,
) -> Result<Json<()>, ApiError> {
    if !peer.ip().is_loopback()
        || headers.contains_key(header::ORIGIN)
        || headers
            .keys()
            .any(|name| name.as_str() == "forwarded" || name.as_str().starts_with("x-forwarded-"))
    {
        return Err(ApiError {
            status: StatusCode::FORBIDDEN,
            message: "仅支持本机直连网关".into(),
        });
    }
    show_path(request.path, request.action).await.map_err(ApiError::bad_request)?;
    Ok(Json(()))
}

async fn show_path(raw: String, action: FileManagerAction) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let path = if raw.starts_with("file:") {
            let url = url::Url::parse(&raw).map_err(|error| error.to_string())?;
            if url.host_str().is_some_and(|host| host != "localhost")
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err("只支持本机文件 URL".into());
            }
            url.to_file_path().map_err(|_| "无效的本机文件路径".to_string())?
        } else {
            std::path::PathBuf::from(raw)
        };
        if !path.to_str().is_some_and(super::desktop::is_absolute_local_path) {
            return Err("只支持本机绝对路径".into());
        }
        let (path, action) = if action == FileManagerAction::OpenHomeDirectory {
            (
                home_subdirectory(&path).map_err(|error| error.to_string())?,
                FileManagerAction::OpenDirectory,
            )
        } else {
            (path, action)
        };
        let metadata = path.metadata().map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "文件或目录不存在".to_owned(),
            _ => error.to_string(),
        })?;
        if matches!(action, FileManagerAction::OpenFile | FileManagerAction::OpenTextFile) {
            if !metadata.is_file() {
                return Err("expected a regular file".into());
            }
            return if action == FileManagerAction::OpenTextFile {
                open_text_file(&path)
            } else {
                super::desktop::os_default_open(path.to_str().ok_or("无效的本机文件路径")?)
            };
        }
        if action == FileManagerAction::OpenTerminal {
            if !metadata.is_dir() {
                return Err("终端工作目录必须是目录".into());
            }
            #[cfg(target_os = "macos")]
            {
                let status = std::process::Command::new("/usr/bin/open")
                    .args(["-a", "Terminal"])
                    .arg(path)
                    .status()
                    .map_err(|error| error.to_string())?;
                return if status.success() { Ok(()) } else { Err(status.to_string()) };
            }
            #[cfg(not(target_os = "macos"))]
            return Err("当前平台不支持打开本机终端".into());
        }
        let is_directory = metadata.is_dir();
        if action == FileManagerAction::OpenDirectory && !is_directory {
            return Err(std::io::Error::from(std::io::ErrorKind::NotADirectory).to_string());
        }
        #[cfg(windows)]
        {
            let mut command = std::process::Command::new("explorer.exe");
            if action == FileManagerAction::Reveal {
                command.arg("/select,");
            }
            command.arg(&path).spawn().map(|_| ()).map_err(|error| error.to_string())
        }
        #[cfg(not(windows))]
        {
            #[cfg(target_os = "macos")]
            let status = {
                let mut command = std::process::Command::new("/usr/bin/open");
                match action {
                    FileManagerAction::Reveal => command.arg("-R"),
                    FileManagerAction::OpenDirectory => command.args(["-b", "com.apple.finder"]),
                    _ => unreachable!(),
                };
                command.arg(&path).status()
            };
            #[cfg(target_os = "linux")]
            if action == FileManagerAction::Reveal && !is_directory && reveal_linux_file(&path) {
                return Ok(());
            }
            #[cfg(not(target_os = "macos"))]
            let status = std::process::Command::new("xdg-open")
                .arg(if is_directory { path.as_path() } else { path.parent().unwrap_or(&path) })
                .status();
            let status = status.map_err(|error| error.to_string())?;
            if !status.success() {
                return Err(format!("文件管理器打开失败：{status}"));
            }
            Ok(())
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(not(target_arch = "wasm32"))]
fn open_text_file(path: &std::path::Path) -> Result<(), String> {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let result = Command::new("/usr/bin/open").arg("-t").arg(path).status();
    #[cfg(windows)]
    return Command::new("notepad.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string());
    #[cfg(not(any(target_os = "macos", windows)))]
    let result = {
        let editor = Command::new("xdg-mime")
            .args(["query", "default", "text/plain"])
            .output()
            .map_err(|error| error.to_string())?;
        let editor = String::from_utf8_lossy(&editor.stdout);
        if editor.trim().is_empty() {
            return Err("no default text editor".into());
        }
        let uri = url::Url::from_file_path(path).map_err(|_| "invalid file path".to_owned())?;
        Command::new("gtk-launch").arg("--").arg(editor.trim()).arg(uri.as_str()).status()
    };
    #[cfg(not(windows))]
    {
        let status = result.map_err(|error| error.to_string())?;
        if status.success() { Ok(()) } else { Err(status.to_string()) }
    }
}

#[cfg(target_os = "linux")]
fn reveal_linux_file(path: &std::path::Path) -> bool {
    let Ok(uri) = url::Url::from_file_path(path) else {
        return false;
    };
    // dbus-send separates array elements with commas.
    std::process::Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--reply-timeout=3000",
            "--dest=org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("array:string:{}", uri.as_str().replace(',', "%2C")))
        .arg("string:")
        .output()
        .is_ok_and(|output| output.status.success())
}

fn home_subdirectory(path: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    use std::io::{Error, ErrorKind};
    let dirs = directories::BaseDirs::new().ok_or(ErrorKind::NotFound)?;
    let home = dirs.home_dir();
    let invalid_path = || Error::from(ErrorKind::PermissionDenied);
    let relative = path.strip_prefix(home).map_err(|_| invalid_path())?;
    if relative.as_os_str().is_empty()
        || !relative.components().all(|part| matches!(part, std::path::Component::Normal(_)))
    {
        return Err(invalid_path());
    }
    let actual = path.canonicalize()?;
    if actual != home.canonicalize()?.join(relative) || !actual.is_dir() {
        return Err(invalid_path());
    }
    Ok(actual)
}

#[cfg(test)]
#[path = "file_manager_tests.rs"]
mod tests;
