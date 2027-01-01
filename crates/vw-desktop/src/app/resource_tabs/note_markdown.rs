// Markdown is the only source of truth, including the checklist. Marker offsets
// come from the parser, so a checkbox in a fenced code sample stays literal.
use super::{Event as TabEvent, Message, memos, message, note_files, stickies};
pub use crate::app::components::markdown_editor::MarkdownFormat as Format;
use crate::app::components::markdown_editor::{InlineStyles, Script, source_editor};
use desktop_ui_controls::selectable_text::markdown_links::LinkTarget;
use desktop_ui_controls::text_editor_context_menu as context;
use iced::widget::{text, text_editor};
use iced::{Color, Font, font, window};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

mod preview;
mod toolbar;
pub(super) use preview::rendered;
pub(super) use toolbar::{fixed_bar, view as format_bar};
type View<'a> = iced::Element<'a, Message>;

#[cfg(not(target_arch = "wasm32"))]
pub(super) async fn pick_file() -> Result<Option<String>, ()> {
    let Some(file) =
        rfd::AsyncFileDialog::new().add_filter("Markdown", &["md", "markdown"]).pick_file().await
    else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        use std::io::Read;

        const MAX_BYTES: usize = 1_048_576;
        let mut text = String::new();
        std::fs::File::open(path)
            .map_err(|_| ())?
            .take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .map_err(|_| ())?;
        if text.len() > MAX_BYTES {
            return Err(());
        }
        Ok(Some(text))
    })
    .await
    .map_err(|_| ())?
}

#[derive(Clone, Copy)]
pub(super) enum Target {
    Memo,
    Sticky(Option<window::Id>),
}

impl Target {
    fn format(self, command: Command) -> TabEvent {
        match self {
            Self::Memo => TabEvent::Memo(memos::Action::Format(command)),
            Self::Sticky(window) => TabEvent::Sticky(stickies::Action::Format(window, command)),
        }
    }

    fn edit(self, action: text_editor::Action) -> Message {
        message(match self {
            Self::Memo => TabEvent::Memo(memos::Action::Edit(action)),
            Self::Sticky(None) => TabEvent::Sticky(stickies::Action::Edit(action)),
            Self::Sticky(Some(id)) => TabEvent::Sticky(stickies::Action::WindowEdit(id, action)),
        })
    }

    pub fn with_context_menu<'a>(
        self,
        field: impl Into<View<'a>>,
        toolbar: &Toolbar,
        i18n: desktop_i18n::I18n,
        content: &'a text_editor::Content,
        index: usize,
    ) -> View<'a> {
        let command = move |cmd| message(self.format(cmd));
        let mut state = context::TextEditorContextMenuState::default();
        if let Menu::Context(point) = toolbar.menu {
            context::open_menu(&mut state, point);
        }
        context::wrap_with_context_menu(
            i18n,
            field,
            state,
            move |point| command(Command::Menu(Menu::Context(point))),
            context::TextEditorContextMenuMessages {
                editor: content,
                close: command(Command::Menu(Menu::Closed)),
                undo: Some(command(Command::Undo)),
                redo: Some(command(Command::Redo)),
                copy: command(Command::Copy),
                cut: command(Command::Cut),
                delete: command(Command::Delete),
                paste: self.paste(index, content.cursor()),
            },
        )
    }

    fn paste(self, index: usize, cursor: text_editor::Cursor) -> Message {
        let action = note_files::Action::Paste(index, Some(cursor));
        message(match self {
            Self::Memo => TabEvent::Memo(memos::Action::Files(action)),
            Self::Sticky(_) => TabEvent::Sticky(stickies::Action::Files(action)),
        })
    }

    pub fn editor<'a>(
        self,
        content: &'a text_editor::Content,
        index: usize,
        theme: &iced::Theme,
        id: iced::widget::Id,
    ) -> iced::widget::TextEditor<'a, iced::highlighter::Highlighter, Message> {
        use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor_binding;
        use iced::keyboard::{Key, key::Named};
        use text_editor::{Action, Binding, Edit, Status};
        let cursor = content.cursor();
        source_editor(content, theme, Some(id))
            .key_binding(repeatable_text_editor_binding(content, move |key| {
                if let Some(redo) = context::history_shortcut(&key) {
                    let command = if redo { Command::Redo } else { Command::Undo };
                    return Some(Binding::Custom(message(self.format(command))));
                }
                if note_files::inline::paste(&key) {
                    return Some(Binding::Custom(self.paste(index, cursor)));
                }
                if matches!(key.status, Status::Focused { .. }) {
                    if key.key == Key::Named(Named::Tab) && !key.modifiers.command() {
                        let edit =
                            if key.modifiers.shift() { Edit::Unindent } else { Edit::Indent };
                        return Some(Binding::Custom(self.edit(Action::Edit(edit))));
                    }
                    let format = Format::from_key_press(&key.key, key.modifiers).or_else(|| {
                        if !key.modifiers.command() {
                            return None;
                        }
                        match key.key.to_latin(key.physical_key) {
                            Some('b') => Some(Format::Bold),
                            Some('i') => Some(Format::Italic),
                            Some('u') => Some(Format::Underline),
                            Some('k') => Some(Format::Link),
                            _ => None,
                        }
                    });
                    if let Some(format) = format {
                        return Some(Binding::Custom(message(self.format(Command::Apply(format)))));
                    }
                }
                Binding::from_key_press(key)
            }))
            .wrapping(text::Wrapping::WordOrGlyph)
            .on_action(move |action| self.edit(action))
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Menu {
    #[default]
    Closed,
    Context(iced::Point),
    SelectionContext,
    Heading,
    Color,
    More,
    Table(u8, u8),
}

#[derive(Clone)]
pub enum Command {
    SelectionBar(Option<iced::Point>),
    Undo,
    Redo,
    Copy,
    Cut,
    Delete,
    Menu(Menu),
    Color(String),
    Apply(Format),
}

#[derive(Default)]
pub(super) struct Toolbar {
    pub history: context::EditHistory,
    pub selection_anchor: Option<iced::Point>,
    pub menu: Menu,
    pub color: Option<String>,
}

impl Toolbar {
    pub fn close(&mut self) {
        self.selection_anchor = None;
        self.menu = Menu::Closed;
    }

    pub fn edit(&mut self, editor: &mut text_editor::Content, action: text_editor::Action) {
        self.close();
        let before = action.is_edit().then(|| self.history.snapshot(editor));
        perform(editor, action);
        if let Some(before) = before {
            self.history.record(before, editor);
        }
    }

    pub fn replace(&mut self, editor: &mut text_editor::Content, text: &str) {
        self.close();
        let before = self.history.snapshot(editor);
        *editor = text_editor::Content::with_text(text);
        self.history.record(before, editor);
    }

    pub fn update(
        &mut self,
        command: Command,
        editor: &mut text_editor::Content,
        id: iced::widget::Id,
    ) -> (bool, iced::Task<Message>) {
        match command {
            Command::SelectionBar(point) => {
                let cursor = editor.cursor();
                self.selection_anchor = point.filter(|_| {
                    cursor.selection.is_some_and(|end| end != cursor.position)
                });
                self.menu = Menu::Closed;
            }
            Command::Undo | Command::Redo => {
                self.close();
                let changed = if matches!(command, Command::Undo) {
                    self.history.undo(editor)
                } else {
                    self.history.redo(editor)
                };
                return (changed, context::focus_editor_task(&id));
            }
            Command::Copy | Command::Cut | Command::Delete => {
                self.close();
                let before =
                    (!matches!(command, Command::Copy)).then(|| self.history.snapshot(editor));
                let (outcome, task) = match command {
                    Command::Copy => context::selection_copy_task(editor, &id),
                    Command::Cut => context::selection_cut_task(editor, &id),
                    _ => context::selection_delete_task(editor, &id),
                };
                if let Some(before) = before {
                    self.history.record(before, editor);
                }
                return (
                    matches!(
                        outcome,
                        context::SelectionActionOutcome::Cut
                            | context::SelectionActionOutcome::Deleted
                    ),
                    task,
                );
            }
            Command::Menu(menu) => {
                if matches!(menu, Menu::Context(_)) {
                    self.selection_anchor = None;
                }
                self.menu = menu;
            }
            Command::Color(value) => self.color = Some(value),
            Command::Apply(format) => {
                if let Format::TextColor([r, g, b]) = format {
                    self.color = Some(format!("#{r:02X}{g:02X}{b:02X}"));
                }
                self.close();
                let before = self.history.snapshot(editor);
                format.apply(editor);
                self.history.record(before, editor);
                return (true, context::focus_editor_task(&id));
            }
        }
        (false, iced::Task::none())
    }
}

fn web_url(url: &str) -> Option<String> {
    reqwest::Url::parse(url)
        .ok()
        .filter(|url| {
            matches!(url.scheme(), "http" | "https")
                && url.has_host()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .map(|url| url.to_string())
}

pub(super) use crate::app::components::markdown_editor::perform_markdown_action as perform;

pub(super) struct Document {
    selection_id: iced::widget::Id,
    pub lines: Vec<Line>,
    pub tasks: Vec<Task>,
}

#[derive(Default, Clone)]
pub(super) struct Line {
    pub image: Option<String>,
    pub spans: Vec<text::Span<'static, String>>,
    pub task: Option<usize>,
    pub prefix: String,
    pub depth: usize,
    pub heading: Option<u8>,
    pub scripts: Vec<Option<Script>>,
    pub cells: Vec<usize>,
    pub header: bool,
    pub quote: bool,
    pub code: bool,
    pub code_language: Option<String>,
    highlight_start: Option<usize>,
}

impl Line {
    // Keep an unmatched delimiter literal. A matching pair can surround several
    // Markdown events, such as a color span containing bold text.
    fn highlight_marker(&mut self, marker: text::Span<'static, String>, script: Option<Script>) {
        if let Some(start) = self.highlight_start.take() {
            self.spans.remove(start);
            self.scripts.remove(start);
            let highlight = marker.background(Color::from_rgba8(255, 205, 36, 0.6)).highlight;
            for span in &mut self.spans[start..] {
                if span.highlight.is_none() {
                    span.highlight = highlight;
                }
            }
        } else {
            self.highlight_start = Some(self.spans.len());
            self.spans.push(marker);
            self.scripts.push(script);
        }
    }
}

pub(super) struct Task {
    pub checked: bool,
    offset: usize,
    parent: Option<usize>,
}

impl Default for Document {
    fn default() -> Self {
        Self { selection_id: iced::widget::Id::unique(), lines: Vec::new(), tasks: Vec::new() }
    }
}

impl Document {
    pub fn plain_lines(&self) -> impl Iterator<Item = String> + '_ {
        self.lines.iter().filter_map(|line| {
            let mut text = String::new();
            let mut start = 0;
            for &end in &line.cells {
                if start != 0 {
                    text.push_str(" · ");
                }
                for span in &line.spans[start..end] {
                    text.push_str(&span.text);
                }
                start = end;
            }
            for span in &line.spans[start..] {
                text.push_str(&span.text);
            }
            text.lines().map(str::trim).find(|s| !s.is_empty()).map(str::to_owned)
        })
    }

    pub fn first_line(&self) -> Option<String> {
        self.plain_lines().next()
    }

    pub fn progress(&self) -> (usize, usize) {
        (self.tasks.iter().filter(|t| t.checked).count(), self.tasks.len())
    }

    fn flush(&mut self, line: &mut Line) {
        if !line.spans.is_empty()
            || !line.cells.is_empty()
            || line.task.is_some()
            || line.image.is_some()
        {
            self.lines.push(std::mem::take(line));
        }
    }

    pub fn parse(source: &str) -> Self {
        let mut document = Self::default();
        let mut line = Line::default();
        let mut lists = Vec::new();
        let mut items: Vec<Option<usize>> = Vec::new();
        let (mut bold, mut italic, mut strike, mut quote) = (0usize, 0usize, 0usize, 0usize);
        let (mut heading, mut block) = (None, false);
        let mut styles = InlineStyles::parse(source);
        let mut in_table = false;
        let mut image_link = None;
        let mut link = None;
        let mut link_depth = 0usize;
        let options =
            Options::ENABLE_TASKLISTS | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TABLES;
        for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
            match event {
                Event::Start(Tag::Image { dest_url, .. }) => {
                    link_depth += 1;
                    if !in_table && let Some(id) = dest_url.strip_prefix(note_files::inline::PREFIX)
                    {
                        document.flush(&mut line);
                        line.image = Some(id.to_owned());
                    } else {
                        image_link = web_url(&dest_url).map(|url| (url, line.spans.len()));
                    }
                }
                Event::End(TagEnd::Image) => {
                    link_depth -= 1;
                    if line.image.is_some() {
                        document.flush(&mut line);
                    } else if let Some((url, start)) = image_link.take()
                        && start == line.spans.len()
                    {
                        line.spans.push(text::Span::new(url.clone()).link(url).underline(true));
                        line.scripts.push(None);
                    }
                }
                Event::InlineHtml(_) if styles.consume_tag(range.start) => {}
                Event::Start(Tag::Heading { level, .. }) => heading = Some(level as u8),
                Event::Start(Tag::Table(_)) => in_table = true,
                Event::End(TagEnd::Table) => in_table = false,
                Event::Start(Tag::TableHead) => line.header = true,
                Event::End(TagEnd::TableCell) => {
                    line.highlight_start = None;
                    line.cells.push(line.spans.len());
                }
                Event::End(TagEnd::TableHead | TagEnd::TableRow) => document.flush(&mut line),
                Event::Start(Tag::BlockQuote(_)) => quote += 1,
                Event::Start(Tag::CodeBlock(kind)) => {
                    block = true;
                    if let pulldown_cmark::CodeBlockKind::Fenced(info) = kind {
                        line.code_language = info.split_whitespace().next().map(str::to_owned);
                    }
                }
                Event::Start(Tag::Strong) => bold += 1,
                Event::Start(Tag::Emphasis) => italic += 1,
                Event::Start(Tag::Strikethrough) => strike += 1,
                Event::Start(Tag::Link { dest_url, .. }) => {
                    link_depth += 1;
                    link = web_url(&dest_url);
                }
                Event::Start(Tag::List(start)) => lists.push(start),
                Event::Start(Tag::Item) => {
                    document.flush(&mut line);
                    items.push(None);
                    line.depth = items.len() - 1;
                    line.prefix = if let Some(Some(number)) = lists.last_mut() {
                        let prefix = format!("{number}.");
                        *number = number.saturating_add(1);
                        prefix
                    } else {
                        "•".to_owned()
                    };
                }
                Event::TaskListMarker(checked) => {
                    let Some(start) = source[range.clone()].find('[') else { continue };
                    let offset = range.start + start + 1;
                    let index = document.tasks.len();
                    let parent = items.iter().rev().flatten().next().copied();
                    document.tasks.push(Task { checked, offset, parent });
                    if let Some(item) = items.last_mut() {
                        *item = Some(index);
                    }
                    line.prefix.clear();
                    line.task = Some(index);
                }
                Event::End(TagEnd::Link) => {
                    link_depth -= 1;
                    link = None;
                }
                Event::End(TagEnd::Strong) => bold -= 1,
                Event::End(TagEnd::Emphasis) => italic -= 1,
                Event::End(TagEnd::Strikethrough) => strike -= 1,
                Event::End(TagEnd::BlockQuote(_)) => quote -= 1,
                Event::End(TagEnd::Heading(_)) => {
                    document.flush(&mut line);
                    heading = None;
                }
                Event::End(TagEnd::CodeBlock) => {
                    document.flush(&mut line);
                    line.code_language = None;
                    block = false;
                }
                Event::End(TagEnd::List(_)) => {
                    lists.pop();
                }
                Event::End(TagEnd::Item) => {
                    document.flush(&mut line);
                    items.pop();
                }
                Event::End(TagEnd::Paragraph) | Event::SoftBreak | Event::HardBreak => {
                    document.flush(&mut line)
                }
                Event::Rule => {
                    line.spans.push(text::Span::new("────────"));
                    line.scripts.push(None);
                    document.flush(&mut line);
                }
                _ => {
                    let (value, code) = match event {
                        Event::Code(value) => (value, true),
                        Event::Text(value) | Event::InlineHtml(value) | Event::Html(value) => {
                            (value, block)
                        }
                        _ => continue,
                    };
                    line.heading = heading;
                    line.quote = quote > 0;
                    line.code = block;
                    line.depth = items.len().saturating_sub(1);
                    let done = line.task.is_some_and(|id| document.tasks[id].checked);
                    let font = Font {
                        weight: if bold > 0 || heading.is_some() || line.header {
                            font::Weight::Bold
                        } else {
                            font::Weight::Normal
                        },
                        style: if italic > 0 || quote > 0 {
                            font::Style::Italic
                        } else {
                            font::Style::Normal
                        },
                        ..Font::DEFAULT
                    };
                    let mut append = |value: &str, marker: bool| {
                        if value.is_empty() {
                            return;
                        }
                        let mut span = text::Span::new(value.to_owned())
                            .font(font)
                            .strikethrough(done || strike > 0);
                        if code && !block && link_depth == 0
                            && let Some(path) = LinkTarget::inline_local_path(value)
                        {
                            span = span.link(path).underline(true);
                        } else if code {
                            span = span.background(Color::BLACK.scale_alpha(0.08));
                        }
                        if let Some(url) =
                            link.as_ref().or_else(|| image_link.as_ref().map(|(url, _)| url))
                        {
                            span = span.link(url.clone()).underline(true);
                        }
                        let script = styles.apply(&mut span);
                        if marker {
                            line.highlight_marker(span, script);
                        } else {
                            line.scripts.push(script);
                            line.spans.push(span);
                        }
                    };
                    let mut rest = value.as_ref();
                    if !code {
                        while let Some((before, tail)) = rest.split_once("==") {
                            append(before, false);
                            append("==", true);
                            rest = tail;
                        }
                    }
                    append(rest, false);
                }
            }
        }
        document.flush(&mut line);
        document
    }
}

pub(super) fn toggle(source: &mut String, index: usize) -> bool {
    let mut tasks = Document::parse(source).tasks;
    let Some(target) = tasks.get(index) else { return false };
    let checked = !target.checked;
    let mut affected = vec![false; tasks.len()];
    affected[index] = true;
    for i in index..tasks.len() {
        if i == index || tasks[i].parent.is_some_and(|p| affected[p]) {
            tasks[i].checked = checked;
            affected[i] = true;
        }
    }
    let mut ancestor = tasks[index].parent;
    while let Some(parent) = ancestor {
        tasks[parent].checked =
            tasks.iter().filter(|t| t.parent == Some(parent)).all(|t| t.checked);
        affected[parent] = true;
        ancestor = tasks[parent].parent;
    }
    for (task, change) in tasks.iter().zip(affected) {
        if change && matches!(source.as_bytes().get(task.offset), Some(b' ' | b'x' | b'X')) {
            source
                .replace_range(task.offset..task.offset + 1, if task.checked { "x" } else { " " });
        }
    }
    true
}
