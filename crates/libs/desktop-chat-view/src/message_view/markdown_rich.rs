use std::collections::BTreeMap;
use std::sync::LazyLock;

use iced::alignment::Horizontal;
use pulldown_cmark::{Alignment, BrokenLink, Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

use super::markdown_links::LinkTarget;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub target: Option<LinkTarget>,
    pub style: InlineStyle,
    pub image: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct InlineStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownTable {
    alignments: Vec<Horizontal>,
    pub rows: Vec<Vec<Vec<Inline>>>,
}

impl MarkdownTable {
    pub fn stored_bytes(&self) -> usize {
        self.rows.iter().flatten().flatten().map(Inline::stored_bytes).sum()
    }
}

impl Inline {
    pub fn stored_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.text.len()
            + self.target.as_ref().map_or(0, LinkTarget::len)
    }
}

static BARE_LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)"#,
        r#""(?:~/|\.\.?/|/|[\w.-]+/)[^"\r\n]+"|'(?:~/|\.\.?/|/|[\w.-]+/)[^'\r\n]+'|"#,
        r#""[\w. -]+\.\p{L}[\w-]*"|'[\w. -]+\.\p{L}[\w-]*'|"#,
        r#"(?:(?-u:\b)(?:https?://|file://|www\.)|(?:~/|\.\.?/|/))"#,
        r#"[^\s\p{Cc}<>"`|，。；：！？、（）【】《》〈〉「」『』〔〕〖〗〘〙〚〛〝〞〟“”‘’—…⟨⟩［］｛｝＜＞＂｀｜＼｡｢｣､･]+|"#,
        r#"(?:[\w.-]+/)*[\w.-]+\.[\p{L}][\w-]*(?:#L\d+(?:-L\d+)?|:\d+(?::\d+)?)?"#,
    ))
    .expect("link and path pattern")
});

fn first_unmatched_open_delimiter(candidate: &str) -> Option<usize> {
    [('(', ')'), ('[', ']'), ('{', '}')]
        .into_iter()
        .filter_map(|(open, close)| {
            let mut stack = Vec::new();
            for (idx, ch) in candidate.char_indices() {
                if ch == open {
                    stack.push(idx);
                } else if ch == close {
                    stack.pop();
                }
            }
            stack.into_iter().next()
        })
        .min()
}

fn trim_url_punctuation(mut candidate: &str) -> &str {
    if let Some(unclosed) = first_unmatched_open_delimiter(candidate) {
        candidate = &candidate[..unclosed];
    }
    let mut balances = [('(', ')'), ('[', ']'), ('{', '}')].map(|(open, close)| {
        (close, candidate.matches(close).count().saturating_sub(candidate.matches(open).count()))
    });
    loop {
        candidate = candidate.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*']);
        let Some((_, balance)) = balances
            .iter_mut()
            .find(|(close, balance)| *balance > 0 && candidate.ends_with(*close))
        else {
            return candidate;
        };
        *balance -= 1;
        candidate = &candidate[..candidate.len() - 1];
    }
}

#[derive(Default)]
struct InlineBuilder {
    spans: Vec<Inline>,
    link: Option<Option<LinkTarget>>,
    image_depth: usize,
    image_target: Option<LinkTarget>,
    image_has_label: bool,
    pending_text: String,
    bold: usize,
    italic: usize,
    strike: usize,
}

impl InlineBuilder {
    fn push(&mut self, text: &str, target: Option<LinkTarget>) {
        self.push_span(text, target, false);
    }

    fn push_span(&mut self, text: &str, target: Option<LinkTarget>, code: bool) {
        if text.is_empty() {
            return;
        }
        let image = self.image_depth > 0;
        self.image_has_label |= image;
        let style = InlineStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code,
        };
        if let Some(previous) = self.spans.last_mut()
            && previous.target == target
            && previous.style == style
            && previous.image == image
        {
            previous.text.push_str(text);
        } else {
            self.spans.push(Inline { text: text.to_owned(), target, style, image });
        }
    }

    fn push_text(&mut self, text: &str) {
        if let Some(url) = &self.link {
            self.push(text, url.clone());
            return;
        }
        if self.image_depth > 0 {
            self.push(text, self.image_target.clone());
            return;
        }
        let mut offset = 0;
        let mut search_from = 0;
        while let Some(matched) = BARE_LINK.find_at(text, search_from) {
            let shown = matched.as_str();
            let quoted = shown.starts_with(['"', '\'']);
            let candidate =
                if quoted { &shown[1..shown.len() - 1] } else { trim_url_punctuation(shown) };
            let preceding = text[..matched.start()].chars().next_back();
            let www = candidate.get(..4).is_some_and(|prefix| prefix.eq_ignore_ascii_case("www."));
            let url = candidate.split_once("://").is_some_and(|(scheme, _)| {
                ["http", "https", "file"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
            });
            if preceding == Some('@')
                || (!quoted
                    && !url && !www
                    && preceding.is_some_and(|ch| ch.is_alphanumeric() || "/:_.-<\\".contains(ch)))
            {
                search_from = matched.end();
                continue;
            }
            let target =
                if www {
                    LinkTarget::parse(&format!("https://{candidate}"))
                } else if url {
                    LinkTarget::parse(candidate)
                } else {
                    LinkTarget::inferred_file_path(candidate)
                };
            let shown = if quoted { shown } else { candidate };
            if let Some(target) = target
                && !shown.is_empty()
            {
                self.push(&text[offset..matched.start()], None);
                self.push(shown, Some(target));
                offset = matched.start() + shown.len();
                search_from = offset;
            } else {
                search_from = matched.end();
            }
        }
        self.push(&text[offset..], None);
    }

    fn flush_text(&mut self) {
        if !self.pending_text.is_empty() {
            let text = std::mem::take(&mut self.pending_text);
            self.push_text(&text);
        }
    }

    fn finish(mut self) -> Vec<Inline> {
        self.flush_text();
        self.spans
    }

    fn event(&mut self, event: Event<'_>) {
        if let Event::Text(text) = event {
            self.pending_text.push_str(&text);
            return;
        }
        self.flush_text();
        match event {
            Event::Start(Tag::Strong) => self.bold += 1,
            Event::End(TagEnd::Strong) => self.bold -= 1,
            Event::Start(Tag::Emphasis) => self.italic += 1,
            Event::End(TagEnd::Emphasis) => self.italic -= 1,
            Event::Start(Tag::Strikethrough) => self.strike += 1,
            Event::End(TagEnd::Strikethrough) => self.strike -= 1,
            Event::Start(Tag::Link { dest_url, .. }) => {
                self.link = Some(LinkTarget::markdown_target(&dest_url))
            }
            Event::End(TagEnd::Link) => self.link = None,
            Event::Start(Tag::Image { dest_url, .. }) => {
                if self.image_depth == 0 {
                    self.image_target = LinkTarget::markdown_image_target(&dest_url);
                    self.image_has_label = false;
                }
                self.image_depth += 1;
            }
            Event::End(TagEnd::Image) => {
                if self.image_depth == 1
                    && let Some(target) = self.image_target.take()
                    && !self.image_has_label
                    && let LinkTarget::File(path) = &target
                    && let Some(name) = std::path::Path::new(path)
                        .file_name()
                        .and_then(std::ffi::OsStr::to_str)
                {
                    self.push(name, self.link.clone().unwrap_or_else(|| Some(target.clone())));
                }
                self.image_depth -= 1;
            }
            Event::Code(text) => {
                let target = match &self.link {
                    Some(target) => target.clone(),
                    None if self.image_depth > 0 => self.image_target.clone(),
                    None => LinkTarget::code_target(&text),
                };
                self.push_span(&text, target, true);
            }
            Event::Html(text) | Event::InlineHtml(text) => {
                self.push(&text, self.link.clone().flatten());
            }
            Event::SoftBreak | Event::HardBreak => self.push("\n", self.link.clone().flatten()),
            _ => {}
        }
    }
}

pub fn parse_inline(source: &str, references: &BTreeMap<String, String>) -> Vec<Inline> {
    if !source.bytes().any(|byte| b"*_`~[<&\\:/".contains(&byte))
        && !source.as_bytes().windows(4).any(|window| window.eq_ignore_ascii_case(b"www."))
    {
        return Vec::new();
    }

    let resolve = |link: BrokenLink<'_>| {
        references.get(&link.reference.to_lowercase()).map(|dest| (dest.clone().into(), "".into()))
    };
    let mut inline = InlineBuilder::default();
    for event in
        Parser::new_with_broken_link_callback(source, Options::ENABLE_STRIKETHROUGH, Some(resolve))
    {
        inline.event(event);
    }
    inline.finish()
}

#[derive(Default)]
pub struct MarkdownDocument {
    pub tables: BTreeMap<usize, (usize, MarkdownTable)>,
    pub references: BTreeMap<String, String>,
    pub definitions: BTreeMap<usize, usize>,
}

pub fn parse_document(input: &str) -> MarkdownDocument {
    if !input.contains('|') && !input.contains("]:") {
        return MarkdownDocument::default();
    }
    let parser = Parser::new_ext(input, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    let mut document = MarkdownDocument::default();
    for (label, definition) in parser.reference_definitions().iter() {
        document.references.insert(label.to_lowercase(), definition.dest.to_string());
        let start = definition.span.start;
        let line_start = input[..start].rfind('\n').map_or(0, |newline| newline + 1);
        if input[line_start..start].trim().is_empty() {
            document.definitions.insert(line_start, definition.span.end);
        }
    }
    let mut events = parser.into_offset_iter();
    while let Some((event, range)) = events.next() {
        let Event::Start(Tag::Table(alignments)) = event else { continue };
        let line_start = input[..range.start].rfind('\n').map_or(0, |index| index + 1);
        if !input[line_start..range.start].trim().is_empty() {
            continue;
        }

        let mut rows = Vec::new();
        let mut row = Vec::new();
        let mut cell = InlineBuilder::default();
        for (event, _) in events.by_ref() {
            match event {
                Event::End(TagEnd::Table) => break,
                Event::End(TagEnd::TableCell) => row.push(std::mem::take(&mut cell).finish()),
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => {
                    rows.push(std::mem::take(&mut row));
                }
                event => cell.event(event),
            }
        }
        let alignments = alignments
            .into_iter()
            .map(|alignment| match alignment {
                Alignment::None | Alignment::Left => Horizontal::Left,
                Alignment::Center => Horizontal::Center,
                Alignment::Right => Horizontal::Right,
            })
            .collect();
        document.tables.insert(line_start, (range.end, MarkdownTable { alignments, rows }));
    }
    document
}


use iced::{Border, Color, Font, Theme};
use iced::widget::span;
use iced::widget::text::Span;
use desktop_chat_tools::tool_text_support::chat_text_font;
pub fn inline_spans<'a>(
    spans: &'a [Inline],
    theme: &Theme,
    visible_target: impl Fn(&LinkTarget) -> Option<LinkTarget>,
) -> Vec<Span<'a, LinkTarget>> {
    let (link_color, emphasis_color) = if crate::presentation::is_dark_theme(theme) {
        (Color::from_rgb8(147, 197, 253), Color::from_rgb8(216, 180, 254))
    } else {
        (Color::from_rgb8(29, 78, 216), Color::from_rgb8(107, 33, 168))
    };
    let code_background = theme.palette().text.scale_alpha(0.08);
    spans
        .iter()
        .map(|part| {
            let style = part.style;
            let mut value = span(part.text.as_str()).strikethrough(style.strike);
            let target = part.target.as_ref().and_then(&visible_target);
            if style.code && matches!(&target, Some(LinkTarget::File(_))) {
                value = value.font(chat_text_font());
            } else if style.code {
                let font = if part.text.is_ascii() { Font::MONOSPACE } else { chat_text_font() };
                value = value
                    .font(font)
                    .padding([0, 3])
                    .background(code_background)
                    .border(Border { radius: 3.0.into(), ..Border::default() });
            } else if style.bold || style.italic {
                let mut font = if style.italic && part.text.is_ascii() {
                    Font::DEFAULT
                } else {
                    chat_text_font()
                };
                if style.bold {
                    font.weight = iced::font::Weight::Bold;
                }
                if style.italic {
                    font.style = iced::font::Style::Italic;
                    if !part.text.is_ascii() {
                        value = value.color(emphasis_color);
                    }
                }
                value = value.font(font);
            }
            if let Some(target) = target {
                value = value.link(target).underline(true).color(link_color);
            }
            value
        })
        .collect()
}


use iced::{Element, Length};
use iced::widget::{responsive, scrollable, table};
use iced::widget::scrollable::{Direction, Scrollbar};
pub fn table_view<'a, M: 'a>(
    data: &'a MarkdownTable,
    cell: impl Fn(usize, usize, &'a [Inline], Length, Horizontal) -> Element<'a, M> + 'a,
) -> Element<'a, M> {
    responsive(move |size| {
        const PADDING_X: f32 = 10.0;
        const SEPARATOR: f32 = 1.0;
        const MIN_CELL_WIDTH: f32 = 144.0;
        let count = data.alignments.len() as f32;
        let decoration_width = count * (2.0 * PADDING_X + SEPARATOR) - SEPARATOR;
        let cell_width = Length::Fixed(((size.width - decoration_width) / count).max(MIN_CELL_WIDTH));
        let cell = &cell;
        let columns = data.alignments.iter().enumerate().map(|(column, &alignment)| {
            table::column(
                cell(0, column, &data.rows[0][column], cell_width, alignment),
                move |(row, data): (usize, &'a Vec<Vec<Inline>>)| {
                    cell(row + 1, column, data.get(column).map_or(&[][..], Vec::as_slice), cell_width, alignment)
                },
            ).width(cell_width)
        });
        scrollable(table(columns, data.rows[1..].iter().enumerate()).padding_x(PADDING_X).separator_x(SEPARATOR))
            .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4).spacing(3)))
            .width(Length::Fill)
            .into()
    }).height(Length::Shrink).into()
}
