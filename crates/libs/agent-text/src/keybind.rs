//! 解析、比较并格式化键盘快捷键描述。
//! 模块保持键位字符串和结构化表示之间的转换集中，便于交互层复用。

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

/// 比较快捷键；未提供 a 时返回 false。
pub fn matches(a: Option<&Info>, b: &Info) -> bool {
    a.is_some_and(|a| a == b)
}

/// 格式化快捷键；None 返回空字符串，meta 显示为 alt。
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

/// 解析逗号分隔的快捷键组合；none 表示无快捷键。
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
