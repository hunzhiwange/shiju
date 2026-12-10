//! Shared menu label keys for the client's native file manager.

pub fn open_directory_label() -> Option<&'static str> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    Some(if cfg!(target_os = "macos") {
        "在 Finder 中打开"
    } else if cfg!(target_os = "windows") {
        "在资源管理器中打开"
    } else {
        "在文件管理器中打开"
    })
}

pub fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "在 Finder 中显示"
    } else if cfg!(target_os = "windows") {
        "在资源管理器中显示"
    } else {
        "在文件夹中显示"
    }
}
