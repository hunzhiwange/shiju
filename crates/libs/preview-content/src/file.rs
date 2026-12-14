use crate::{PREVIEW_MAX_BYTES, format_text_preview_content, strip_ansi_and_controls, wrap_long_lines};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsupportedPreviewKind {
    Archive,
    Pdf,
}

pub enum FilePreview {
    Image,
    Unsupported(UnsupportedPreviewKind),
    Binary,
    Text { content: String, truncated: bool },
}

fn lowercase_extension(path: &str) -> String {
    std::path::Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

pub fn unsupported_preview_kind(path: &str) -> Option<UnsupportedPreviewKind> {
    match lowercase_extension(path).as_str() {
        "zip" | "tar" | "gz" | "rar" | "7z" | "bz2" | "xz" => Some(UnsupportedPreviewKind::Archive),
        "pdf" => Some(UnsupportedPreviewKind::Pdf),
        _ => None,
    }
}

const SAMPLE_BYTES: usize = 4096;
const UTF8_LOOKAHEAD_BYTES: usize = char::MAX.len_utf8() - 1;

fn read_preview_sample(path: &str) -> Option<Vec<u8>> {
    use std::fs::File;
    use std::io::Read;

    let file = File::open(path).ok()?;
    let mut sample = Vec::new();
    file.take((SAMPLE_BYTES + UTF8_LOOKAHEAD_BYTES) as u64).read_to_end(&mut sample).ok()?;
    Some(sample)
}

pub fn file_looks_like_text(path: &str) -> bool {
    match lowercase_extension(path).as_str() {
        "txt" | "md" | "markdown" | "mdx" | "rst" | "adoc" | "log" | "csv" | "tsv" | "json"
        | "jsonc" | "jsonl" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "xml" | "html"
        | "htm" | "css" | "scss" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" | "vue"
        | "svelte" | "rs" | "go" | "py" | "rb" | "php" | "lua" | "java" | "kt" | "swift" | "cs"
        | "c" | "h" | "cpp" | "hpp" | "sh" | "bash" | "zsh" | "ps1" | "sql" => return true,
        _ => {}
    }

    let Some(sample) = read_preview_sample(path) else {
        return true;
    };

    match std::str::from_utf8(&sample) {
        Ok(_) => true,
        Err(error) => error.valid_up_to() >= SAMPLE_BYTES,
    }
}

pub fn read_preview_text(path: &str) -> (String, bool) {
    const MAX_BYTES: usize = 300_000;
    const MAX_LINE: usize = 512;
    const MAX_LINES: usize = 5000;

    let mut truncated = false;
    let mut buf: Vec<u8> = Vec::new();

    let read_ok = (|| {
        use std::fs::File;
        use std::io::{BufReader, Read};

        let f = File::open(path)?;

        if let Ok(m) = f.metadata()
            && m.len() > MAX_BYTES as u64
        {
            truncated = true;
        }

        let reader = BufReader::new(f);
        let mut take = reader.take(MAX_BYTES as u64);
        take.read_to_end(&mut buf)?;

        Ok::<(), std::io::Error>(())
    })()
    .is_ok();

    let content = if read_ok {
        String::from_utf8_lossy(&buf).to_string()
    } else {
        std::fs::read_to_string(path).unwrap_or_else(|_| String::new())
    };

    let cleaned = strip_ansi_and_controls(&content);

    let wrapped = wrap_long_lines(&cleaned, MAX_LINE);

    let limited = {
        let mut out = String::new();
        for (line_index, line) in wrapped.lines().enumerate() {
            if line_index >= MAX_LINES {
                truncated = true;
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
        out
    };

    (limited, truncated)
}

pub fn read_file_preview(path: &str) -> FilePreview {
    let mut truncated = false;

    let ext = lowercase_extension(path);

    let is_image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp");
    let is_svg = ext.as_str() == "svg";
    if is_image || is_svg {
        return FilePreview::Image;
    }

    if let Some(kind) = unsupported_preview_kind(path) {
        return FilePreview::Unsupported(kind);
    }

    if !file_looks_like_text(path) {
        return FilePreview::Binary;
    }

    let mut buf: Vec<u8> = Vec::new();

    let read_ok = (|| {
        use std::fs::File;
        use std::io::{BufReader, Read};

        let f = File::open(path)?;

        if let Ok(m) = f.metadata()
            && m.len() > PREVIEW_MAX_BYTES as u64
        {
            truncated = true;
        }

        let reader = BufReader::new(f);
        let mut take = reader.take(PREVIEW_MAX_BYTES as u64);
        take.read_to_end(&mut buf)?;

        Ok::<(), std::io::Error>(())
    })()
    .is_ok();

    let content = if read_ok {
        String::from_utf8_lossy(&buf).to_string()
    } else {
        std::fs::read_to_string(path).unwrap_or_else(|_| String::new())
    };

    let (formatted, content_truncated) = format_text_preview_content(&content);
    FilePreview::Text { content: formatted, truncated: truncated || content_truncated }
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
