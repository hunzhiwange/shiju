//! Exact plugin mentions do not authorize their display names.
use regex::Regex;
use std::{collections::BTreeSet, sync::OnceLock};

/// 从原始用户文本提取精确 @ 插件链接，同时移除链接展示名的隐式授权影响。
/// $ 插件链接不是 @ 插件选择；查询参数仅用于宿主定向，不属于身份。
pub fn reference_text(text: &str) -> (String, BTreeSet<String>) {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = LINK.get_or_init(|| {
        Regex::new(r"\[([@$])([A-Za-z0-9_:-]+)\]\s*\(([^)]*)\)")
            .expect("static plugin mention expression")
    });
    let mut ids = BTreeSet::new();
    let plain = link.replace_all(text, |captures: &regex::Captures<'_>| {
        let path = captures[3].trim();
        let Some(id) = path.strip_prefix("plugin://") else {
            return captures[0].to_string();
        };
        let id = id.split('?').next().unwrap_or_default();
        if &captures[1] == "@" && !id.is_empty() && !is_common_env_var(&captures[2]) {
            ids.insert(id.to_owned());
        }
        " ".to_owned()
    });
    (plain.into_owned(), ids)
}

/// Extract the explicit names and exact file locators supplied by the current user.
pub fn skill_mentions(text: &str) -> (BTreeSet<String>, BTreeSet<String>) {
    static MENTION: OnceLock<Regex> = OnceLock::new();
    let mention = MENTION.get_or_init(|| {
        Regex::new(r"\[\$([A-Za-z0-9_:@-]+)\]\s*\(([^)]*)\)|\$([A-Za-z0-9_:@-]+)")
            .expect("static skill mention expression")
    });
    let mut names = BTreeSet::new();
    let mut paths = BTreeSet::new();
    for capture in mention.captures_iter(text) {
        let start = capture.get(0).expect("complete match").start();
        if text[..start].ends_with('\\') {
            continue;
        }
        if let Some(path) = capture.get(2) {
            let path = path.as_str().trim();
            if let Some(path) = path.strip_prefix("skill://").or_else(|| path.strip_prefix("file://")) {
                paths.insert(path.to_owned());
            } else if std::path::Path::new(path).is_absolute() {
                paths.insert(path.to_owned());
            }
        } else if let Some(name) = capture.get(3).filter(|name| !is_common_env_var(name.as_str())) {
            names.insert(name.as_str().to_ascii_lowercase());
        }
    }
    (names, paths)
}

fn is_common_env_var(name: &str) -> bool {
    matches!(
        name.to_ascii_uppercase().as_str(),
        "PATH" | "HOME" | "USER" | "SHELL" | "PWD" | "TMPDIR" | "TEMP" | "TMP" | "LANG" | "TERM"
            | "XDG_CONFIG_HOME"
    )
}
