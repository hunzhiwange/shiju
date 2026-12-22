use std::ops::Range;
use std::sync::Arc;

use iced::keyboard::{Key, Modifiers};
use iced::widget::markdown::HeadingLevel;
use iced::widget::text_editor::{Action, Content, Cursor, Edit, LineEnding, Motion, Position};

const COLOR_OPEN: &str = "<span style=\"color:#";
const COLOR_CLOSE: &str = "</span>";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownFormat {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    Heading(HeadingLevel),
    Superscript,
    Subscript,
    TextColor([u8; 3]),
    Quote,
    CodeBlock,
    InlineCode,
    Highlight,
    Link,
    Image,
    Table { columns: u8, rows: u8 },
    BulletList,
    OrderedList,
    TaskList,
    Rule,
}

impl MarkdownFormat {
    pub fn from_key_press(key: &Key, modifiers: Modifiers) -> Option<Self> {
        if modifiers != Modifiers::COMMAND && modifiers != Modifiers::CTRL {
            return None;
        }

        match key.as_ref() {
            Key::Character("b" | "B") => Some(Self::Bold),
            Key::Character("i" | "I") => Some(Self::Italic),
            Key::Character("u" | "U") => Some(Self::Underline),
            _ => None,
        }
    }

    pub fn insert_image(content: &mut Content, alt: &str, url: &str) {
        let (range, selected) = take_selection(content);
        let alt = if selected.trim().is_empty() { alt } else { &selected };
        let image = format!("![{}]({url})", escape_label(alt));
        let caret = image.len();
        replace_block(content, range, image, caret..caret);
    }

    pub fn apply(self, content: &mut Content) {
        let (range, selected) = take_selection(content);
        let selected = selected.as_str();

        let (replacement, target) = match self {
            Self::Bold => wrap(selected, "**", "**"),
            Self::Italic => wrap(selected, "*", "*"),
            Self::Underline => wrap(selected, "<u>", "</u>"),
            Self::Strikethrough => wrap(selected, "~~", "~~"),
            Self::Superscript => wrap(selected, "<sup>", "</sup>"),
            Self::Subscript => wrap(selected, "<sub>", "</sub>"),
            Self::TextColor([red, green, blue]) => {
                let open = format!("{COLOR_OPEN}{red:02X}{green:02X}{blue:02X}\">");
                if let Some(span) = enclosed_color_span(content, &range, selected) {
                    let target = open.len()..open.len() + selected.len();
                    let replacement = format!("{open}{selected}{COLOR_CLOSE}");
                    return replace(content, span, replacement, target);
                }
                wrap(selected, &open, COLOR_CLOSE)
            }
            Self::InlineCode => wrap(selected, "`", "`"),
            Self::Highlight => wrap(selected, "==", "=="),
            Self::CodeBlock => {
                let fence = code_fence(selected);
                let line_break = if selected.ends_with('\n') { "" } else { "\n" };
                let block = format!("{fence}\n{selected}{line_break}{fence}");
                let body_start = fence.len() + 1;
                return replace_block(
                    content,
                    range,
                    block,
                    body_start..body_start + selected.len(),
                );
            }
            Self::Link | Self::Image => {
                let prefix = if self == Self::Image { "![" } else { "[" };
                let label = escape_label(selected);
                let link = format!("{prefix}{label}]()");
                let caret = if label.is_empty() { prefix.len() } else { link.len() - 1 };
                if self == Self::Image {
                    return replace_block(content, range, link, caret..caret);
                }
                (link, caret..caret)
            }
            Self::Table { columns, rows } => {
                let columns = usize::from(columns.clamp(1, 6));
                let rows = rows.clamp(1, 6);
                let heading = selected.split_whitespace().collect::<Vec<_>>().join(" ");
                let heading = heading.replace('\\', "\\\\").replace('|', "\\|");
                let header_tail = "  |".repeat(columns - 1);
                let separator = " --- |".repeat(columns);
                let mut table = format!("| {heading} |{header_tail}\n|{separator}");
                let empty_row = format!("\n|{}", "  |".repeat(columns));
                for _ in 1..rows {
                    table.push_str(&empty_row);
                }
                return replace_block(content, range, table, 2..2 + heading.len());
            }
            Self::Rule => {
                let end = range.end;
                let rule = "***\n";
                return replace_block(content, end..end, rule.to_owned(), rule.len()..rule.len());
            }
            Self::Heading(_)
            | Self::Quote
            | Self::BulletList
            | Self::OrderedList
            | Self::TaskList => {
                return self.prefix_lines(content, range, selected);
            }
        };

        replace(content, range, replacement, target);
    }

    fn prefix_lines(self, content: &mut Content, range: Range<Position>, selected: &str) {
        let first_line = range.start.line;
        let last_line = range.end.line - usize::from(selected.ends_with('\n'));
        let quote = self == Self::Quote;
        let list = matches!(self, Self::BulletList | Self::OrderedList | Self::TaskList);
        let mut replacement = String::new();
        let mut list_levels = Vec::new();
        let mut last_column = 0;
        let mut caret = range.start.column;
        for index in first_line..=last_line {
            let Some(line) = content.line(index) else { return };
            let mut body = line.text.as_ref();
            if index != first_line {
                replacement.push('\n');
            }
            let blank = body.trim().is_empty();
            if list && thematic_break(body.trim_start_matches([' ', '\t'])) {
                list_levels.clear();
            } else if !blank || first_line == last_line || quote {
                let mut marker = 0..0;
                let list_prefix;
                let prefix: &str = match self {
                    Self::Heading(level) => {
                        let prefix =
                            ["# ", "## ", "### ", "#### ", "##### ", "###### "][level as usize - 1];
                        if let Some(existing) = heading_marker(body) {
                            marker = existing;
                            if marker.end < body.len() { prefix.trim_end() } else { prefix }
                        } else {
                            prefix
                        }
                    }
                    Self::Quote if blank && first_line != last_line => ">",
                    Self::Quote => "> ",
                    Self::BulletList | Self::OrderedList | Self::TaskList => {
                        let (existing, prefix) = self.list_prefix(body, &mut list_levels);
                        marker = existing;
                        list_prefix = prefix;
                        &list_prefix
                    }
                    _ => unreachable!(),
                };
                replacement.push_str(&body[..marker.start]);
                replacement.push_str(prefix);
                body = &body[marker.end..];
                if index == first_line && caret >= marker.start {
                    caret = marker.start + prefix.len() + caret.saturating_sub(marker.end);
                }
            }
            replacement.push_str(body);
            last_column = line.text.len();
        }

        let start = Position { line: first_line, column: 0 };
        let end = Position { line: last_line, column: last_column };
        let target = if selected.is_empty() { caret..caret } else { 0..replacement.len() };
        if quote {
            replace_block(content, start..end, replacement, target);
        } else {
            replace(content, start..end, replacement, target);
        }
    }

    fn list_prefix(self, line: &str, levels: &mut Vec<ListLevel>) -> (Range<usize>, String) {
        let indent = leading_space(line);
        let column = space_width(&line[..indent], 0);
        let previous_marker = list_marker(&line[indent..], column);

        while levels.last().is_some_and(|level| level.source_column > column) {
            levels.pop();
        }
        let sibling = levels.last().is_some_and(|level| level.source_column == column);
        let sibling = if sibling { levels.pop() } else { None };
        let target_column = if let Some(sibling) = &sibling {
            sibling.target_column
        } else if let Some(parent) = levels.last().filter(|level| level.source_content <= column) {
            parent.target_content + (column - parent.source_content)
        } else {
            column
        };
        let ordinal = sibling
            .map(|sibling| sibling.next_ordinal)
            .or_else(|| previous_marker.and_then(|marker| marker.ordinal))
            .unwrap_or(1);
        let prefix = match self {
            Self::BulletList => "- ".to_owned(),
            Self::OrderedList => format!("{ordinal}. "),
            Self::TaskList if previous_marker.is_some_and(|marker| marker.checked) => {
                "- [x] ".to_owned()
            }
            Self::TaskList => "- [ ] ".to_owned(),
            _ => unreachable!(),
        };
        let target_width = if self == Self::TaskList { 2 } else { prefix.len() };
        let source_width = previous_marker.map_or(2, |marker| marker.width);
        levels.push(ListLevel {
            source_column: column,
            target_column,
            source_content: column + source_width,
            target_content: target_column + target_width,
            next_ordinal: (ordinal + 1).min(999_999_999),
        });

        let end = indent + previous_marker.map_or(0, |marker| marker.end);
        if target_column == column {
            (indent..end, prefix)
        } else {
            (0..end, format!("{}{prefix}", " ".repeat(target_column)))
        }
    }
}

struct ListLevel {
    source_column: usize,
    target_column: usize,
    source_content: usize,
    target_content: usize,
    next_ordinal: u32,
}

#[derive(Clone, Copy)]
struct ListMarker {
    end: usize,
    width: usize,
    ordinal: Option<u32>,
    checked: bool,
}

fn list_marker(line: &str, column: usize) -> Option<ListMarker> {
    let bytes = line.as_bytes();
    let (length, ordinal) = match bytes.first() {
        Some(b'-' | b'+' | b'*') => (1, None),
        Some(b'0'..=b'9') => {
            let digits = bytes.iter().take_while(|byte| byte.is_ascii_digit()).count();
            if digits > 9 || !matches!(bytes.get(digits), Some(b'.' | b')')) {
                return None;
            }
            (digits + 1, line[..digits].parse().ok())
        }
        _ => return None,
    };

    let body = &line[length..];
    let spaces = leading_space(body);
    if spaces == 0 && !body.is_empty() {
        return None;
    }
    let padding = space_width(&body[..spaces], column + length);
    let (spaces, width) = match padding {
        0 => (0, length + 1),
        1..=4 => (spaces, length + padding),
        _ => (1, length + 1),
    };
    let start = length + spaces;
    let task = &line[start..];
    let (end, checked) = match task.as_bytes() {
        [b'[', state @ (b' ' | b'\t' | b'x' | b'X'), b']', tail @ ..]
            if matches!(tail.first(), None | Some(b' ' | b'\t')) =>
        {
            (start + 3 + leading_space(&task[3..]), matches!(*state, b'x' | b'X'))
        }
        _ => (start, false),
    };
    Some(ListMarker { end, width, ordinal, checked })
}

/// Continue a Markdown list when Enter is pressed at the end of an item.
pub fn perform_markdown_action(content: &mut Content, action: Action) {
    if matches!(action, Action::Edit(Edit::Enter)) && content.selection().is_none() {
        let pos = content.cursor().position;
        let continuation = content.line(pos.line).and_then(|line| {
            let line = line.text.as_ref();
            if pos.column != line.len() {
                return None;
            }
            let indent = &line[..leading_space(line)];
            let item = &line[indent.len()..];
            let marker = list_marker(item, space_width(indent, 0))?;
            if thematic_break(item) {
                return None;
            }
            let next = if item[marker.end..].trim().is_empty() {
                String::new()
            } else {
                let mut next = format!("\n{indent}");
                if let Some(number) = marker.ordinal {
                    next.push_str(&(number + 1).to_string());
                }
                let delimiter =
                    item.trim_start_matches(|c: char| c.is_ascii_digit()).chars().next()?;
                next.push(delimiter);
                next.push(' ');
                if item[..marker.end].contains('[') {
                    next.push_str("[ ] ");
                }
                next
            };
            Some((indent.len(), next))
        });
        if let Some((indent, next)) = continuation {
            // A list-looking line inside a code block is literal text.
            let source = content.text();
            let line_start =
                source.split_inclusive('\n').take(pos.line).map(str::len).sum::<usize>();
            let item_start = line_start + indent;
            let is_item = pulldown_cmark::Parser::new(&source)
                .into_offset_iter()
                .take_while(|(_, range)| range.start <= item_start)
                .any(|(event, range)| {
                    matches!(event, pulldown_cmark::Event::Start(pulldown_cmark::Tag::Item))
                        && (line_start..=item_start).contains(&range.start)
                });
            if is_item {
                if next.is_empty() {
                    content.move_to(Cursor {
                        position: pos,
                        selection: Some(Position { line: pos.line, column: 0 }),
                    });
                    content.perform(Action::Edit(Edit::Backspace));
                } else {
                    content.perform(Action::Edit(Edit::Paste(next.into())));
                }
                return;
            }
        }
    }
    content.perform(action);
}

fn leading_space(line: &str) -> usize {
    line.bytes().take_while(|byte| matches!(byte, b' ' | b'\t')).count()
}

fn space_width(spaces: &str, start: usize) -> usize {
    spaces.bytes().fold(
        start,
        |column, byte| {
            if byte == b'\t' { column + (4 - column % 4) } else { column + 1 }
        },
    ) - start
}

fn thematic_break(line: &str) -> bool {
    let Some(marker @ (b'-' | b'*' | b'_')) = line.bytes().next() else { return false };
    let markers = line.bytes().filter(|byte| !matches!(byte, b' ' | b'\t'));
    markers.clone().all(|byte| byte == marker) && markers.count() >= 3
}

fn take_selection(content: &mut Content) -> (Range<Position>, String) {
    let selected = content.selection();
    if selected.is_some() {
        content.perform(Action::Move(Motion::Left));
    }
    let selected = selected.unwrap_or_default();
    let start = content.cursor().position;
    (start..advance(start, &selected), selected)
}

fn escape_label(label: &str) -> String {
    label.replace(['\r', '\n'], " ").replace('\\', "\\\\").replace('[', "\\[").replace(']', "\\]")
}

fn heading_marker(line: &str) -> Option<Range<usize>> {
    let indent = line.bytes().take_while(|byte| *byte == b' ').count();
    let hashes = line[indent..].bytes().take_while(|byte| *byte == b'#').count();
    let end = indent + hashes;
    (indent <= 3
        && (1..=6).contains(&hashes)
        && matches!(line.as_bytes().get(end), None | Some(b' ' | b'\t')))
    .then_some(indent..end)
}

fn enclosed_color_span(
    content: &Content,
    range: &Range<Position>,
    selected: &str,
) -> Option<Range<Position>> {
    if range.start.line != range.end.line
        || selected.contains("<span")
        || selected.contains(COLOR_CLOSE)
    {
        return None;
    }

    let line = content.line(range.start.line)?;
    let start = range.start.column.checked_sub(COLOR_OPEN.len() + 6 + "\">".len())?;
    let hex =
        line.text.get(start..range.start.column)?.strip_prefix(COLOR_OPEN)?.strip_suffix("\">")?;
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
        || !line.text.get(range.end.column..)?.starts_with(COLOR_CLOSE)
    {
        return None;
    }

    Some(
        Position { column: start, ..range.start }..Position {
            column: range.end.column + COLOR_CLOSE.len(),
            ..range.end
        },
    )
}

fn wrap(selected: &str, open: &str, close: &str) -> (String, Range<usize>) {
    let mut replacement = String::new();
    let mut target: Option<Range<usize>> = None;
    for line in selected.split_inclusive('\n') {
        let text = line.trim();
        if text.is_empty() {
            replacement.push_str(line);
            continue;
        }

        let start = line.len() - line.trim_start().len();
        replacement.push_str(&line[..start]);
        replacement.push_str(open);
        let start_in_replacement = replacement.len();
        replacement.push_str(text);
        let end_in_replacement = replacement.len();
        target.get_or_insert(start_in_replacement..end_in_replacement).end = end_in_replacement;
        replacement.push_str(close);
        replacement.push_str(&line[start + text.len()..]);
    }

    let target = target.unwrap_or_else(|| {
        replacement.push_str(open);
        let caret = replacement.len();
        replacement.push_str(close);
        caret..caret
    });
    (replacement, target)
}

fn code_fence(text: &str) -> String {
    let longest = text.split(|character| character != '`').map(str::len).max().unwrap_or(0);
    "`".repeat((longest + 1).max(3))
}

fn replace_block(
    content: &mut Content,
    range: Range<Position>,
    block: String,
    target: Range<usize>,
) {
    let before = if range.start.column > 0 {
        "\n\n"
    } else if range.start.line > 0
        && content.line(range.start.line - 1).is_some_and(|line| !line.text.trim().is_empty())
    {
        "\n"
    } else {
        ""
    };
    let after =
        if content.line(range.end.line).is_some_and(|line| range.end.column < line.text.len()) {
            "\n\n"
        } else if content.line(range.end.line + 1).is_some_and(|line| !line.text.trim().is_empty())
        {
            "\n"
        } else {
            ""
        };
    let after =
        if block.ends_with('\n') { after.strip_prefix('\n').unwrap_or(after) } else { after };
    let replacement = format!("{before}{block}{after}");
    let offset = before.len();
    replace(content, range, replacement, target.start + offset..target.end + offset);
}

fn replace(content: &mut Content, range: Range<Position>, text: String, target: Range<usize>) {
    content.move_to(Cursor {
        position: range.end,
        selection: (range.start != range.end).then_some(range.start),
    });

    let position = advance(range.start, &text[..target.end]);
    let selection =
        (target.start != target.end).then(|| advance(range.start, &text[..target.start]));
    let ending = content
        .line(range.start.line)
        .map(|line| line.ending)
        .filter(|ending| *ending != LineEnding::None)
        .or_else(|| content.line_ending());
    let text = match ending {
        Some(ending @ (LineEnding::CrLf | LineEnding::Cr | LineEnding::LfCr)) => {
            text.replace('\n', ending.as_str())
        }
        _ => text,
    };
    content.perform(Action::Edit(Edit::Paste(Arc::new(text))));
    content.move_to(Cursor { position, selection });
}

impl super::TaskToggle {
    pub fn apply_to_draft(self, body: &mut Content) -> Option<super::PreviewDocument> {
        let source = body.text();
        let offset = self.offset(&source)?;
        let start = advance(Position { line: 0, column: 0 }, &source[..offset]);
        let end = Position { column: start.column + 1, ..start };
        let cursor = body.cursor();
        replace(body, start..end, self.marker().into(), 1..1);
        body.move_to(cursor);
        Some(super::parse_preview(&body.text()))
    }
}

fn advance(start: Position, text: &str) -> Position {
    match text.rsplit_once('\n') {
        Some((_, last_line)) => Position {
            line: start.line + text.bytes().filter(|byte| *byte == b'\n').count(),
            column: last_line.len(),
        },
        None => Position { line: start.line, column: start.column + text.len() },
    }
}
