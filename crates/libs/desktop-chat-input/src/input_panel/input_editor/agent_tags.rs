use std::ops::Range;

use desktop_assets::assets::{self, Icon};
use desktop_chat_tools::state::ManualContextItem;
use desktop_ui_controls::composer_icons::ComposerIcon;
use desktop_ui_controls::tooltip::tag_tooltip;
use iced::advanced::text::{Editor, Renderer as TextRenderer};
use iced::advanced::widget::{Operation, Tree, operation::Focusable, tree};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, input_method, layout, overlay, renderer,
};
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Motion, Position, Selection};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, keyboard, mouse,
};
use session_ui_types::{CollaborationDraft, DraftError};

use super::inline_tags::{ICON, InlineView, SIDE_PADDING, SpanKind};
use super::{CHAT_LINE_HEIGHT, CHAT_LINE_PIXELS, CHAT_PADDING, CHAT_TEXT_SIZE, Message, PlainText, text};

#[derive(Debug, Clone)]
pub enum AgentEditorEvent {
    Chat(Message),
    Edit(AgentEdit),
    OpenFile(String),
    OpenSkill(String),
    RemoveContext(ManualContextItem),
}

#[derive(Debug, Clone)]
pub enum AgentEdit {
    Action(Action),
    Select(Range<usize>),
    InlineCursor {
        cursor: Cursor,
        delete: bool,
        next: Option<ManualContextItem>,
        selected: Vec<ManualContextItem>,
    },
    Undo,
    Redo,
}

pub(super) use desktop_session::session::agent::{cursor_byte as byte, line_starts};

pub(super) fn position(body: &str, offset: usize) -> Position {
    let (line, start) =
        line_starts(body).enumerate().take_while(|(_, i)| *i <= offset).last().unwrap();
    Position { line, column: offset - start }
}

pub(super) fn selection(body: &str, cursor: Cursor) -> (Range<usize>, bool) {
    let active = byte(body, cursor.position);
    let anchor = byte(body, cursor.selection.unwrap_or(cursor.position));
    (active.min(anchor)..active.max(anchor), active < anchor)
}

fn select(draft: &mut CollaborationDraft, range: Range<usize>) -> Result<(), DraftError> {
    let start = draft.byte_to_char(range.start).ok_or(DraftError::InvalidSelection)?;
    let end = draft.byte_to_char(range.end).ok_or(DraftError::InvalidSelection)?;
    draft.select_chars(start..end)
}

/// Also used after choosing a candidate or restoring a session.
pub fn sync_content(draft: &CollaborationDraft, content: &mut Content) {
    sync_cursor(draft, content, false);
}

#[cfg(test)]
thread_local! {
    static CONTENT_REBUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static MEASURE_TAGS_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_perf_counters() {
    CONTENT_REBUILDS.with(|counter| counter.set(0));
    MEASURE_TAGS_CALLS.with(|counter| counter.set(0));
}

#[cfg(test)]
pub(crate) fn content_rebuilds() -> usize {
    CONTENT_REBUILDS.with(std::cell::Cell::get)
}

#[cfg(test)]
pub(crate) fn measure_tags_calls() -> usize {
    MEASURE_TAGS_CALLS.with(std::cell::Cell::get)
}

fn sync_cursor(draft: &CollaborationDraft, content: &mut Content, backwards: bool) {
    let body = draft.body();
    let range = draft.selection_chars();
    let start = position(body, draft.char_to_byte(range.start).unwrap());
    let end = position(body, draft.char_to_byte(range.end).unwrap());
    let (position, anchor) = if backwards { (start, end) } else { (end, start) };
    let cursor = Cursor { position, selection: (start != end).then_some(anchor) };
    // Iced move_to(None) does not clear an existing selection.
    if content.text() != body
        || (cursor.selection.is_none() && content.cursor().selection.is_some())
    {
        #[cfg(test)]
        CONTENT_REBUILDS.with(|counter| counter.set(counter.get().saturating_add(1)));
        *content = Content::with_text(body);
    }
    if content.cursor() != cursor {
        content.move_to(cursor);
    }
}

fn select_motion(
    draft: &mut CollaborationDraft,
    before: Range<usize>,
    mut range: Range<usize>,
    reverse: bool,
    left: bool,
    extending: bool,
) -> Result<(), DraftError> {
    // Shrinking a selection by one glyph must cross the entire tag as well.
    if extending && !range.is_empty() {
        for m in draft.mentions() {
            if reverse
                && before.start == m.start
                && (m.start..m.end).contains(&range.start)
                && range.start > m.start
            {
                range.start = m.end;
            } else if !reverse && before.end == m.end && m.start < range.end && range.end < m.end {
                range.end = m.start;
            }
        }
    }
    if range.is_empty()
        && let Some(m) =
            draft.mentions().iter().find(|m| m.start < range.start && range.start < m.end)
    {
        let edge = if left || range.start < before.start { m.start } else { m.end };
        range = edge..edge;
    }
    select(draft, range)
}

impl AgentEdit {
    /// Clipboard and IME commits both arrive as Paste. Never infer identity from their text.
    pub fn apply(
        self,
        draft: &mut CollaborationDraft,
        content: &mut Content,
    ) -> Result<(), DraftError> {
        if content.text() != draft.body() {
            return Err(DraftError::LostBinding);
        }
        let (before, _) = selection(draft.body(), content.cursor());
        select(draft, before.clone())?;
        let mut backwards = false;
        let result = match self {
            Self::Undo => {
                draft.undo();
                Ok(())
            }
            Self::Redo => {
                draft.redo();
                Ok(())
            }
            Self::Select(range) => {
                if !draft.mentions().iter().any(|m| (m.start..m.end) == range) {
                    return Err(DraftError::InvalidSelection);
                }
                select(draft, range)
            }
            Self::InlineCursor { cursor, delete, .. } => {
                let (range, reverse) = selection(draft.body(), cursor);
                backwards = reverse;
                if delete {
                    let scan = draft.file_scan_body();
                    if !crate::input_panel::file_references::file_mentions(&scan)
                        .any(|(r, _)| r == range)
                    {
                        return Err(DraftError::InvalidSelection);
                    }
                    select(draft, range)?;
                    draft.paste("")
                } else {
                    select_motion(draft, before, range, reverse, false, cursor.selection.is_some())
                }
            }
            Self::Action(Action::Edit(edit)) => {
                let before_body_len = draft.body().len();
                let before_char_count = draft.body().chars().count();
                match edit {
                    Edit::Paste(value) => {
                        let res = draft.paste(&value);
                        if res.is_ok() || matches!(res, Err(DraftError::LostBinding)) {
                            content.perform(Action::Edit(Edit::Paste(value)));
                        }
                        res
                    }
                    Edit::Insert(c) => {
                        let res = draft.paste(c.encode_utf8(&mut [0; 4]));
                        if res.is_ok() || matches!(res, Err(DraftError::LostBinding)) {
                            content.perform(Action::Edit(Edit::Insert(c)));
                        }
                        res
                    }
                    Edit::Enter => {
                        let res = draft.paste("\n");
                        if res.is_ok() || matches!(res, Err(DraftError::LostBinding)) {
                            content.perform(Action::Edit(Edit::Enter));
                        }
                        res
                    }
                    Edit::Backspace => {
                        let res = draft.backspace();
                        let removed_bytes = before_body_len.saturating_sub(draft.body().len());
                        let single_or_selection = if before.is_empty() {
                            before_char_count.saturating_sub(draft.body().chars().count()) <= 1
                        } else {
                            removed_bytes == before.len()
                        };
                        if single_or_selection
                            && (res.is_ok() || matches!(res, Err(DraftError::LostBinding)))
                        {
                            content.perform(Action::Edit(Edit::Backspace));
                        }
                        res
                    }
                    Edit::Delete => {
                        if before.is_empty() {
                            let start = draft.selection_chars().start;
                            let Some(end) = (start + 1..=before_char_count)
                                .find(|&i| draft.char_to_byte(i).is_some())
                            else {
                                return Ok(());
                            };
                            draft.select_chars(start..end)?;
                        }
                        let res = draft.paste("");
                        let removed_bytes = before_body_len.saturating_sub(draft.body().len());
                        let single_or_selection = if before.is_empty() {
                            before_char_count.saturating_sub(draft.body().chars().count()) <= 1
                        } else {
                            removed_bytes == before.len()
                        };
                        if single_or_selection
                            && (res.is_ok() || matches!(res, Err(DraftError::LostBinding)))
                        {
                            content.perform(Action::Edit(Edit::Delete));
                        }
                        res
                    }
                    Edit::Indent | Edit::Unindent => {
                        content.perform(Action::Edit(edit));
                        let result = draft.rebuild(&content.text());
                        let (range, reverse) = selection(draft.body(), content.cursor());
                        backwards = reverse;
                        select(draft, range).and(result)
                    }
                }
            }
            Self::Action(action) => {
                let left = matches!(action, Action::Move(Motion::Left | Motion::WordLeft));
                let extending = matches!(action, Action::Select(_));
                content.perform(action);
                let (range, reverse) = selection(draft.body(), content.cursor());
                backwards = reverse;
                select_motion(draft, before, range, reverse, left, extending)
            }
        };
        // LostBinding can describe an applied edit. Always mirror the authoritative state.
        sync_cursor(draft, content, backwards);
        result
    }
}

pub(crate) struct Tag {
    display: Range<usize>,
    pub(crate) range: Range<usize>,
    pub(crate) parts: Vec<Rectangle>,
    pub(crate) icon: Rectangle,
    kind: SpanKind,
    tip: String,
}

#[cfg(test)]
pub(crate) fn measure(draft: &CollaborationDraft, width: f32, font: iced::Font) -> Vec<Tag> {
    let view = InlineView::new(
        &Content::with_text(draft.body()),
        draft,
        super::inline_tags::FileTags::Off,
        desktop_ui_controls::agent_icons::native_default,
        vec![],
        std::rc::Rc::new(iced::widget::text_editor::default),
    );
    view.as_ref().map_or_else(Vec::new, |view| measure_tags(view, width, font))
}

pub(super) fn layout_probe(
    body: &str,
    width: f32,
    font: iced::Font,
) -> <Renderer as TextRenderer>::Editor {
    // A transient layout probe, sharing the editor's shaping, wrapping and line metrics.
    let mut probe = <Renderer as TextRenderer>::Editor::with_text(body);
    probe.update(
        Size::new(width.max(0.0), f32::INFINITY),
        font,
        CHAT_TEXT_SIZE,
        CHAT_LINE_HEIGHT,
        text::Wrapping::WordOrGlyph,
        &mut PlainText,
    );
    probe
}

fn measure_tags(view: &InlineView<'_>, width: f32, font: iced::Font) -> Vec<Tag> {
    #[cfg(test)]
    MEASURE_TAGS_CALLS.with(|counter| counter.set(counter.get().saturating_add(1)));
    let body = &view.text;
    let mut probe = layout_probe(body, width, font);
    view.spans
        .iter()
        .filter_map(|span| {
            let mut regions = |range: Range<usize>| {
                probe.move_to(Cursor {
                    position: position(body, range.end),
                    selection: Some(position(body, range.start)),
                });
                match probe.selection() {
                    Selection::Range(parts) => parts,
                    Selection::Caret(_) => Vec::new(),
                }
            };
            let start = span.display.start + SIDE_PADDING.len();
            let icon = *regions(start..start + ICON.len()).first()?;
            Some(Tag {
                display: span.display.clone(),
                range: span.source.clone(),
                parts: regions(span.display.clone()),
                icon,
                kind: span.kind.clone(),
                tip: span.tip.clone(),
            })
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn hit(tags: &[Tag], point: Point) -> Option<Range<usize>> {
    tag_at(tags, point).map(|tag| tag.range.clone())
}

fn tag_at(tags: &[Tag], point: Point) -> Option<&Tag> {
    tags.iter().find(|tag| tag.parts.iter().any(|part| part.contains(point)))
}

pub(super) fn decorate<'a>(
    editor: Element<'a, Message>,
    inline: Option<InlineView<'a>>,
) -> Element<'a, AgentEditorEvent> {
    Element::new(Tagged { editor, inline })
}

struct Tagged<'a> {
    editor: Element<'a, Message>,
    inline: Option<InlineView<'a>>,
}

#[derive(Clone, PartialEq, Eq)]
struct TagMeasureKey {
    display_hash: u64,
    display_len: usize,
    spans_hash: u64,
    width_bits: u32,
    font_size_bits: u32,
    font: iced::Font,
}

#[derive(Default)]
struct State {
    tags: Vec<Tag>,
    tags_key: Option<TagMeasureKey>,
    hovered: Option<(usize, usize)>,
    pressed: Option<(usize, Point, bool)>,
    tooltip_tree: Option<Tree>,
    composing: bool,
}

#[derive(Default)]
struct Focus(bool);

impl Operation for Focus {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self);
    }
    fn focusable(&mut self, _: Option<&iced::widget::Id>, _: Rectangle, state: &mut dyn Focusable) {
        self.0 = state.is_focused();
    }
}

enum KeyHandling {
    Forward,
    Composing,
    History(AgentEdit),
}

fn intercept(composing: &mut bool, event: &Event) -> KeyHandling {
    match event {
        Event::InputMethod(input_method::Event::Preedit(value, _)) => {
            *composing = !value.is_empty()
        }
        Event::InputMethod(_) | Event::Window(iced::window::Event::Unfocused) => *composing = false,
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            if *composing {
                return KeyHandling::Composing;
            }
            if let keyboard::Key::Character(key) = key
                && modifiers.command()
                && !modifiers.alt()
                && key.eq_ignore_ascii_case("z")
            {
                return KeyHandling::History(if modifiers.shift() {
                    AgentEdit::Redo
                } else {
                    AgentEdit::Undo
                });
            }
        }
        _ => {}
    }
    KeyHandling::Forward
}

impl Widget<AgentEditorEvent, Theme, Renderer> for Tagged<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.editor)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.editor));
    }
    fn size(&self) -> Size<Length> {
        self.editor.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let mut display = self.inline.as_ref().map(InlineView::field);
        let editor = match &mut display {
            Some(editor) => editor.as_widget_mut(),
            None => self.editor.as_widget_mut(),
        };
        let node = editor.layout(&mut tree.children[0], renderer, limits);
        let state = tree.state.downcast_mut::<State>();
        if let Some(view) = self.inline.as_ref() {
            let width = (node.size().width - CHAT_PADDING.x()).max(0.0);
            let font = renderer.default_font();
            let key = TagMeasureKey {
                display_hash: view.display_hash,
                display_len: view.text.len(),
                spans_hash: view.spans_hash,
                width_bits: width.to_bits(),
                font_size_bits: CHAT_TEXT_SIZE.0.to_bits(),
                font,
            };
            if state.tags_key.as_ref() != Some(&key) {
                state.tags = measure_tags(view, width, font);
                state.tags_key = Some(key);
            }
        } else {
            state.tags.clear();
            state.tags_key = None;
        }
        node
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        op: &mut dyn Operation,
    ) {
        self.editor.as_widget_mut().operate(&mut tree.children[0], layout, renderer, op);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, AgentEditorEvent>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let child = &mut tree.children[0];
        let editor = self.editor.as_widget_mut();
        if matches!(event, Event::Mouse(_) | Event::Window(iced::window::Event::RedrawRequested(_)))
        {
            let hovered = cursor
                .position_in(layout.bounds().shrink(CHAT_PADDING))
                .filter(|_| cursor.is_over(*viewport))
                .and_then(|point| {
                    state.tags.iter().enumerate().find_map(|(index, tag)| {
                        let part = tag.parts.iter().position(|part| part.contains(point))?;
                        Some((index, part))
                    })
                });
            if state.hovered != hovered {
                state.hovered = hovered;
                shell.request_redraw();
            }
        }
        if matches!(
            event,
            Event::InputMethod(_)
                | Event::Keyboard(_)
                | Event::Window(iced::window::Event::Unfocused)
                | Event::Mouse(mouse::Event::ButtonPressed(_))
        ) {
            let mut focus = Focus::default();
            editor.operate(child, layout, renderer, &mut focus);
            if !focus.0 || matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_))) {
                state.composing = false;
            } else {
                match intercept(&mut state.composing, event) {
                    KeyHandling::Forward => {}
                    KeyHandling::Composing => {
                        shell.capture_event();
                        return;
                    }
                    KeyHandling::History(edit) => {
                        shell.publish(AgentEditorEvent::Edit(edit));
                        shell.capture_event();
                        return;
                    }
                }
            }
        }
        let mut messages = Vec::new();
        let mut inner = Shell::new(&mut messages);
        // The native field owns clipboard and key bindings. IME positioning needs
        // the same shaped buffer as layout and draw.
        if let Some(inline) = &self.inline
            && matches!(event, Event::Window(iced::window::Event::RedrawRequested(_)))
        {
            inline
                .field()
                .as_widget_mut()
                .update(child, event, layout, cursor, renderer, clipboard, &mut inner, viewport);
        } else {
            editor.update(child, event, layout, cursor, renderer, clipboard, &mut inner, viewport);
        }
        // Keep native focus/drag tracking, but only follow a link on release.
        // The initial press is also the anchor when dragging across a label.
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = None;
                if let Some((index, _)) = state.hovered
                    && !matches!(state.tags[index].kind, SpanKind::Agent(_))
                    && let Some(point) = cursor.position_in(layout.bounds().shrink(CHAT_PADDING))
                    && !inner.is_empty()
                {
                    state.pressed = Some((index, point, false));
                    if matches!(
                        state.tags[index].kind,
                        SpanKind::File(_) | SpanKind::Context(ManualContextItem::Skill(_))
                    ) {
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let Some((_, origin, dragged)) = &mut state.pressed
                    && !*dragged
                {
                    if cursor.position_in(layout.bounds().shrink(CHAT_PADDING))
                        .is_some_and(|point| origin.distance(point) <= 3.0)
                    {
                        return;
                    }
                    *dragged = true;
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((index, _, false)) = state.pressed.take()
                    && state.hovered.is_some_and(|(hovered, _)| hovered == index)
                {
                    match &state.tags[index].kind {
                        SpanKind::File(path) => shell.publish(AgentEditorEvent::OpenFile(path.clone())),
                        SpanKind::Context(ManualContextItem::Skill(id)) =>
                            shell.publish(AgentEditorEvent::OpenSkill(id.clone())),
                        _ => {}
                    }
                }
            }
            Event::Window(iced::window::Event::Unfocused) => state.pressed = None,
            _ => {}
        }
        shell.merge(inner, |message| match message {
            Message::InputEditorAction(action) => {
                if let Action::Click(point) = &action
                    && let Some(tag) = tag_at(&state.tags, *point)
                    && matches!(tag.kind, SpanKind::Agent(_))
                    && let Some(inline) = &self.inline
                {
                    return AgentEditorEvent::Edit(
                        inline.select(tag.range.end..tag.range.end, false),
                    );
                }
                let edit = if let Some(inline) = &self.inline {
                    if let Some(item) = inline.context_to_remove(&action) {
                        return AgentEditorEvent::RemoveContext(item);
                    }
                    let width = layout.bounds().width - CHAT_PADDING.x();
                    let font = renderer.default_font();
                    if let (Action::Drag(point), Some((index, origin, _))) = (&action, state.pressed)
                        && let Some(span) = state.tags.get(index)
                        && span.display.end <= inline.text.len()
                    {
                        let before = point.y < origin.y - CHAT_LINE_PIXELS / 2.0
                            || ((point.y - origin.y).abs() <= CHAT_LINE_PIXELS / 2.0 && point.x < origin.x);
                        let anchor = if before { span.display.end } else { span.display.start };
                        inline.drag_from(anchor, *point, width, font)
                    } else {
                        inline.action(action, width, font)
                    }
                } else {
                    AgentEdit::Action(action)
                };
                AgentEditorEvent::Edit(edit)
            }
            other => AgentEditorEvent::Chat(other),
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if let Some(point) = cursor.position_in(layout.bounds().shrink(CHAT_PADDING))
            && let Some(tag) = tag_at(&tree.state.downcast_ref::<State>().tags, point)
            && matches!(
                tag.kind,
                SpanKind::File(_) | SpanKind::Context(ManualContextItem::Skill(_))
            )
        {
            return mouse::Interaction::Pointer;
        }
        self.editor.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let display = self.inline.as_ref().map(InlineView::field);
        let editor = display.as_ref().map_or_else(|| self.editor.as_widget(), |e| e.as_widget());
        editor.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        let state = tree.state.downcast_ref::<State>();
        let tags = &state.tags;
        if tags.is_empty() {
            return;
        }
        let bounds = layout.bounds().shrink(CHAT_PADDING);
        let Some(clip) = bounds.intersection(viewport) else { return };
        let offset = bounds.position() - Point::ORIGIN;
        let accent = theme.palette().primary;
        renderer.with_layer(clip, |renderer| {
            for tag in tags {
                use iced::advanced::svg::{Renderer as _, Svg};
                let slot = tag.icon + offset;
                if slot.intersects(&clip) {
                    let icon = tag_icon(&tag.kind);
                    let side = 13.0_f32.min(slot.width);
                    // The visible 16 px text sits slightly below the selection line's center.
                    let text_center_y = slot.center_y() + 1.5;
                    renderer.draw_svg(
                        Svg::new(icon).color(accent),
                        Rectangle {
                            x: slot.x,
                            y: text_center_y - side / 2.0,
                            width: side,
                            height: side,
                        },
                        clip,
                    );
                }
            }
        });
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        _renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, AgentEditorEvent, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<State>();
        let (index, part) = state.hovered?;
        let tag = state.tags.get(index)?;
        if tag.tip.trim().is_empty() {
            return None;
        }
        let bounds = layout.bounds().shrink(CHAT_PADDING);
        let anchor = *tag.parts.get(part)? + (bounds.position() - Point::ORIGIN);
        let visible = (anchor.intersection(&bounds)? + translation).intersection(viewport)?;
        Some(tag_tooltip::below(visible, &tag.tip, &mut state.tooltip_tree))
    }
}


pub(super) fn tag_icon(kind: &SpanKind) -> iced::widget::svg::Handle {
    match kind {
        SpanKind::File(_) => assets::get_icon(Icon::FileText),
        SpanKind::Context(ManualContextItem::Tool(_)) => ComposerIcon::Tools.handle(),
        SpanKind::Context(ManualContextItem::Skill(_)) => ComposerIcon::Skill.handle(),
        SpanKind::Context(ManualContextItem::Shiju(_)) => assets::get_icon(Icon::Star),
        SpanKind::Agent(icon) => assets::get_icon(*icon),
    }
}
