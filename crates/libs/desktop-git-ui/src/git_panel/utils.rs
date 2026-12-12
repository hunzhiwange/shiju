use std::ops::Range;

use iced::widget::{container, rich_text, span, text};
use iced::{Color, Element};

use crate::DiffTheme;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FileStatus {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Unknown,
}

#[derive(Clone, Copy)]
pub enum Lang {
    Rust,
    Js,
    Ts,
    Json,
    Toml,
    Yaml,
    Python,
    Go,
    C,
    Cpp,
    Html,
    Css,
    Sql,
    Bash,
    Other,
}

pub fn lang_for_file(name: &str) -> Lang {
    if name.ends_with(".rs") {
        Lang::Rust
    } else if name.ends_with(".ts") || name.ends_with(".tsx") {
        Lang::Ts
    } else if name.ends_with(".js") || name.ends_with(".jsx") {
        Lang::Js
    } else if name.ends_with(".json") {
        Lang::Json
    } else if name.ends_with(".toml") {
        Lang::Toml
    } else if name.ends_with(".yaml") || name.ends_with(".yml") {
        Lang::Yaml
    } else if name.ends_with(".py") {
        Lang::Python
    } else if name.ends_with(".go") {
        Lang::Go
    } else if name.ends_with(".c") {
        Lang::C
    } else if name.ends_with(".cpp")
        || name.ends_with(".cc")
        || name.ends_with(".cxx")
        || name.ends_with(".hpp")
    {
        Lang::Cpp
    } else if name.ends_with(".html") || name.ends_with(".htm") {
        Lang::Html
    } else if name.ends_with(".css") {
        Lang::Css
    } else if name.ends_with(".sql") {
        Lang::Sql
    } else if name.ends_with(".sh") || name.ends_with(".bash") {
        Lang::Bash
    } else {
        Lang::Other
    }
}

#[allow(dead_code)]
fn lang_extension(lang: Lang) -> &'static str {
    match lang {
        Lang::Rust => "rs",
        Lang::Js => "js",
        Lang::Ts => "ts",
        Lang::Json => "json",
        Lang::Toml => "toml",
        Lang::Yaml => "yaml",
        Lang::Python => "py",
        Lang::Go => "go",
        Lang::C => "c",
        Lang::Cpp => "cpp",
        Lang::Html => "html",
        Lang::Css => "css",
        Lang::Sql => "sql",
        Lang::Bash => "sh",
        Lang::Other => "txt",
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

pub fn highlight_segments(line: &str, _lang: Lang, _theme: DiffTheme) -> Vec<(usize, usize, bool)> {
    let mut out: Vec<(usize, usize, bool)> = Vec::new();
    if line.is_empty() {
        return out;
    }

    let mut seg_start = 0usize;
    let mut prev_kind: Option<bool> = None;

    for (idx, ch) in line.char_indices() {
        let kind = is_word_char(ch);
        match prev_kind {
            None => prev_kind = Some(kind),
            Some(pk) if pk != kind => {
                let is_kw = if pk {
                    matches!(
                        &line[seg_start..idx],
                        "if" | "let" | "var" | "else" | "fn" | "function" | "class" | "export"
                    )
                } else {
                    false
                };
                if seg_start < idx {
                    out.push((seg_start, idx, is_kw));
                }
                seg_start = idx;
                prev_kind = Some(kind);
            }
            _ => {}
        }
    }

    let end = line.len();
    let pk = prev_kind.unwrap_or(false);
    let is_kw = if pk {
        matches!(
            &line[seg_start..end],
            "if" | "let" | "var" | "else" | "fn" | "function" | "class" | "export"
        )
    } else {
        false
    };
    if seg_start < end {
        out.push((seg_start, end, is_kw));
    }

    out
}

pub fn get_word_diff_ranges(
    old: &str,
    new: &str,
) -> (Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>) {
    let diff = similar::TextDiff::from_words(old, new);
    let mut old_ranges = Vec::new();
    let mut new_ranges = Vec::new();
    let mut old_idx = 0;
    let mut new_idx = 0;

    for change in diff.iter_all_changes() {
        let len = change.value().len();
        match change.tag() {
            similar::ChangeTag::Delete => {
                if let Some(range) = trim_diff_range_whitespace(old, old_idx..old_idx + len) {
                    old_ranges.push(range);
                }
                old_idx += len;
            }
            similar::ChangeTag::Insert => {
                if let Some(range) = trim_diff_range_whitespace(new, new_idx..new_idx + len) {
                    new_ranges.push(range);
                }
                new_idx += len;
            }
            similar::ChangeTag::Equal => {
                old_idx += len;
                new_idx += len;
            }
        }
    }
    (old_ranges, new_ranges)
}

fn trim_diff_range_whitespace(content: &str, range: Range<usize>) -> Option<Range<usize>> {
    if range.start >= range.end || range.end > content.len() {
        return None;
    }

    let slice = &content[range.clone()];
    let trimmed = slice.trim_matches(char::is_whitespace);
    if trimmed.is_empty() {
        return Some(range);
    }

    let leading = slice.len().saturating_sub(slice.trim_start_matches(char::is_whitespace).len());
    let trailing = slice.len().saturating_sub(slice.trim_end_matches(char::is_whitespace).len());
    let start = range.start + leading;
    let end = range.end.saturating_sub(trailing);

    (start < end).then_some(start..end)
}

#[derive(Clone, Copy)]
pub(crate) struct LineContentPart {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) color: Option<Color>,
    pub(crate) is_highlighted: bool,
}

pub(crate) fn line_content_parts(
    content: &str,
    lang: Lang,
    theme: DiffTheme,
    highlight_syntax: bool,
    ranges: &[Range<usize>],
) -> Vec<LineContentPart> {
    let keyword_color = Color::from_rgb8(0xD7, 0x3A, 0x49);
    let segments: Vec<(usize, usize, Option<Color>)> = if highlight_syntax {
        highlight_segments(content, lang, theme)
            .into_iter()
            .map(|(s, e, is_kw)| (s, e, if is_kw { Some(keyword_color) } else { None }))
            .collect()
    } else {
        vec![(0, content.len(), None)]
    };
    let mut parts = Vec::with_capacity(segments.len().saturating_add(ranges.len()));

    if ranges.is_empty() {
        for (seg_start, seg_end, color) in segments {
            if seg_start < seg_end {
                parts.push(LineContentPart {
                    start: seg_start,
                    end: seg_end,
                    color,
                    is_highlighted: false,
                });
            }
        }
        return parts;
    }

    let mut range_idx = 0;

    for (seg_start, seg_end, color) in segments {
        if seg_start >= seg_end {
            continue;
        }

        while range_idx < ranges.len() && ranges[range_idx].end <= seg_start {
            range_idx += 1;
        }

        let mut current_pos = seg_start;
        let mut current_range_idx = range_idx;

        while current_pos < seg_end {
            while current_range_idx < ranges.len() && ranges[current_range_idx].end <= current_pos {
                current_range_idx += 1;
            }

            let next_range = ranges.get(current_range_idx).filter(|range| range.start < seg_end);
            let (limit, is_highlighted) = if let Some(range) = next_range {
                if range.start <= current_pos {
                    (range.end.min(seg_end), true)
                } else {
                    (range.start.min(seg_end), false)
                }
            } else {
                (seg_end, false)
            };

            if limit <= current_pos {
                break;
            }

            parts.push(LineContentPart { start: current_pos, end: limit, color, is_highlighted });

            current_pos = limit;
        }

        range_idx = current_range_idx;
    }

    parts
}

fn build_line_content<Message: 'static>(
    content: &str,
    parts: &[LineContentPart],
    base_bg: Color,
    highlight_bg: Color,
) -> Element<'static, Message> {
    let spans: Vec<_> = parts
        .iter()
        .map(|part| {
            let background = if part.is_highlighted { highlight_bg } else { base_bg };
            span::<(), iced::Font>(content[part.start..part.end].to_owned())
                .color_maybe(part.color)
                .background_maybe((background.a > 0.0).then_some(background))
        })
        .collect();

    container(
        rich_text(spans)
            .size(13)
            .line_height(text::LineHeight::Relative(1.2))
            .wrapping(text::Wrapping::WordOrGlyph),
    )
    .padding([2, 0])
    .into()
}

pub fn render_line_content<Message: 'static>(
    content: &str,
    lang: Lang,
    theme: DiffTheme,
    highlight_syntax: bool,
    ranges: &[Range<usize>],
    base_bg: Color,
    highlight_bg: Color,
) -> Element<'static, Message> {
    let parts = line_content_parts(content, lang, theme, highlight_syntax, ranges);
    build_line_content(content, &parts, base_bg, highlight_bg)
}

pub fn get_diff_colors(
    theme: DiffTheme,
) -> (Color, Color, Color, Color, Color, Color, Color, Color) {
    match theme {
        DiffTheme::GitHub => (
            Color::TRANSPARENT,
            Color::from_rgb8(0x24, 0x29, 0x2E),
            Color::from_rgb8(0xEA, 0xF7, 0xEE),
            Color::from_rgb8(0xC7, 0xE9, 0xD1),
            Color::from_rgb8(0xFE, 0xEF, 0xEE),
            Color::from_rgb8(0xF7, 0xC9, 0xC5),
            Color::from_rgb8(0xEE, 0xF3, 0xF8),
            Color::from_rgb8(0x57, 0x60, 0x6A),
        ),
        DiffTheme::Monokai => (
            Color::TRANSPARENT,
            Color::from_rgb8(0xE6, 0xED, 0xF3),
            Color::from_rgb8(0x13, 0x2A, 0x1B),
            Color::from_rgb8(0x1E, 0x4B, 0x2C),
            Color::from_rgb8(0x31, 0x1A, 0x18),
            Color::from_rgb8(0x60, 0x30, 0x2B),
            Color::from_rgb8(0x1B, 0x20, 0x27),
            Color::from_rgb8(0xC9, 0xD1, 0xD9),
        ),
    }
}
