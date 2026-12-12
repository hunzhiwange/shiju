#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub name: String,
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
    pub super_key: bool,
    pub leader: bool,
}

pub fn matches(a: Option<&Info>, b: &Info) -> bool {
    a.is_some_and(|a| a == b)
}

pub fn to_string(info: Option<&Info>) -> String {
    let Some(info) = info else { return String::new() };
    let mut parts: Vec<&str> = Vec::new();
    if info.ctrl {
        parts.push("ctrl");
    }
    if info.meta {
        parts.push("alt");
    }
    if info.super_key {
        parts.push("super");
    }
    if info.shift {
        parts.push("shift");
    }
    if !info.name.is_empty() {
        if info.name == "delete" {
            parts.push("del");
        } else {
            parts.push(info.name.as_str());
        }
    }

    let mut result = parts.join("+");
    if info.leader {
        result =
            if result.is_empty() { "<leader>".to_string() } else { format!("<leader> {}", result) };
    }
    result
}

pub fn parse(key: &str) -> Vec<Info> {
    if key == "none" {
        return Vec::new();
    }
    key.split(',')
        .map(|combo| {
            let normalized = combo.replace("<leader>", "leader+");
            let parts = normalized.to_lowercase();
            let parts = parts.split('+');
            let mut info = Info {
                ctrl: false,
                meta: false,
                shift: false,
                super_key: false,
                leader: false,
                name: String::new(),
            };
            for part in parts {
                match part {
                    "ctrl" => info.ctrl = true,
                    "alt" | "meta" | "option" => info.meta = true,
                    "super" => info.super_key = true,
                    "shift" => info.shift = true,
                    "leader" => info.leader = true,
                    "esc" => info.name = "escape".to_string(),
                    other => info.name = other.to_string(),
                }
            }
            info
        })
        .collect()
}
