use std::cell::RefCell;
use std::collections::VecDeque;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use desktop_assets::assets::Icon;
use desktop_chat_tools::state::ManualContextItem;
use iced::advanced::text::Editor;
use iced::widget::text_editor::{self, Action, Content, Cursor, Edit};
use iced::{Element, Theme};
use session_ui_types::CollaborationDraft;

use super::agent_tags::{byte, line_starts, position, selection};
use super::{
    AgentEdit, MentionHighlightSettings, MentionHighlighter, Message, composer_editor_layout,
    mention_format,
};
use crate::input_panel::file_references::{
    file_mentions, file_name, format_reference_location_compact, parse_file_reference,
};

#[cfg(test)]
#[path = "inline_tags_tests.rs"]
mod tests;

const INLINE_VIEW_CACHE_CAPACITY: usize = 8;

#[cfg(test)]
thread_local! {
    static INLINE_CONTENT_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_inline_perf_counters() {
    INLINE_CONTENT_BUILDS.with(|counter| counter.set(0));
    INLINE_VIEW_CACHE.with(|cache| cache.borrow_mut().clear());
}

#[cfg(test)]
pub(crate) fn inline_content_builds() -> usize {
    INLINE_CONTENT_BUILDS.with(std::cell::Cell::get)
}

// Non-breaking spaces give the icon a shaped advance in the same run as the name.
// These are only present in the view. Copy, edits and sends use the source buffer.
pub(super) const SIDE_PADDING: &str = "\u{a0}\u{a0}";
pub(super) const ICON: &str = "\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}";

pub(super) enum FileTags {
    Off,
    Sent { agent_offsets: Vec<usize> },
    Chat { searching: bool, i18n: desktop_i18n::I18n },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextTag {
    pub item: ManualContextItem,
    pub label: String,
    pub byte: usize,
    pub after_cursor: bool,
    pub selected: bool,
}

#[derive(Clone)]
pub(super) enum SpanKind {
    Agent(Icon),
    File(String),
    Context(ManualContextItem),
}

#[derive(Clone)]
pub(super) struct Span {
    pub source: Range<usize>,
    pub display: Range<usize>,
    pub kind: SpanKind,
    pub tip: String,
}

type Style<'a> = dyn Fn(&Theme, text_editor::Status) -> text_editor::Style + 'a;

struct BuiltInlineSpans {
    text: String,
    spans: Vec<Span>,
    caret: Option<usize>,
    selected: Vec<ManualContextItem>,
}

#[derive(Clone, PartialEq, Eq)]
struct InlineCacheKey {
    source_hash: u64,
    source_len: usize,
    cursor_line: usize,
    cursor_col: usize,
    selection_pos: Option<(usize, usize)>,
    tag_context_hash: u64,
}

struct CachedInlineEntry {
    key: InlineCacheKey,
    source: String,
    context: Vec<ContextTag>,
    text: String,
    spans: Vec<Span>,
    highlights: MentionHighlightSettings,
    display_hash: u64,
    spans_hash: u64,
    content: Rc<Content>,
}

thread_local! {
    static INLINE_VIEW_CACHE: RefCell<VecDeque<CachedInlineEntry>> =
        const { RefCell::new(VecDeque::new()) };
}

fn hash_str(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

fn hash_manual_context_item(item: &ManualContextItem, hasher: &mut impl Hasher) {
    match item {
        ManualContextItem::Tool(id) => {
            0u8.hash(hasher);
            id.hash(hasher);
        }
        ManualContextItem::Skill(id) => {
            1u8.hash(hasher);
            id.hash(hasher);
        }
        ManualContextItem::Shiju(id) => {
            2u8.hash(hasher);
            id.hash(hasher);
        }
    }
}

fn hash_spans(spans: &[Span]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    spans.len().hash(&mut hasher);
    for span in spans {
        span.source.start.hash(&mut hasher);
        span.source.end.hash(&mut hasher);
        span.display.start.hash(&mut hasher);
        span.display.end.hash(&mut hasher);
        span.tip.hash(&mut hasher);
        match &span.kind {
            SpanKind::Agent(icon) => {
                0u8.hash(&mut hasher);
                std::mem::discriminant(icon).hash(&mut hasher);
            }
            SpanKind::File(path) => {
                1u8.hash(&mut hasher);
                path.hash(&mut hasher);
            }
            SpanKind::Context(item) => {
                2u8.hash(&mut hasher);
                hash_manual_context_item(item, &mut hasher);
            }
        }
    }
    hasher.finish()
}

fn compute_tag_context_hash(
    source: &str,
    draft: &CollaborationDraft,
    files: &FileTags,
    agent_icon: &impl Fn(&str) -> Icon,
    context: &[ContextTag],
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    match files {
        FileTags::Off => 0u8.hash(&mut hasher),
        FileTags::Sent { agent_offsets } => {
            1u8.hash(&mut hasher);
            agent_offsets.hash(&mut hasher);
        }
        FileTags::Chat { searching, i18n } => {
            2u8.hash(&mut hasher);
            searching.hash(&mut hasher);
            i18n.__("收起").hash(&mut hasher);
            i18n.__("查看更多").hash(&mut hasher);
        }
    }
    context.len().hash(&mut hasher);
    for tag in context {
        hash_manual_context_item(&tag.item, &mut hasher);
        tag.label.hash(&mut hasher);
        tag.byte.hash(&mut hasher);
        tag.after_cursor.hash(&mut hasher);
        tag.selected.hash(&mut hasher);
    }
    let matches_draft = source == draft.body();
    matches_draft.hash(&mut hasher);
    if matches_draft {
        draft.unresolved().len().hash(&mut hasher);
        for range in draft.unresolved() {
            range.start.hash(&mut hasher);
            range.end.hash(&mut hasher);
        }
        draft.mentions().len().hash(&mut hasher);
        for agent in draft.mentions() {
            agent.start.hash(&mut hasher);
            agent.end.hash(&mut hasher);
            agent.key.hash(&mut hasher);
            agent.label.hash(&mut hasher);
            std::mem::discriminant(&agent_icon(&agent.key)).hash(&mut hasher);
            if let Some(target) = draft.workbench().get(&agent.start) {
                use session_ui_types::WorkbenchRuntime;
                match &target.runtime {
                    WorkbenchRuntime::Tui => 1u8.hash(&mut hasher),
                    WorkbenchRuntime::ClientAcp { backend, model } => {
                        2u8.hash(&mut hasher);
                        backend.hash(&mut hasher);
                        model.hash(&mut hasher);
                    }
                    WorkbenchRuntime::NativeAcp { backend, selection } => {
                        3u8.hash(&mut hasher);
                        backend.hash(&mut hasher);
                        if let FileTags::Chat { i18n, .. } = files
                            && let Some(selection) = selection
                        {
                            use crate::input_panel::execution_model_picker::Picker;
                            Picker::saved_native_summary(selection, *i18n).hash(&mut hasher);
                        }
                    }
                }
            } else {
                0u8.hash(&mut hasher);
            }
        }
    }
    hasher.finish()
}

fn build_inline_spans_from_source(
    source: &str,
    selection: Range<usize>,
    draft: Option<&CollaborationDraft>,
    files: &FileTags,
    agent_icon: &impl Fn(&str) -> Icon,
    context: &[ContextTag],
) -> Option<BuiltInlineSpans> {
    if context.is_empty() && !source.contains('@') {
        return None;
    }
    let masked = draft.and_then(|draft| {
        (matches!(files, FileTags::Chat { .. })
            && source == draft.body()
            && (!draft.mentions().is_empty() || !draft.unresolved().is_empty()))
        .then(|| draft.file_scan_body())
    });
    let scan = match files {
        FileTags::Off => "",
        FileTags::Sent { .. } => source,
        FileTags::Chat { .. } => masked.as_deref().unwrap_or(source),
    };
    // Context occupies a boundary in the source, while files and agents replace
    // tokens. Merge them before shaping so clicks and wrapping agree.
    let mut pending = Vec::with_capacity(context.len());
    let mut selected = Vec::new();
    for tag in context {
        if tag.selected {
            selected.push(tag.item.clone());
        }
        let mut at = source.floor_char_boundary(tag.byte.min(source.len()));
        if let Some(draft) = draft
            && source == draft.body()
            && let Some(agent) = draft.mentions().iter().find(|m| m.start < at && at < m.end)
        {
            at = agent.end;
        }
        let tip = match &tag.item {
            ManualContextItem::Tool(id) | ManualContextItem::Skill(id) if id != &tag.label => {
                format!("{} · {id}", tag.label)
            }
            _ => String::new(),
        };
        pending.push((
            at..at,
            SpanKind::Context(tag.item.clone()),
            tag.label.clone(),
            tag.after_cursor,
            tip,
        ));
    }
    if let Some(draft) = draft
        && source == draft.body()
    {
        for agent in draft.mentions() {
            use session_ui_types::WorkbenchRuntime;
            let runtime = draft.workbench().get(&agent.start).map(|t| &t.runtime);
            let (icon, label) = match runtime {
                Some(WorkbenchRuntime::Tui) => (Icon::Terminal, format!("{} · TUI", agent.label)),
                Some(WorkbenchRuntime::ClientAcp { .. } | WorkbenchRuntime::NativeAcp { .. }) => {
                    (agent_icon(&agent.key), format!("{} · ACP", agent.label))
                }
                None => (agent_icon(&agent.key), agent.label.clone()),
            };
            let mut tip = match runtime {
                Some(_) => format!("{label} · {}", agent.key),
                None => String::new(),
            };
            if let FileTags::Chat { i18n, .. } = files {
                use crate::input_panel::execution_model_picker::Picker;
                match runtime {
                    Some(WorkbenchRuntime::ClientAcp { model: Some(model), .. }) => {
                        tip.push('\n');
                        tip.push_str(model);
                    }
                    Some(WorkbenchRuntime::NativeAcp { selection: Some(selection), .. }) => {
                        tip.push('\n');
                        tip.push_str(&Picker::saved_native_summary(selection, *i18n));
                    }
                    _ => {}
                }
            }
            pending.push((agent.start..agent.end, SpanKind::Agent(icon), label, false, tip));
        }
    }
    for (range, path) in file_mentions(scan) {
        // Keep a live query and any partially edited token in the native editor.
        let interior = |p| range.start < p && p < range.end;
        let email = scan[..range.start].ends_with(|c: char| c.is_ascii_alphanumeric())
            && path.contains('.')
            && !path.contains(['/', '\\']);
        if matches!(files, FileTags::Sent { agent_offsets } if agent_offsets.contains(&range.start))
            || interior(selection.start)
            || interior(selection.end)
            || (matches!(files, FileTags::Chat { searching: true, .. })
                && selection.is_empty()
                && selection.end == range.end)
            || email
            || path.contains(['\n', '\r'])
            || source.get(range.clone()) != scan.get(range.clone())
        {
            continue;
        }
        let reference = parse_file_reference(&path);
        let mut name = file_name(&reference.path).to_owned();
        if let Some(location) = reference.location {
            name.push(' ');
            name.push_str(&format_reference_location_compact(location));
        }
        pending.push((range, SpanKind::File(path.clone()), name, false, path));
    }
    if pending.is_empty() {
        return None;
    }
    pending.sort_by_key(|(range, ..)| range.start);
    let mut spans = Vec::with_capacity(pending.len());
    let mut text = String::with_capacity(source.len());
    let mut last = 0;
    let mut caret = None;
    for (mut range, kind, label, after_cursor, tip) in pending {
        // A restored position inside an atomic file belongs at its far edge.
        if range.start < last {
            range = last..last;
        }
        text.push_str(&source[last..range.start]);
        let start = text.len();
        if after_cursor && selection.is_empty() && selection.start == range.start {
            caret = Some(start);
        }
        text.push_str(SIDE_PADDING);
        text.push_str(ICON);
        text.push_str(&label.replace(char::is_whitespace, "\u{a0}"));
        text.push_str(SIDE_PADDING);
        last = range.end;
        spans.push(Span { source: range, display: start..text.len(), kind, tip });
    }
    text.push_str(&source[last..]);
    Some(BuiltInlineSpans { text, spans, caret, selected })
}

pub(super) struct InlineView<'a> {
    pub content: Rc<Content>,
    pub source: String,
    pub text: String,
    pub spans: Vec<Span>,
    pub display_hash: u64,
    pub spans_hash: u64,
    highlights: MentionHighlightSettings,
    style: Rc<Style<'a>>,
}

impl<'a> InlineView<'a> {
    pub fn new(
        content: &Content,
        draft: &CollaborationDraft,
        files: FileTags,
        agent_icon: impl Fn(&str) -> Icon,
        context: Vec<ContextTag>,
        style: Rc<Style<'a>>,
    ) -> Option<Self> {
        let source = content.text();
        if context.is_empty() && !source.contains('@') {
            return None;
        }
        let source_cursor = content.cursor();
        let key = InlineCacheKey {
            source_hash: hash_str(&source),
            source_len: source.len(),
            cursor_line: source_cursor.position.line,
            cursor_col: source_cursor.position.column,
            selection_pos: source_cursor.selection.map(|pos| (pos.line, pos.column)),
            tag_context_hash: compute_tag_context_hash(
                &source,
                draft,
                &files,
                &agent_icon,
                &context,
            ),
        };
        let cached = INLINE_VIEW_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            let pos = cache.iter().position(|entry| {
                entry.key == key && entry.source == source && entry.context == context
            })?;
            let entry = cache.remove(pos)?;
            let view = Self {
                content: Rc::clone(&entry.content),
                source: entry.source.clone(),
                text: entry.text.clone(),
                spans: entry.spans.clone(),
                display_hash: entry.display_hash,
                spans_hash: entry.spans_hash,
                highlights: entry.highlights.clone(),
                style: Rc::clone(&style),
            };
            cache.push_back(entry);
            Some(view)
        });
        if cached.is_some() {
            return cached;
        }

        let (selection, backwards) = selection(&source, source_cursor);
        let BuiltInlineSpans { text, spans, caret, selected } = build_inline_spans_from_source(
            &source,
            selection.clone(),
            Some(draft),
            &files,
            &agent_icon,
            &context,
        )?;
        // File and context names have no @ prefix. Highlight the shaped spans
        // directly, including spaces, punctuation and runtime suffixes.
        let mut lines = line_starts(&text).peekable();
        let mut base = lines.next().unwrap_or_default();
        let mut inline = vec![Vec::new()];
        for span in &spans {
            while lines.peek().is_some_and(|start| *start <= span.display.start) {
                base = lines.next().unwrap();
                inline.push(Vec::new());
            }
            inline.last_mut().unwrap().push(span.display.start - base..span.display.end - base);
        }
        drop(lines);
        let highlights = MentionHighlightSettings { inline: Rc::new(inline) };
        let mut start = display_byte(&spans, selection.start);
        let mut end = display_byte(&spans, selection.end);
        // A run of context labels can be selected even when both source offsets coincide.
        if selection.is_empty() && selected.is_empty() {
            start = caret.unwrap_or(start);
            end = start;
        } else {
            for span in &spans {
                let SpanKind::Context(item) = &span.kind else { continue };
                if span.source.start == selection.start && selected.contains(item) {
                    start = start.min(span.display.start);
                }
                if span.source.start == selection.end
                    && !selected.contains(item)
                    && span.display.start >= start
                {
                    end = end.min(span.display.start);
                }
            }
        }
        let backwards = backwards || (selection.is_empty() && caret == Some(start));
        let start = position(&text, start);
        let end = position(&text, end);
        let (position, anchor) = if backwards { (start, end) } else { (end, start) };
        let display_cursor = Cursor { position, selection: (start != end).then_some(anchor) };
        let display_hash = hash_str(&text);
        let spans_hash = hash_spans(&spans);

        let display_content = INLINE_VIEW_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if let Some(pos) = cache
                .iter()
                .position(|entry| entry.display_hash == display_hash && entry.text == text)
                && let Some(mut existing) = cache.remove(pos)
            {
                if existing.content.cursor() == display_cursor {
                    let reused = Rc::clone(&existing.content);
                    cache.push_back(existing);
                    return Some(reused);
                }
                if let Some(content_mut) = Rc::get_mut(&mut existing.content)
                    && !(display_cursor.selection.is_none()
                        && content_mut.cursor().selection.is_some())
                {
                    content_mut.move_to(display_cursor);
                    let reused = Rc::clone(&existing.content);
                    cache.push_back(existing);
                    return Some(reused);
                }
                cache.push_back(existing);
            }
            None
        });
        let display_content = display_content.unwrap_or_else(|| {
            #[cfg(test)]
            INLINE_CONTENT_BUILDS.with(|counter| counter.set(counter.get().saturating_add(1)));
            let mut display = Content::with_text(&text);
            display.move_to(display_cursor);
            Rc::new(display)
        });

        INLINE_VIEW_CACHE.with(|cache| {
            let mut cache = cache.borrow_mut();
            if cache.len() >= INLINE_VIEW_CACHE_CAPACITY {
                cache.pop_front();
            }
            cache.push_back(CachedInlineEntry {
                key,
                source: source.clone(),
                context,
                text: text.clone(),
                spans: spans.clone(),
                highlights: highlights.clone(),
                display_hash,
                spans_hash,
                content: Rc::clone(&display_content),
            });
        });

        Some(Self {
            content: display_content,
            source,
            text,
            spans,
            display_hash,
            spans_hash,
            highlights,
            style,
        })
    }

    pub fn field(&self) -> Element<'_, Message> {
        composer_editor_layout(iced::widget::text_editor(&self.content))
            .on_action(Message::InputEditorAction)
            .style(move |theme, status| (self.style)(theme, status))
            .highlight_with::<MentionHighlighter>(self.highlights.clone(), mention_format)
            .into()
    }

    pub fn context_to_remove(&self, action: &Action) -> Option<ManualContextItem> {
        let cursor = self.content.cursor();
        if cursor.selection.is_some() {
            return None;
        }
        let at = byte(&self.text, cursor.position);
        self.spans.iter().find_map(|span| {
            let SpanKind::Context(item) = &span.kind else { return None };
            match action {
                Action::Edit(Edit::Backspace) if at == span.display.end => Some(item.clone()),
                Action::Edit(Edit::Delete) if at == span.display.start => Some(item.clone()),
                _ => None,
            }
        })
    }

    pub fn select(&self, range: Range<usize>, delete: bool) -> AgentEdit {
        AgentEdit::InlineCursor {
            cursor: Cursor {
                position: position(&self.source, range.end),
                selection: (!range.is_empty()).then(|| position(&self.source, range.start)),
            },
            delete,
            next: None,
            selected: Vec::new(),
        }
    }

    pub fn action(&self, action: Action, width: f32, font: iced::Font) -> AgentEdit {
        let cursor = self.content.cursor();
        let before = byte(&self.text, cursor.position);
        if let Action::Edit(edit) = &action {
            if cursor.selection.is_none()
                && let Some(file) = self.spans.iter().find(|f| {
                    matches!(f.kind, SpanKind::File(_))
                        && match edit {
                            Edit::Delete => f.display.start == before,
                            Edit::Backspace => f.display.end == before,
                            _ => false,
                        }
                })
            {
                return self.select(file.source.clone(), true);
            }
            return AgentEdit::Action(action);
        }
        if matches!(action, Action::Scroll { .. } | Action::SelectAll) {
            return AgentEdit::Action(action);
        }
        let mut probe = super::agent_tags::layout_probe(&self.text, width, font);
        probe.move_to(cursor);
        probe.perform(action);
        self.map_cursor(before, probe.cursor())
    }

    pub(super) fn drag_from(
        &self,
        anchor: usize,
        point: iced::Point,
        width: f32,
        font: iced::Font,
    ) -> AgentEdit {
        let mut probe = super::agent_tags::layout_probe(&self.text, width, font);
        probe.perform(Action::Click(point));
        let cursor = Cursor {
            position: probe.cursor().position,
            selection: Some(position(&self.text, anchor)),
        };
        self.map_cursor(anchor, cursor)
    }

    fn map_cursor(&self, before: usize, after: Cursor) -> AgentEdit {
        let active = byte(&self.text, after.position);
        let snap = |offset, left| {
            for span in &self.spans {
                if span.display.start < offset && offset < span.display.end {
                    return if left { span.display.start } else { span.display.end };
                }
            }
            offset
        };
        let active = snap(active, active < before);
        let to_source = |offset| {
            let byte = self
                .spans
                .iter()
                .rev()
                .find(|span| span.display.end <= offset)
                .map_or(offset, |span| span.source.end + (offset - span.display.end));
            position(&self.source, byte)
        };
        let position = to_source(active);
        let anchor = after.selection.map(|anchor| snap(byte(&self.text, anchor), false));
        let selection = anchor.map(to_source).filter(|anchor| *anchor != position);
        let mut selected = Vec::new();
        if let Some(anchor) = anchor {
            for span in &self.spans {
                if let SpanKind::Context(item) = &span.kind
                    && active.min(anchor) <= span.display.start
                    && span.display.end <= active.max(anchor)
                {
                    selected.push(item.clone());
                }
            }
        }
        let next = self.spans.iter().find_map(|span| match &span.kind {
            SpanKind::Context(item) if span.display.start == active => Some(item.clone()),
            _ => None,
        });
        AgentEdit::InlineCursor {
            cursor: Cursor { position, selection },
            delete: false,
            next,
            selected,
        }
    }
}

pub(super) fn display_byte(spans: &[Span], offset: usize) -> usize {
    match spans.iter().rev().find(|span| span.source.end <= offset) {
        Some(span) => span.display.end + (offset - span.source.end),
        None => offset,
    }
}

#[derive(Clone, PartialEq)]
pub enum ReferenceLink {
    File(String),
    Skill(String),
}

/// Shape exactly the same labels as the composer. The history widget only
/// emits selections and links, never editor actions.
pub fn sent_references<'a, M: Clone + 'a>(
    body: &str,
    context: Vec<ContextTag>,
    agent_offsets: Vec<usize>,
    theme: &Theme,
    selection: desktop_ui_controls::selectable_text::markdown_selection::Selection,
    on_link: impl Fn(ReferenceLink) -> M + 'a,
) -> Option<Element<'a, M>> {
    use desktop_ui_controls::selectable_text::markdown_selection::{
        FragmentStyle, InlineTag, tagged_fragment,
    };
    let built = build_inline_spans_from_source(
        body,
        0..0,
        None,
        &FileTags::Sent { agent_offsets },
        &desktop_ui_controls::agent_icons::native_default,
        &context,
    )?;
    let mut spans = Vec::new();
    let mut tags = Vec::new();
    let mut last = 0;
    for tag in built.spans {
        if last < tag.display.start {
            spans.push(iced::widget::span(built.text[last..tag.display.start].to_owned()));
        }
        let mut label = iced::widget::span(built.text[tag.display.clone()].to_owned())
            .color(theme.palette().primary);
        let source = match &tag.kind {
            SpanKind::File(path) => {
                label = label.link(ReferenceLink::File(path.clone()));
                body[tag.source].to_owned()
            }
            SpanKind::Context(item) => {
                if let ManualContextItem::Skill(id) = item {
                    label = label.link(ReferenceLink::Skill(id.clone()));
                }
                item.marker()
            }
            SpanKind::Agent(_) => return None,
        };
        last = tag.display.end;
        tags.push(InlineTag {
            span: spans.len(),
            range: tag.display,
            tip: tag.tip,
            source,
            icon: super::agent_tags::tag_icon(&tag.kind),
        });
        spans.push(label);
    }
    if last < built.text.len() {
        spans.push(iced::widget::span(built.text[last..].to_owned()));
    }
    let style = FragmentStyle {
        size: super::CHAT_TEXT_SIZE.0,
        color: Some(desktop_chat_view::message_view::styles::message_body_text_color(theme, true)),
        font: desktop_chat_tools::tool_text_support::chat_text_font(),
        width: iced::Length::Fill,
        align: iced::widget::text::Alignment::Left,
    };
    Some(tagged_fragment(selection, spans, tags, style, on_link))
}
