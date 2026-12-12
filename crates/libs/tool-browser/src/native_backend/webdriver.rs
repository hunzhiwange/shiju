use fantoccini::key::Key;
use std::net::ToSocketAddrs;

pub fn webdriver_endpoint_reachable(webdriver_url: &str, timeout: std::time::Duration) -> bool {
    let parsed = match reqwest::Url::parse(webdriver_url) {
        Ok(url) => url,
        Err(_) => return false,
    };

    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return false;
    }

    let host = match parsed.host_str() {
        Some(h) if !h.is_empty() => h,
        _ => return false,
    };

    let port = parsed.port_or_known_default().unwrap_or(4444);

    let mut addrs = match (host, port).to_socket_addrs() {
        Ok(iter) => iter,
        Err(_) => return false,
    };

    let addr = match addrs.next() {
        Some(a) => a,
        None => return false,
    };

    std::net::TcpStream::connect_timeout(&addr, timeout).is_ok()
}

pub fn selector_for_find(by: &str, value: &str) -> String {
    let escaped = css_attr_escape(value);
    match by {
        "role" => format!(r#"[role=\"{escaped}\"]"#),
        "label" => format!("label={value}"),
        "placeholder" => format!(r#"[placeholder=\"{escaped}\"]"#),
        "testid" => format!(r#"[data-testid=\"{escaped}\"]"#),
        _ => format!("text={value}"),
    }
}

#[cfg(test)]
pub enum SelectorKind {
    Css(String),
    XPath(String),
}

#[cfg(test)]
pub fn parse_selector(selector: &str) -> SelectorKind {
    let trimmed = selector.trim();

    if let Some(text_query) = trimmed.strip_prefix("text=") {
        return SelectorKind::XPath(xpath_contains_text(text_query));
    }

    if let Some(label_query) = trimmed.strip_prefix("label=") {
        let literal = xpath_literal(label_query);
        return SelectorKind::XPath(format!(
            "(//label[contains(normalize-space(.), {literal})]/following::*[self::input or self::textarea or self::select][1] | //*[@aria-label and contains(normalize-space(@aria-label), {literal})] | //label[contains(normalize-space(.), {literal})])"
        ));
    }

    if trimmed.starts_with('@') {
        let escaped = css_attr_escape(trimmed);
        return SelectorKind::Css(format!(r#"[data-zc-ref=\"{escaped}\"]"#));
    }

    SelectorKind::Css(trimmed.to_string())
}

pub fn css_attr_escape(input: &str) -> String {
    input.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
}

pub fn xpath_contains_text(text: &str) -> String {
    format!("//*[contains(normalize-space(.), {})]", xpath_literal(text))
}

pub fn xpath_literal(input: &str) -> String {
    if !input.contains('"') {
        return format!("\"{input}\"");
    }

    if !input.contains('\'') {
        return format!("'{input}'");
    }

    let segments: Vec<&str> = input.split('"').collect();
    let mut parts: Vec<String> = Vec::new();

    for (index, part) in segments.iter().enumerate() {
        if !part.is_empty() {
            parts.push(format!("\"{part}\""));
        }
        if index + 1 < segments.len() {
            parts.push("'\"'".to_string());
        }
    }

    if parts.is_empty() { "\"\"".to_string() } else { format!("concat({})", parts.join(",")) }
}

pub fn webdriver_key(key: &str) -> String {
    match key.trim().to_ascii_lowercase().as_str() {
        "enter" => Key::Enter.to_string(),
        "return" => Key::Return.to_string(),
        "tab" => Key::Tab.to_string(),
        "escape" | "esc" => Key::Escape.to_string(),
        "backspace" => Key::Backspace.to_string(),
        "delete" => Key::Delete.to_string(),
        "space" => Key::Space.to_string(),
        "arrowup" | "up" => Key::Up.to_string(),
        "arrowdown" | "down" => Key::Down.to_string(),
        "arrowleft" | "left" => Key::Left.to_string(),
        "arrowright" | "right" => Key::Right.to_string(),
        "home" => Key::Home.to_string(),
        "end" => Key::End.to_string(),
        "pageup" => Key::PageUp.to_string(),
        "pagedown" => Key::PageDown.to_string(),
        other => other.to_string(),
    }
}
#[cfg(test)]
#[path = "webdriver_tests.rs"]
mod webdriver_tests;
