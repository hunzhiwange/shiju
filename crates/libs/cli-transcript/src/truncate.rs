//! CLI 输出的 Unicode 字符截断。

/// 按字符而非字节截断，超限时追加 `…`（不计入 `max_chars`）。
/// 上限为零时返回空字符串。
pub(crate) fn truncate_chars_cli(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }

    let mut out = String::new();

    for (idx, ch) in s.chars().enumerate() {
        if idx >= max_chars {
            out.push('…');
            return out;
        }
        out.push(ch);
    }

    out
}
