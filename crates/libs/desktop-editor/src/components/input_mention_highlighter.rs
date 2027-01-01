use iced::advanced::text::highlighter;
use std::{ops::Range, rc::Rc};

#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// Display-buffer byte ranges, relative to each logical line.
    pub inline: Rc<Vec<Vec<Range<usize>>>>,
}

impl PartialEq for Settings {
    fn eq(&self, other: &Self) -> bool {
        // Iced caches the last highlighted line in the widget tree. Each newly
        // shaped display buffer needs a fresh pass, even for identical ranges.
        Rc::ptr_eq(&self.inline, &other.inline)
            || (self.inline.is_empty() && other.inline.is_empty())
    }
}

impl Eq for Settings {}

#[derive(Debug, Clone, Copy)]
pub struct Highlight {
    pub is_mention: bool,
}

pub struct MentionHighlighter {
    current_line: usize,
    settings: Settings,
}

pub fn is_mention_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '/' | '\\' | '.' | '_' | '-' | ':' | '#')
}

pub fn mention_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c != '@' {
            continue;
        }
        let mut end = start + 1;
        if chars.peek().is_some_and(|(_, c)| *c == '"') {
            chars.next();
            let mut escaped = false;
            for (index, c) in chars.by_ref() {
                if c == '\n' || c == '\r' {
                    break;
                }
                if c == '"' && !escaped {
                    let candidate = &text[start + 1..index + 1];
                    if serde_json::from_str::<String>(candidate).is_ok_and(|path| !path.is_empty())
                    {
                        end = index + 1;
                    }
                    break;
                }
                escaped = c == '\\' && !escaped;
            }
        } else {
            while let Some(&(index, c)) = chars.peek() {
                if !is_mention_char(c) {
                    break;
                }
                end = index + c.len_utf8();
                chars.next();
            }
        }
        if end > start + 1 {
            ranges.push(start..end);
        }
    }
    ranges
}

pub fn file_mention(path: &str) -> String {
    if path.chars().all(is_mention_char) {
        format!("@{path}")
    } else {
        format!("@{}", serde_json::to_string(path).expect("file path is serializable"))
    }
}

impl iced::advanced::text::highlighter::Highlighter for MentionHighlighter {
    type Settings = Settings;
    type Highlight = Highlight;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Self::Highlight)>;

    fn new(settings: &Self::Settings) -> Self {
        Self { current_line: 0, settings: settings.clone() }
    }

    fn update(&mut self, settings: &Self::Settings) {
        self.settings = settings.clone();
        self.current_line = 0;
    }

    fn change_line(&mut self, line: usize) {
        self.current_line = line;
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let mut ranges = mention_ranges(line);
        if let Some(tags) = self.settings.inline.get(self.current_line) {
            ranges.retain(|r| !tags.iter().any(|tag| tag.start < r.end && r.start < tag.end));
            ranges.extend(tags.iter().cloned());
            ranges.sort_unstable_by_key(|r| r.start);
        }
        let ranges = ranges
            .into_iter()
            .map(|range| (range, Highlight { is_mention: true }))
            .collect::<Vec<_>>();

        self.current_line = self.current_line.saturating_add(1);
        ranges.into_iter()
    }

    fn current_line(&self) -> usize {
        self.current_line
    }
}

pub fn mention_format(
    highlight: &Highlight,
    theme: &iced::Theme,
) -> highlighter::Format<iced::Font> {
    if highlight.is_mention {
        highlighter::Format { color: Some(theme.palette().primary), font: None }
    } else {
        highlighter::Format::default()
    }
}

pub fn mention_hidden_format(
    highlight: &Highlight,
    _theme: &iced::Theme,
) -> highlighter::Format<iced::Font> {
    if highlight.is_mention {
        highlighter::Format { color: Some(iced::Color::TRANSPARENT), font: None }
    } else {
        highlighter::Format::default()
    }
}

pub type MentionFormatter = fn(&Highlight, &iced::Theme) -> highlighter::Format<iced::Font>;

pub fn mention_display_format(show_raw_mention: bool) -> MentionFormatter {
    if show_raw_mention { mention_format } else { mention_hidden_format }
}
