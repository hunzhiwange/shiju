pub fn is_valid_hex(hex: Option<&str>) -> bool {
    let Some(hex) = hex else { return false };

    let bytes = hex.as_bytes();

    if bytes.len() != 7 || bytes[0] != b'#' {
        return false;
    }

    bytes[1..].iter().all(|b| b.is_ascii_hexdigit())
}

pub fn hex_to_rgb(hex: &str) -> Option<(u8, u8, u8)> {
    if !is_valid_hex(Some(hex)) {
        return None;
    }

    let r = u8::from_str_radix(&hex[1..3], 16).ok()?;
    let g = u8::from_str_radix(&hex[3..5], 16).ok()?;
    let b = u8::from_str_radix(&hex[5..7], 16).ok()?;

    Some((r, g, b))
}

pub fn hex_to_ansi_bold(hex: Option<&str>) -> Option<String> {
    let hex = hex?;

    let (r, g, b) = hex_to_rgb(hex)?;

    Some(format!("\x1b[38;2;{};{};{}m\x1b[1m", r, g, b))
}
