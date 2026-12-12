pub const PREVIEW_MAX_BYTES: usize = 300_000;
const PREVIEW_MAX_LINE: usize = 512;
const PREVIEW_MAX_LINES: usize = 5000;

#[cfg(not(target_arch = "wasm32"))]
pub fn path_to_file_uri(path: &std::path::Path) -> String {
    let mut uri = String::from("file://");
    let path_str = path.to_string_lossy().replace(' ', "%20");
    uri.push_str(&path_str);
    uri
}

pub fn strip_ansi_and_controls(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());

    while i < bytes.len() {
        let b = bytes[i];

        if b == 0x1b {
            if i + 1 < bytes.len() {
                let next = bytes[i + 1];

                if next == b'[' {
                    i += 2;
                    while i < bytes.len() {
                        let c = bytes[i];
                        if (0x40..=0x7E).contains(&c) {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                } else if next == b']' {
                    i += 2;
                    loop {
                        if i >= bytes.len() {
                            break;
                        }
                        let c = bytes[i];
                        if c == 0x07 {
                            i += 1;
                            break;
                        }
                        if c == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                } else {
                    i += 2;
                    continue;
                }
            } else {
                i += 1;
                continue;
            }
        }

        if b < 0x20 && b != b'\n' && b != b'\t' {
            i += 1;
            continue;
        }

        if b == 0x7f {
            i += 1;
            continue;
        }

        out.push(b);
        i += 1;
    }

    String::from_utf8_lossy(&out).to_string()
}

pub fn wrap_long_lines(s: &str, max: usize) -> String {
    let mut out = String::with_capacity(s.len());
    let mut count = 0usize;

    for ch in s.chars() {
        if ch == '\n' {
            count = 0;
            out.push(ch);
            continue;
        }

        out.push(ch);
        count += 1;

        if count >= max {
            out.push('\n');
            count = 0;
        }
    }

    out
}

fn truncate_to_char_boundary(content: &str, max_bytes: usize) -> (&str, bool) {
    if content.len() <= max_bytes {
        return (content, false);
    }

    let mut end = max_bytes;
    while end > 0 && !content.is_char_boundary(end) {
        end -= 1;
    }

    (&content[..end], true)
}

pub fn format_text_preview_content(content: &str) -> (String, bool) {
    let (bounded, mut truncated) = truncate_to_char_boundary(content, PREVIEW_MAX_BYTES);

    let cleaned = strip_ansi_and_controls(bounded);
    let wrapped = wrap_long_lines(&cleaned, PREVIEW_MAX_LINE);

    let limited = {
        let mut out = String::new();
        for (line_index, line) in wrapped.lines().enumerate() {
            if line_index >= PREVIEW_MAX_LINES {
                truncated = true;
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
        out
    };

    if truncated {
        let mut head = String::new();
        head.push_str("文件较大，预览已截断。\n\n");
        head.push_str(&limited);
        (head, true)
    } else {
        (limited, false)
    }
}

pub fn compute_search_matches(content: &str, terms: &[String]) -> Vec<(usize, usize, usize)> {
    let mut out: Vec<(usize, usize, usize)> = Vec::new();

    for (li, line) in content.lines().enumerate() {
        for term in terms {
            if term.is_empty() {
                continue;
            }

            let mut start = 0usize;

            while start <= line.len() {
                if let Some(pos) = line[start..].find(term) {
                    let st = start + pos;
                    let ln = term.len();
                    out.push((li, st, ln));
                    start = st + ln;
                } else {
                    break;
                }
            }
        }
    }

    out.sort_by_key(|a| (a.0, a.1));
    out
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

mod file;
pub use file::{
    FilePreview, UnsupportedPreviewKind, file_looks_like_text, read_file_preview, read_preview_text,
    unsupported_preview_kind,
};
