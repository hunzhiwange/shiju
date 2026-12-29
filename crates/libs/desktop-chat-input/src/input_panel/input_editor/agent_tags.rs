use std::ops::Range;

use iced::advanced::text::{Editor, Renderer as TextRenderer};
use iced::advanced::widget::{Operation, Tree, operation::Focusable, tree};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, input_method, layout, renderer,
};
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Motion, Position, Selection};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, keyboard, mouse};
use session_ui_types::{CollaborationDraft, DraftError};

use super::{
    CHAT_LINE_HEIGHT, CHAT_LINE_PIXELS, CHAT_PADDING, CHAT_TEXT_SIZE, Message, PlainText, text,
};

#[derive(Debug, Clone)]
pub enum AgentEditorEvent {
    Chat(Message),
    Edit(AgentEdit),
}

#[derive(Debug, Clone)]
pub enum AgentEdit {
    Action(Action),
    Select(Range<usize>),
    Undo,
    Redo,
}

// Iced's cosmic-text positions use byte columns, even on wrapped lines.
fn line_starts(body: &str) -> impl Iterator<Item = usize> + '_ {
    let mut next = 0;
    std::iter::once(0).chain(std::iter::from_fn(move || {
        let end = next + body[next..].find(['\r', '\n'])?;
        let tail = &body[end..];
        next = end + if tail.starts_with("\r\n") || tail.starts_with("\n\r") { 2 } else { 1 };
        Some(next)
    }))
}

fn byte(body: &str, pos: Position) -> usize {
    line_starts(body).nth(pos.line).unwrap_or(body.len()) + pos.column
}

fn position(body: &str, offset: usize) -> Position {
    let (line, start) =
        line_starts(body).enumerate().take_while(|(_, i)| *i <= offset).last().unwrap();
    Position { line, column: offset - start }
}

fn selection(body: &str, cursor: Cursor) -> (Range<usize>, bool) {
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
        *content = Content::with_text(body);
    }
    if content.cursor() != cursor {
        content.move_to(cursor);
    }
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
            Self::Action(Action::Edit(edit)) => match edit {
                Edit::Paste(value) => draft.paste(&value),
                Edit::Insert(c) => draft.paste(c.encode_utf8(&mut [0; 4])),
                Edit::Enter => draft.paste("\n"),
                Edit::Backspace => draft.backspace(),
                Edit::Delete => {
                    if before.is_empty() {
                        let start = draft.selection_chars().start;
                        let Some(end) = (start + 1..=draft.body().chars().count())
                            .find(|&i| draft.char_to_byte(i).is_some())
                        else {
                            return Ok(());
                        };
                        draft.select_chars(start..end)?;
                    }
                    draft.paste("")
                }
                Edit::Indent | Edit::Unindent => {
                    content.perform(Action::Edit(edit));
                    let result = draft.rebuild(&content.text());
                    let (range, reverse) = selection(draft.body(), content.cursor());
                    backwards = reverse;
                    select(draft, range).and(result)
                }
            },
            Self::Action(action) => {
                let left = matches!(action, Action::Move(Motion::Left | Motion::WordLeft));
                let extending = matches!(action, Action::Select(_));
                content.perform(action);
                let (mut range, reverse) = selection(draft.body(), content.cursor());
                backwards = reverse;
                // Shrinking a selection by one glyph must cross the entire tag as well.
                if extending && !range.is_empty() {
                    for m in draft.mentions() {
                        if reverse
                            && before.start == m.start
                            && (m.start..m.end).contains(&range.start)
                            && range.start > m.start
                        {
                            range.start = m.end;
                        } else if !reverse
                            && before.end == m.end
                            && m.start < range.end
                            && range.end < m.end
                        {
                            range.end = m.start;
                        }
                    }
                }
                if range.is_empty()
                    && let Some(m) = draft
                        .mentions()
                        .iter()
                        .find(|m| m.start < range.start && range.start < m.end)
                {
                    let edge = if left || range.start < before.start { m.start } else { m.end };
                    range = edge..edge;
                }
                select(draft, range)
            }
        };
        // LostBinding can describe an applied edit. Always mirror the authoritative state.
        sync_cursor(draft, content, backwards);
        result
    }
}

pub(crate) fn selected_identity(draft: &CollaborationDraft, content: &Content) -> Option<String> {
    if draft.body() != content.text() {
        return None;
    }
    let (range, _) = selection(draft.body(), content.cursor());
    draft
        .mentions()
        .iter()
        .find(|m| range == (m.start..m.end))
        .map(|m| format!("{} · {}", m.label, m.key))
}

pub(crate) struct Tag {
    pub(crate) range: Range<usize>,
    pub(crate) parts: Vec<Rectangle>,
    pub(crate) icon: Rectangle,
}

pub(crate) fn measure(draft: &CollaborationDraft, width: f32, font: iced::Font) -> Vec<Tag> {
    if draft.mentions().is_empty() {
        return Vec::new();
    }
    let body = draft.body();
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
    draft
        .mentions()
        .iter()
        .filter_map(|m| {
            let anchor = position(body, m.start);
            let mut regions = |end| {
                probe.move_to(Cursor { position: position(body, end), selection: Some(anchor) });
                match probe.selection() {
                    Selection::Range(parts) => parts,
                    Selection::Caret(_) => Vec::new(),
                }
            };
            // Reserve exactly the shaped @ advance. The label stays in the native text run.
            let icon = *regions(m.start + 1).first()?;
            Some(Tag { range: m.start..m.end, parts: regions(m.end), icon })
        })
        .collect()
}

pub(crate) fn hit(tags: &[Tag], point: Point) -> Option<Range<usize>> {
    tags.iter()
        .find(|tag| tag.parts.iter().any(|part| part.contains(point)))
        .map(|tag| tag.range.clone())
}

pub(super) fn decorate<'a>(
    editor: Element<'a, Message>,
    draft: &'a CollaborationDraft,
    content: &'a Content,
) -> Element<'a, AgentEditorEvent> {
    Element::new(Tagged { editor, draft, content })
}

struct Tagged<'a> {
    editor: Element<'a, Message>,
    draft: &'a CollaborationDraft,
    content: &'a Content,
}

#[derive(Default)]
struct State {
    tags: Vec<Tag>,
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
        let node = self.editor.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let state = tree.state.downcast_mut::<State>();
        state.tags = if self.content.text() == self.draft.body() {
            measure(self.draft, node.size().width - CHAT_PADDING.x(), renderer.default_font())
        } else {
            Vec::new()
        };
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
        editor.update(child, event, layout, cursor, renderer, clipboard, &mut inner, viewport);
        shell.merge(inner, |message| match message {
            Message::InputEditorAction(action) => {
                let range = match &action {
                    Action::Click(point) => hit(&state.tags, *point),
                    _ => None,
                };
                AgentEditorEvent::Edit(
                    range.map(AgentEdit::Select).unwrap_or(AgentEdit::Action(action)),
                )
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
        self.editor.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let tags = &tree.state.downcast_ref::<State>().tags;
        if tags.is_empty() {
            return;
        }
        let bounds = layout.bounds().shrink(CHAT_PADDING);
        let Some(clip) = bounds.intersection(viewport) else { return };
        let offset = bounds.position() - Point::ORIGIN;
        let accent = theme.extended_palette().primary.strong;
        renderer.with_layer(clip, |renderer| {
            let mut paint = |rect: Rectangle, radius: f32, color: iced::Color| {
                let bounds = rect + offset;
                if bounds.intersects(&clip) {
                    renderer.fill_quad(
                        renderer::Quad {
                            bounds,
                            border: iced::border::rounded(radius),
                            ..Default::default()
                        },
                        color,
                    );
                }
            };
            for tag in tags {
                for part in &tag.parts {
                    paint(part.shrink([2.0, 0.0]), 6.0, accent.color.scale_alpha(0.16));
                }
                let slot = tag.icon;
                let unit = (slot.width - 2.0).min(CHAT_LINE_PIXELS - 6.0);
                if unit <= 0.0 {
                    continue;
                }
                // Leave the leading caret pixel and a gap before the name.
                let shape = |x: f32, y: f32, w: f32, h: f32| Rectangle {
                    x: slot.center_x() + x * unit,
                    y: slot.center_y() + y * unit,
                    width: w * unit,
                    height: h * unit,
                };
                paint(slot.shrink([2.0, 1.0]), 3.0, accent.color);
                paint(shape(-0.18, -0.39, 0.36, 0.36), unit, accent.text);
                paint(shape(-0.34, 0.04, 0.68, 0.33), unit * 0.15, accent.text);
            }
        });
    }
}
