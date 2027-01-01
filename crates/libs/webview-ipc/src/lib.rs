#[cfg(not(target_arch = "wasm32"))]
use webview_core::{events::{PageFindEvent, UserEvent}, navigation::is_safe_navigation_url};

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_page_find_content_message(message: &str) -> Option<PageFindEvent> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    match value["type"].as_str()? {
        "open_page_find" => Some(PageFindEvent::Open),
        "close_page_find" => Some(PageFindEvent::Close),
        "page_find_result" => {
            let number = |key: &str| u32::try_from(value[key].as_u64()?).ok();
            let current = number("current")?;
            let total = number("total")?;
            (current <= total).then_some(PageFindEvent::Result {
                revision: number("revision")?,
                current,
                total,
            })
        }
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_page_find_bar_message(message: &str) -> Option<PageFindEvent> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    match value["type"].as_str()? {
        "ready" => Some(PageFindEvent::BarReady),
        "query" => {
            let query = value["text"].as_str()?;
            (query.len() <= 2048).then(|| PageFindEvent::Query(query.to_owned()))
        }
        "next" => Some(PageFindEvent::Step(false)),
        "previous" => Some(PageFindEvent::Step(true)),
        "close" => Some(PageFindEvent::Close),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn navigation_event_line(url: &str) -> Option<String> {
    if !is_safe_navigation_url(url) {
        return None;
    }
    let encoded = serde_json::to_string(url).ok()?;
    Some(format!("navigation {encoded}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn title_event_line(title: &str) -> Option<String> {
    let title: String = title.trim().chars().filter(|ch| !ch.is_control()).take(512).collect();
    let encoded = serde_json::to_string(&title).ok()?;
    Some(format!("title {encoded}"))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_navigation_ipc_message(message: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(message).ok()?;
    if value.get("type").and_then(serde_json::Value::as_str) != Some("navigation") {
        return None;
    }
    let url = value.get("url").and_then(serde_json::Value::as_str)?;
    is_safe_navigation_url(url).then(|| url.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn parse_stdin_event(line: &str) -> Option<UserEvent> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    match parts.as_slice() {
        ["resize", w, h, ..] => Some(UserEvent::Resize(w.parse().ok()?, h.parse().ok()?)),
        ["move", x, y, ..] => Some(UserEvent::Move(x.parse().ok()?, y.parse().ok()?)),
        ["navigate", url] if is_safe_navigation_url(url) => {
            Some(UserEvent::OpenUrl((*url).to_string()))
        }
        ["locale", "zh-CN"] => {
            Some(UserEvent::SetLocale(config_ui::DesktopLocale::SimplifiedChinese))
        }
        ["locale", "zh-TW"] => {
            Some(UserEvent::SetLocale(config_ui::DesktopLocale::TraditionalChinese))
        }
        ["locale", "en"] => Some(UserEvent::SetLocale(config_ui::DesktopLocale::English)),
        ["back"] => Some(UserEvent::Back),
        ["forward"] => Some(UserEvent::Forward),
        ["reload"] => Some(UserEvent::Reload),
        ["open-external"] => Some(UserEvent::OpenCurrentExternal),
        ["find"] => Some(UserEvent::PageFind(PageFindEvent::OpenFromHost)),
        ["raise"] => Some(UserEvent::SetAlwaysOnTop(true)),
        ["lower"] => Some(UserEvent::SetAlwaysOnTop(false)),
        #[cfg(target_os = "macos")]
        ["browser-group", pids @ ..] => {
            let group = pids
                .iter()
                .map(|pid| pid.parse::<i32>().ok().filter(|pid| *pid > 0))
                .collect::<Option<Vec<_>>>()?;
            Some(UserEvent::SetBrowserGroup(group))
        }
        ["show"] => Some(UserEvent::Show),
        ["hide"] => Some(UserEvent::Hide),
        ["close"] => Some(UserEvent::Close),
        _ => None,
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod protocol_tests;
