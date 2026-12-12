use iced::Color;
use unicode_width::UnicodeWidthChar;

pub fn project_badge_label(title: &str) -> String {
    let mut first_non_ws = None;

    for ch in title.chars() {
        if ch.is_whitespace() {
            continue;
        }

        if first_non_ws.is_none() {
            first_non_ws = Some(ch);
        }

        if ch.is_alphanumeric() {
            return if ch.is_ascii_alphabetic() {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            };
        }
    }

    first_non_ws
        .map(|ch| {
            if ch.is_ascii_alphabetic() {
                ch.to_ascii_uppercase().to_string()
            } else {
                ch.to_string()
            }
        })
        .unwrap_or_else(|| "?".to_string())
}
pub fn stable_hash32(s: &str) -> u32 {
    let mut hash: u32 = 2166136261;

    for b in s.as_bytes() {
        hash ^= *b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    hash
}

pub fn project_accent_color(seed: &str) -> Color {
    let palette = [
        Color::from_rgb8(0x8A, 0x3F, 0xFF),
        Color::from_rgb8(0xFF, 0x4D, 0x7D),
        Color::from_rgb8(0x00, 0xA3, 0xFF),
        Color::from_rgb8(0xF2, 0xA9, 0x00),
        Color::from_rgb8(0x2E, 0xB8, 0x72),
        Color::from_rgb8(0xFF, 0x7A, 0x00),
        Color::from_rgb8(0x00, 0xC2, 0xB8),
        Color::from_rgb8(0xEF, 0x44, 0x44),
        Color::from_rgb8(0x3B, 0x82, 0xF6),
        Color::from_rgb8(0xA8, 0x55, 0xF7),
    ];

    let idx = (stable_hash32(seed) as usize) % palette.len();
    palette[idx]
}

pub fn contrast_text_color(bg: Color) -> Color {
    let lum = 0.2126 * bg.r + 0.7152 * bg.g + 0.0722 * bg.b;

    if lum > 0.62 { Color::from_rgb8(18, 18, 18) } else { Color::WHITE }
}

pub fn lighten_color(color: Color) -> Color {
    Color::from_rgb((color.r + 3.0) / 4.0, (color.g + 3.0) / 4.0, (color.b + 3.0) / 4.0)
}

pub fn truncate_display_width(s: &str, max_width: usize) -> String {
    let total_width: usize = s.chars().map(|ch| ch.width().unwrap_or(0)).sum();

    if total_width <= max_width {
        return s.to_string();
    }

    if max_width == 0 {
        return String::new();
    }
    if max_width == 1 {
        return "…".to_string();
    }

    let mut out = String::new();
    let mut used = 0usize;

    let keep_width = max_width - 1;

    for ch in s.chars() {
        let w = ch.width().unwrap_or(0);

        if used + w > keep_width {
            break;
        }

        out.push(ch);
        used += w;
    }

    out.push('…');
    out
}

#[allow(dead_code)]
pub fn workspace_path_for_tooltip(workspace_dir: &str, project_root: &str) -> String {
    let workspace_path = std::path::Path::new(workspace_dir);
    let project_root_path = std::path::Path::new(project_root);

    if let Ok(relative) = workspace_path.strip_prefix(project_root_path) {
        if relative.as_os_str().is_empty() {
            return ".".to_string();
        }
        return relative.to_string_lossy().to_string();
    }

    workspace_dir.to_string()
}

pub fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);

    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

#[cfg(test)]
#[path = "utils_tests.rs"]
mod utils_tests;
