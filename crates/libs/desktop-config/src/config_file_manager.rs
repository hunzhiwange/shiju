#[derive(Clone, Copy, PartialEq, Eq)]
enum FileManagerAction {
    Reveal,
    OpenDirectory,
}

pub async fn reveal_gateway_path_locally(
    endpoint: &gateway_endpoint::GatewayEndpoint,
    path: &str,
) -> Result<(), String> {
    show_gateway_path_locally(endpoint, path, FileManagerAction::Reveal).await
}

pub async fn open_gateway_directory_locally(
    endpoint: &gateway_endpoint::GatewayEndpoint,
    path: &str,
) -> Result<(), String> {
    show_gateway_path_locally(endpoint, path, FileManagerAction::OpenDirectory).await
}

async fn show_gateway_path_locally(
    endpoint: &gateway_endpoint::GatewayEndpoint,
    path: &str,
    action: FileManagerAction,
) -> Result<(), String> {
    if !endpoint.is_loopback() {
        return Err("远端路径不能在本机文件管理器中打开".into());
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (path, action);
        Err("浏览器不支持打开本机文件管理器".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = if path.starts_with("file:") {
            let url = url::Url::parse(path).map_err(|_| "无效的文件 URL".to_string())?;
            if url.host_str().is_some_and(|host| host != "localhost")
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err("只支持本机文件 URL".into());
            }
            url.to_file_path().map_err(|_| "无效的本机文件路径".to_string())?
        } else {
            std::path::PathBuf::from(path)
        };
        if !path.is_absolute()
            || path.to_string_lossy().starts_with("//")
            || path.to_string_lossy().starts_with("\\\\")
            || path.to_string_lossy().chars().any(char::is_control)
        {
            return Err("只支持本机绝对路径".into());
        }
        show_local_path(path, action).await
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn reveal_local_path(path: std::path::PathBuf) -> Result<(), String> {
    show_local_path(path, FileManagerAction::Reveal).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn show_local_path(
    path: std::path::PathBuf,
    action: FileManagerAction,
) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("只支持本机绝对路径".into());
    }
    tokio::task::spawn_blocking(move || {
        let is_directory = path
            .metadata()
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => "文件或目录不存在".to_owned(),
                _ => error.to_string(),
            })?
            .is_dir();
        if action == FileManagerAction::OpenDirectory && !is_directory {
            return Err(std::io::Error::from(std::io::ErrorKind::NotADirectory).to_string());
        }
        #[cfg(windows)]
        {
            let mut command = std::process::Command::new("explorer.exe");
            if action == FileManagerAction::Reveal {
                command.arg("/select,");
            }
            command
                .arg(&path)
                .spawn()
                .map(|_| ())
                .map_err(|error| error.to_string())
        }
        #[cfg(not(windows))]
        {
            #[cfg(target_os = "macos")]
            let status = {
                let mut command = std::process::Command::new("/usr/bin/open");
                match action {
                    FileManagerAction::Reveal => command.arg("-R"),
                    FileManagerAction::OpenDirectory => command.args(["-b", "com.apple.finder"]),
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
