use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use iced::advanced::graphics::text::{Paragraph, cosmic_text::Cursor as TextCursor};
use iced::advanced::text::{self, Paragraph as _, Span};
use iced::advanced::widget::{Operation, Tree, operation, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, overlay, renderer};
use iced::widget::{column, span};
use iced::{
    Color, Element, Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector, font,
    keyboard, mouse,
};

use crate::text_editor_context_menu::{TextContextAction, TextContextEffect};
use desktop_i18n::I18n;
pub trait SelectionMessage: Clone {
    fn none() -> Self;
    fn copy(text: String) -> Self;
    fn context(effect: TextContextEffect) -> Self;
    fn file_menu(_path: String, _point: Point) -> Option<Self> {
        None
    }
    fn selection(session_id: String, message_idx: usize, text_idx: usize, text: Option<String>) -> Self;
}


use super::chat_text_selection_color;
use super::selection_menu::selectable_menu;
use super::markdown_links::LinkTarget;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Position {
    fragment: FragmentId,
    byte: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FragmentId {
    pub section: usize,
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Default)]
pub struct Selection(Rc<Cell<Gesture>>);

#[derive(Clone, Copy, Default)]
struct Gesture {
    range: Option<(Position, Position)>,
    dragged: bool,
}

#[derive(Default)]
struct AreaState {
    owner: (Option<String>, usize, usize),
    gesture: Gesture,
    press: Option<Point>,
    selected: Option<SelectedContent>,
    document: Option<iced::widget::Id>,
    text_menu: TextMenuState,
    readonly_text: Option<String>,
}

#[derive(Default)]
struct TextMenuState {
    tree: Option<Tree>,
    request: Option<(Vector, SelectedContent)>,
    modifiers: keyboard::Modifiers,
}

struct TextMenu<'a> {
    full_text: Option<std::borrow::Cow<'a, str>>,
    i18n: I18n,
    allow_append: bool,
    content: Option<Element<'static, TextContextAction>>,
}

pub fn area<'a, Message: SelectionMessage + 'a>(
    content: Element<'a, Message>,
    selection: Selection,
    session_id: Option<&'a str>,
    has_selection: bool,
    message_idx: usize,
    text_idx: usize,
) -> Element<'a, Message> {
    Element::new(Area {
        media: None,
        content,
        selection,
        chat: Some(ChatOwner { session_id, has_selection, message_idx, text_idx }),
        text_menu: None,
        on_click: None,
    })
}

pub fn read_only_area<'a, Message: SelectionMessage + 'a>(
    content: Element<'a, Message>,
    selection: Selection,
    full_text: impl Into<std::borrow::Cow<'a, str>>,
    i18n: I18n,
    on_click: Option<Message>,
) -> Element<'a, Message> {
    Element::new(Area {
        media: None,
        content,
        selection,
        chat: None,
        text_menu: Some(TextMenu {
            full_text: Some(full_text.into()),
            i18n,
            allow_append: false,
            content: None,
        }),
        on_click,
    })
}

pub fn read_only_block<'a, Message: SelectionMessage + 'a>(
    content: Element<'a, Message>,
    selection: Selection,
    i18n: I18n,
) -> Element<'a, Message> {
    Element::new(Area {
        media: None,
        content,
        selection,
        chat: None,
        text_menu: Some(TextMenu { full_text: None, i18n, allow_append: false, content: None }),
        on_click: None,
    })
}

pub fn selectable_titled_text<'a, Message: SelectionMessage + 'a>(
    title: &'a str,
    body: impl Into<std::borrow::Cow<'a, str>>,
    color: Option<Color>,
    i18n: I18n,
) -> Element<'a, Message> {
    let selection = Selection::default();
    let render = |row, content, size, font| {
        fragment(
            selection.clone(),
            FragmentId { section: 0, row, column: 0 },
            vec![span(content)],
            FragmentStyle { size, color, font, width: Length::Fill, align: text::Alignment::Left },
            |_| Message::none(),
        )
    };
    let full_text = body.into();
    let body = render(1, full_text.clone(), 13.0, Font::DEFAULT);
    let content = if title.trim().is_empty() {
        body
    } else {
        let title = render(0, title.into(), 14.0, Font { weight: font::Weight::Bold, ..Font::DEFAULT });
        column![title, body].spacing(3).into()
    };
    Element::new(Area {
        media: None,
        content,
        selection,
        chat: None,
        text_menu: Some(TextMenu {
            full_text: Some(full_text),
            i18n,
            allow_append: true,
            content: None,
        }),
        on_click: None,
    })
}

pub fn selectable_readonly_text<'a, Message: SelectionMessage + 'a>(
    value: impl Into<std::borrow::Cow<'a, str>>,
    width: Length,
    font: Font,
    highlights: &[std::ops::Range<usize>],
    i18n: I18n,
) -> Element<'a, Message> {
    selectable_readonly_text_with_style(
        value,
        FragmentStyle { size: 13.0, color: None, font, width, align: text::Alignment::Left },
        highlights,
        i18n,
    )
}

pub fn selectable_readonly_text_with_style<'a, Message: SelectionMessage + 'a>(
    value: impl Into<std::borrow::Cow<'a, str>>,
    style: FragmentStyle,
    highlights: &[std::ops::Range<usize>],
    i18n: I18n,
) -> Element<'a, Message> {
    let full_text = value.into();
    let mut spans = Vec::new();
    let mut cursor = 0;
    let slice = |range: std::ops::Range<usize>| match &full_text {
        std::borrow::Cow::Borrowed(text) => std::borrow::Cow::Borrowed(&(*text)[range]),
        std::borrow::Cow::Owned(text) => std::borrow::Cow::Owned(text[range].to_owned()),
    };
    for range in highlights {
        if range.start < cursor || range.is_empty() || full_text.get(range.clone()).is_none() {
            continue;
        }
        if cursor < range.start {
            spans.push(span(slice(cursor..range.start)));
        }
        spans.push(span(slice(range.clone()))
            .background(Color::from_rgb8(255, 229, 139))
            .color(Color::from_rgb8(41, 30, 10)));
        cursor = range.end;
    }
    if cursor < full_text.len() || spans.is_empty() {
        spans.push(span(slice(cursor..full_text.len())));
    }
    let selection = Selection::default();
    let content = fragment(
        selection.clone(),
        FragmentId { section: 0, row: 0, column: 0 },
        spans,
        style,
        |_| Message::none(),
    );
    read_only_area(content, selection, full_text, i18n, None)
}

#[derive(Clone, Default)]
pub struct SelectedContent {
    pub text: String,
    /// Byte ranges of image labels in the plain text and their attachment IDs.
    pub images: Vec<(std::ops::Range<usize>, String)>,
}

impl SelectedContent {
    fn plain(text: String) -> Self {
        Self { text, images: Vec::new() }
    }

    fn has_note_text(&self) -> bool {
        let mut start = 0;
        for (range, _) in &self.images {
            if !self.text[start..range.start].trim().is_empty() {
                return true;
            }
            start = range.end;
        }
        !self.text[start..].trim().is_empty()
    }
}

struct MediaCopy<'a, Message> {
    document: iced::widget::Id,
    copy: Box<dyn Fn(SelectedContent) -> Message + 'a>,
}

pub fn read_only_media_block<'a, Message: SelectionMessage + 'a>(
    content: Element<'a, Message>,
    selection: Selection,
    i18n: I18n,
    document: iced::widget::Id,
    copy: impl Fn(SelectedContent) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(Area {
        media: Some(MediaCopy { document, copy: Box::new(copy) }),
        content,
        selection,
        chat: None,
        text_menu: Some(TextMenu { full_text: None, i18n, allow_append: false, content: None }),
        on_click: None,
    })
}

struct Area<'a, Message> {
    media: Option<MediaCopy<'a, Message>>,
    content: Element<'a, Message>,
    selection: Selection,
    chat: Option<ChatOwner<'a>>,
    text_menu: Option<TextMenu<'a>>,
    on_click: Option<Message>,
}

struct ChatOwner<'a> {
    session_id: Option<&'a str>,
    has_selection: bool,
    message_idx: usize,
    text_idx: usize,
}

impl<Message: SelectionMessage> Widget<Message, Theme, Renderer> for Area<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<AreaState>()
    }

    fn state(&self) -> tree::State {
        let owner = self.chat.as_ref().map(ChatOwner::key).unwrap_or_default();
        tree::State::new(AreaState { owner, ..AreaState::default() })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<AreaState>();
        let document = self.media.as_ref().map(|media| media.document.clone());
        if state.document != document {
            *state = AreaState { document, ..AreaState::default() };
        }
        if let Some(chat) = &self.chat {
            if state.owner.0.as_deref() != chat.session_id
                || state.owner.1 != chat.message_idx
                || state.owner.2 != chat.text_idx
            {
                *state = AreaState { owner: chat.key(), ..AreaState::default() };
            }
            if state.press.is_none() && !chat.has_selection() {
                state.gesture = Gesture::default();
                state.selected = None;
            }
        }
        if let Some(menu) = &self.text_menu
            && !menu.allow_append
            && state.readonly_text.as_deref() != menu.full_text.as_deref()
        {
            *state = AreaState {
                readonly_text: menu.full_text.as_deref().map(str::to_owned),
                ..AreaState::default()
            };
        }
        self.selection.0.set(state.gesture);
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        use mouse::{Button::Left, Event::*};

        let state = tree.state.downcast_mut::<AreaState>();
        let child = &mut tree.children[0];
        let position = cursor.position();
        let mut fragments = Fragments::new(*viewport);
        let is_block = self.text_menu.as_ref().is_some_and(|menu| menu.full_text.is_none());
        let copy_shortcut = matches!(event, Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
            if modifiers.command() && !modifiers.alt()
                && matches!(key.as_ref(), keyboard::Key::Character("c" | "C")));
        if copy_shortcut && let Some(text) = &state.selected {
            if state.text_menu.request.take().is_some() {
                shell.invalidate_layout();
                shell.request_redraw();
            }
            if let Some(media) = &self.media
                && !text.images.is_empty()
            {
                shell.publish((media.copy)(text.clone()));
            } else {
                shell.publish(Message::copy(text.text.clone()));
            }
            shell.capture_event();
            return;
        }

        if let Some(menu) = &mut self.text_menu {
            let menu_state = &mut state.text_menu;
            if let Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) = event {
                menu_state.modifiers = *modifiers;
            }
            let secondary_click =
                matches!(event, Event::Mouse(ButtonPressed(mouse::Button::Right)))
                    || (cfg!(target_os = "macos")
                        && menu_state.modifiers.control()
                        && matches!(event, Event::Mouse(ButtonPressed(Left))));
            let menu_position = if secondary_click {
                viewport.intersection(&layout.bounds()).and_then(|bounds| cursor.position_over(bounds))
            } else {
                None
            };
            if let Some(position) = menu_position {
                let content = if let Some(text) = menu.full_text.as_deref() {
                    Some(
                        state.selected.clone().unwrap_or_else(|| SelectedContent::plain(text.to_owned())),
                    )
                } else {
                    self.content.as_widget_mut().operate(child, layout, renderer, &mut fragments);
                    fragments.text_at(position, state.selected.as_ref().zip(state.gesture.range))
                };
                if let Some(text) = content {
                    menu_state.request = Some((position - layout.position(), text));
                    menu.content = None;
                    menu_state.tree = None;
                    shell.invalidate_layout();
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
            }
        }
        let relevant = match event {
            Event::Mouse(ButtonPressed(Left)) => {
                position.is_some_and(|point| layout.bounds().contains(point))
            }
            Event::Mouse(CursorMoved { .. } | ButtonReleased(Left)) => state.press.is_some(),
            _ => false,
        };
        if relevant {
            self.content.as_widget_mut().operate(child, layout, renderer, &mut fragments);
        }

        match event {
            Event::Mouse(ButtonPressed(Left)) => {
                if state.selected.take().is_some() {
                    if let Some(chat) = &self.chat {
                        chat.publish_selection(shell, None);
                    }
                    shell.request_redraw();
                }
                state.gesture = Gesture::default();
                state.press = None;
                if let Some(point) = position
                    && let Some(position) = fragments.position(point, true)
                {
                    state.press = Some(point);
                    state.gesture.range = Some((position, position));
                }
            }
            Event::Mouse(CursorMoved { .. } | ButtonReleased(Left)) => {
                if let (Some(press), Some(point), Some((anchor, _))) =
                    (state.press, position, state.gesture.range)
                {
                    if state.gesture.dragged || press.distance(point) > 3.0 {
                        state.gesture.dragged = true;
                        if let Some(end) = fragments.position(point, false) {
                            state.gesture.range = Some((anchor, end));
                        }
                        shell.request_redraw();
                    }
                }
            }
            _ => {}
        }
        self.selection.0.set(state.gesture);

        let child_cursor = if is_block
            && state.press.is_some()
            && state.gesture.dragged
            && matches!(event, Event::Mouse(ButtonReleased(Left)))
        {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget_mut().update(
            child,
            event,
            layout,
            child_cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        if matches!(event, Event::Mouse(ButtonReleased(Left))) && state.press.take().is_some() {
            state.selected = state.gesture.range.and_then(|(a, b)| fragments.selected(a, b));
            if state.selected.is_some() {
                if let Some(chat) = &self.chat {
                    chat.publish_selection(shell, state.selected.as_ref().map(|s| s.text.clone()));
                }
                shell.capture_event();
            } else if !state.gesture.dragged
                && !shell.is_event_captured()
                && cursor.is_over(layout.bounds())
                && cursor.is_over(*viewport)
                && let Some(message) = &self.on_click
            {
                shell.publish(message.clone());
                shell.capture_event();
            }
        }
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Message, Theme, Renderer>> {
        let state = &mut tree.state.downcast_mut::<AreaState>().text_menu;
        if let Some(config) = &mut self.text_menu
            && let Some((offset, selected)) = &state.request
        {
            let offset = *offset;
            let media = self.media.as_ref().filter(|_| !selected.images.is_empty());
            let content = config.content.get_or_insert_with(|| {
                selectable_menu(
                    config.i18n,
                    config.allow_append,
                    selected.has_note_text(),
                    media.is_some(),
                    |action| action,
                )
            });
            let tree = state.tree.get_or_insert_with(|| Tree::new(&*content));
            return Some(overlay::Element::new(Box::new(TextMenuOverlay {
                content,
                tree,
                anchor: layout.position() + offset + translation,
                request: &mut state.request,
                dispatch: Box::new(move |action, text, _, shell| {
                    if action == TextContextAction::Copy && let Some(media) = media {
                        shell.publish((media.copy)(text));
                    } else if let Some(effect) = action.dispatch(text.text) {
                        shell.publish(Message::context(effect));
                    }
                }),
            })));
        }
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

type MenuDispatch<'a, Action, Data, Message> =
    Box<dyn FnMut(Action, Data, &mut dyn Clipboard, &mut Shell<'_, Message>) + 'a>;

pub(super) struct TextMenuOverlay<'a, Action, Data, Message> {
    pub(super) dispatch: MenuDispatch<'a, Action, Data, Message>,
    pub(super) content: &'a mut Element<'static, Action>,
    pub(super) tree: &'a mut Tree,
    pub(super) anchor: Point,
    pub(super) request: &'a mut Option<(Vector, Data)>,
}

impl<Action: 'static, Data, Message> overlay::Overlay<Message, Theme, Renderer>
    for TextMenuOverlay<'_, Action, Data, Message>
{
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let node = self.content.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, bounds),
        );
        let size = node.size();
        let x = self.anchor.x.clamp(0.0, (bounds.width - size.width).max(0.0));
        let y = if self.anchor.y + size.height <= bounds.height {
            self.anchor.y
        } else {
            (self.anchor.y - size.height).max(0.0)
        };
        node.move_to(Point::new(x, y))
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        let outside_press = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)))
            && !cursor.is_over(bounds);
        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        );
        if outside_press || escape {
            *self.request = None;
            shell.invalidate_layout();
            shell.request_redraw();
            shell.capture_event();
            return;
        }

        let mut actions = Vec::new();
        let mut menu_shell = Shell::new(&mut actions);
        self.content.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut menu_shell,
            &bounds,
        );
        shell.request_redraw_at(menu_shell.redraw_request());
        if matches!(event, Event::Mouse(_)) && cursor.is_over(bounds) {
            shell.capture_event();
        }
        if let Some(action) = actions.into_iter().next()
            && let Some((_, data)) = self.request.take()
        {
            (self.dispatch)(action, data, clipboard, shell);
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        self.content.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.content
            .as_widget()
            .mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
            .max(mouse::Interaction::Idle)
    }
}

impl ChatOwner<'_> {
    fn key(&self) -> (Option<String>, usize, usize) {
        (self.session_id.map(str::to_owned), self.message_idx, self.text_idx)
    }
    fn has_selection(&self) -> bool { self.has_selection }
    fn publish_selection<Message: SelectionMessage>(&self, shell: &mut Shell<'_, Message>, text: Option<String>) {
        if let Some(session_id) = self.session_id {
            shell.publish(Message::selection(session_id.to_owned(), self.message_idx, self.text_idx, text));
        }
    }
}

#[derive(Clone)]
pub(crate) struct Geometry {
    pub(crate) id: FragmentId,
    text: Arc<str>,
    full_text: Option<Arc<str>>,
    image: Option<Arc<str>>,
    tags: Arc<[InlineTag]>,
    line_starts: Arc<[usize]>,
    paragraph: Paragraph,
}

impl Geometry {
    pub(crate) fn new(id: FragmentId, text: &str, paragraph: Paragraph) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .collect::<Vec<_>>();
        Self {
            id,
            text: text.into(),
            full_text: None,
            image: None,
            tags: Arc::default(),
            line_starts: line_starts.into(),
            paragraph,
        }
    }

    pub(crate) fn with_full_text(mut self, full_text: &str) -> Self {
        if self.text.as_ref() != full_text {
            self.full_text = Some(full_text.into());
        }
        self
    }

    fn text_in_range(&self, from: usize, to: usize) -> Option<std::borrow::Cow<'_, str>> {
        use std::borrow::Cow;
        if from >= to {
            return None;
        }
        if let Some(full_text) = &self.full_text {
            let prefix = self.text.strip_suffix('…').unwrap_or(&self.text).len();
            let end = if to == self.text.len() { full_text.len() } else { to.min(prefix) };
            return full_text.get(from.min(prefix)..end).filter(|text| !text.is_empty()).map(Cow::Borrowed);
        }
        if self.tags.is_empty() {
            return self.text.get(from..to).map(Cow::Borrowed);
        }
        let mut result = String::new();
        let mut last = from;
        for tag in self.tags.iter().filter(|tag| tag.range.start < to && tag.range.end > from) {
            result.push_str(self.text.get(last..tag.range.start.max(last))?);
            result.push_str(&tag.source);
            last = tag.range.end;
        }
        result.push_str(self.text.get(last..last.max(to))?);
        Some(Cow::Owned(result))
    }

    pub(crate) fn draw_selection(
        &self,
        selection: &Selection,
        renderer: &mut Renderer,
        theme: &Theme,
        position: Point,
        viewport: Rectangle,
    ) {
        let Some((a, b)) = selection.0.get().range else { return };
        let (start, end) = ordered(a, b);
        let Some((from, to)) = fragment_range(self, start, end).filter(|(from, to)| from < to)
        else {
            return;
        };
        let from = self.cursor_at(from);
        let to = self.cursor_at(to);
        for run in self.paragraph.buffer().layout_runs() {
            if let Some((x, width)) = run.highlight(from, to) {
                let bounds = Rectangle::new(
                    Point::new(position.x + x, position.y + run.line_top),
                    Size::new(width, run.line_height),
                );
                if let Some(bounds) = bounds.intersection(&viewport) {
                    renderer.fill_quad(
                        renderer::Quad { bounds, ..Default::default() },
                        chat_text_selection_color(theme).scale_alpha(0.72),
                    );
                }
            }
        }
    }

    fn byte_at(&self, point: Point) -> usize {
        if point.y < 0.0 {
            return 0;
        }
        if point.y >= self.paragraph.min_height() {
            return self.text.len();
        }
        self.paragraph
            .buffer()
            .hit(point.x, point.y)
            .and_then(|cursor| self.line_starts.get(cursor.line).map(|start| start + cursor.index))
            .unwrap_or(self.text.len())
            .min(self.text.len())
    }

    fn cursor_at(&self, byte: usize) -> TextCursor {
        let line = self.line_starts.partition_point(|start| *start <= byte).saturating_sub(1);
        TextCursor::new(line, byte - self.line_starts[line])
    }
}

#[doc(hidden)]
pub struct Fragment {
    geometry: Geometry,
    pub bounds: Rectangle,
    visible: Option<Rectangle>,
}

#[doc(hidden)]
pub struct Fragments {
    pub items: Vec<Fragment>,
    clip: Rectangle,
    translation: Vector,
    scroll: Option<(Rectangle, Vector)>,
}

impl Fragments {
    pub fn new(clip: Rectangle) -> Self {
        Self { items: Vec::new(), clip, translation: Vector::ZERO, scroll: None }
    }

    fn text_at(
        &self,
        point: Point,
        selection: Option<(&SelectedContent, (Position, Position))>,
    ) -> Option<SelectedContent> {
        self.items.iter().find_map(|fragment| {
            fragment.visible.filter(|bounds| bounds.contains(point))?;
            let geometry = &fragment.geometry;
            if let Some((selected, (a, b))) = selection {
                let (start, end) = ordered(a, b);
                if geometry.image.is_none()
                    || fragment_range(geometry, start, end).is_some_and(|(from, to)| from < to)
                {
                    return Some(selected.clone());
                }
            }
            let text = geometry.full_text.as_deref().unwrap_or(&geometry.text).to_owned();
            let mut selected = SelectedContent::plain(text);
            if let Some(id) = &geometry.image {
                selected.images.push((0..selected.text.len(), id.to_string()));
            }
            Some(selected)
        })
    }

    fn position(&self, point: Point, inside: bool) -> Option<Position> {
        let fragment = self
            .items
            .iter()
            .filter_map(|fragment| {
                let visible = fragment.visible?;
                let dx = (visible.x - point.x).max(point.x - visible.x - visible.width).max(0.0);
                let dy = (visible.y - point.y).max(point.y - visible.y - visible.height).max(0.0);
                (!inside || dx + dy == 0.0).then_some((fragment, dy * 1000.0 + dx))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))?
            .0;
        let byte = if fragment.geometry.image.is_some() {
            if point.y < fragment.bounds.center_y() { 0 } else { fragment.geometry.text.len() }
        } else {
            fragment.geometry.byte_at(Point::new(point.x - fragment.bounds.x, point.y - fragment.bounds.y))
        };
        Some(Position { fragment: fragment.geometry.id, byte })
    }

    fn selected(&mut self, a: Position, b: Position) -> Option<SelectedContent> {
        let (start, end) = ordered(a, b);
        if start == end {
            return None;
        }
        self.items.sort_by_key(|fragment| fragment.geometry.id);
        let mut result = SelectedContent::default();
        let output = &mut result.text;
        let mut previous: Option<FragmentId> = None;
        for fragment in &self.items {
            let geometry = &fragment.geometry;
            let Some((from, to)) = fragment_range(geometry, start, end) else { continue };
            let Some(text) = geometry.text_in_range(from, to) else { continue };
            if let Some(previous) = previous {
                output.push_str(if previous.section != geometry.id.section {
                    "\n\n"
                } else if previous.row != geometry.id.row {
                    "\n"
                } else {
                    "\t"
                });
            }
            if let Some(id) = &geometry.image {
                result.images.push((output.len()..output.len() + text.len(), id.to_string()));
            }
            output.push_str(&text);
            previous = Some(geometry.id);
        }
        (!output.is_empty()).then_some(result)
    }
}

impl Operation for Fragments {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        if let Some((bounds, translation)) = self.scroll.take() {
            let previous = (self.clip, self.translation);
            self.clip = self.clip.intersection(&(bounds - self.translation)).unwrap_or_default();
            self.translation += translation;
            operate(self);
            (self.clip, self.translation) = previous;
        } else {
            operate(self);
        }
    }

    fn scrollable(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.scroll = Some((bounds, translation));
    }

    fn custom(
        &mut self,
        _id: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn std::any::Any,
    ) {
        if let Some(geometry) = state.downcast_ref::<Geometry>() {
            let bounds = bounds - self.translation;
            self.items.push(Fragment {
                geometry: geometry.clone(),
                bounds,
                visible: bounds.intersection(&self.clip),
            });
        }
    }
}

fn ordered(a: Position, b: Position) -> (Position, Position) {
    (a.min(b), a.max(b))
}

fn fragment_range(geometry: &Geometry, start: Position, end: Position) -> Option<(usize, usize)> {
    let id = geometry.id;
    if id < start.fragment || id > end.fragment {
        return None;
    }
    let from = if id == start.fragment { start.byte } else { 0 };
    let to = if id == end.fragment { end.byte } else { geometry.text.len() };
    let mut from = from.min(geometry.text.len());
    let mut to = to.min(geometry.text.len());
    if from < to {
        for tag in geometry.tags.iter() {
            if tag.range.start < from && from < tag.range.end { from = tag.range.start; }
            if tag.range.start < to && to < tag.range.end { to = tag.range.end; }
        }
    }
    Some((from, to))
}

mod image;
pub use self::image::selectable_image;

pub struct FragmentStyle {
    pub size: f32,
    pub color: Option<Color>,
    pub font: Font,
    pub width: Length,
    pub align: text::Alignment,
}

pub fn fragment<'a, Message: SelectionMessage + 'a>(
    selection: Selection,
    id: FragmentId,
    spans: Vec<Span<'a, LinkTarget>>,
    style: FragmentStyle,
    on_link: impl Fn(LinkTarget) -> Message + 'a,
) -> Element<'a, Message> {
    let mut view = fragment_view(
        selection,
        id,
        spans,
        style,
        text::LineHeight::Relative(1.6),
        text::Wrapping::WordOrGlyph,
        on_link,
    );
    view.on_context = Some(|target, point| match target {
        LinkTarget::File(path) => Message::file_menu(path.clone(), point),
        _ => None,
    });
    Element::new(view)
}

/// A single shaped span that copies as its source token, including a selection
/// that starts or ends inside its label.
pub struct InlineTag {
    pub span: usize,
    pub tip: String,
    pub range: std::ops::Range<usize>,
    pub source: String,
    pub icon: iced::widget::svg::Handle,
}

pub fn tagged_fragment<'a, Message: Clone + 'a, Link: Clone + PartialEq + 'static>(
    selection: Selection,
    spans: Vec<Span<'a, Link>>,
    tags: Vec<InlineTag>,
    style: FragmentStyle,
    on_link: impl Fn(Link) -> Message + 'a,
) -> Element<'a, Message> {
    let mut view = fragment_view(
        selection,
        FragmentId { section: 0, row: 0, column: 0 },
        spans,
        style,
        text::LineHeight::Absolute(iced::Pixels(26.0)),
        text::Wrapping::WordOrGlyph,
        on_link,
    );
    view.tags = tags.into();
    Element::new(view)
}

pub fn fragment_with_layout<'a, Message: Clone + 'a, Link: Clone + PartialEq + 'static>(
    selection: Selection,
    id: FragmentId,
    spans: Vec<Span<'a, Link>>,
    style: FragmentStyle,
    line_height: text::LineHeight,
    wrapping: text::Wrapping,
    on_link: impl Fn(Link) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(fragment_view(selection, id, spans, style, line_height, wrapping, on_link))
}

fn fragment_view<'a, Message: Clone + 'a, Link: Clone + PartialEq + 'static>(
    selection: Selection,
    id: FragmentId,
    spans: Vec<Span<'a, Link>>,
    style: FragmentStyle,
    line_height: text::LineHeight,
    wrapping: text::Wrapping,
    on_link: impl Fn(Link) -> Message + 'a,
) -> FragmentView<'a, Message, Link> {
    let content = iced::widget::rich_text(spans.clone())
        .size(style.size)
        .font(style.font)
        .color_maybe(style.color)
        .width(style.width)
        .align_x(style.align)
        .line_height(line_height)
        .wrapping(wrapping);
    FragmentView {
        selection,
        id,
        spans,
        style,
        line_height,
        wrapping,
        content: content.into(),
        on_link: Box::new(on_link),
        on_context: None,
        tags: Arc::default(),
    }
}

struct FragmentView<'a, Message, Link> {
    selection: Selection,
    id: FragmentId,
    spans: Vec<Span<'a, Link>>,
    style: FragmentStyle,
    line_height: text::LineHeight,
    wrapping: text::Wrapping,
    content: Element<'a, Message>,
    on_link: Box<dyn Fn(Link) -> Message + 'a>,
    on_context: Option<fn(&Link, Point) -> Option<Message>>,
    tags: Arc<[InlineTag]>,
}

struct FragmentState<Link> {
    geometry: Option<Geometry>,
    spans: Vec<Span<'static, Link>>,
    pressed: Option<usize>,
    hovered_tag: Option<(usize, usize)>,
    tooltip_tree: Option<Tree>,
    window_position: Option<Point>,
}

impl<Message: Clone, Link: Clone + PartialEq + 'static> Widget<Message, Theme, Renderer>
    for FragmentView<'_, Message, Link>
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FragmentState<Link>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(FragmentState::<Link> {
            geometry: None,
            spans: Vec::new(),
            pressed: None,
            hovered_tag: None,
            tooltip_tree: None,
            window_position: None,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<FragmentState<Link>>();
        let shape = text::Text {
            content: self.spans.as_slice(),
            bounds: limits.width(self.style.width).max(),
            size: self.style.size.into(),
            line_height: self.line_height,
            font: self.style.font,
            align_x: self.style.align,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: self.wrapping,
        };
        if state.geometry.is_none() || state.spans != self.spans {
            let text: String = self.spans.iter().map(|span| span.text.as_ref()).collect();
            state.geometry = Some(Geometry::new(self.id, &text, Paragraph::with_spans(shape)));
            state.spans = self.spans.iter().cloned().map(Span::to_static).collect();
        } else if let Some(geometry) = &mut state.geometry {
            geometry.id = self.id;
            match geometry.paragraph.compare(shape.with_content(())) {
                text::Difference::None => {}
                text::Difference::Bounds => geometry.paragraph.resize(shape.bounds),
                text::Difference::Shape => geometry.paragraph = Paragraph::with_spans(shape),
            }
        }
        if let Some(geometry) = &mut state.geometry {
            geometry.tags = self.tags.clone();
        }
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(geometry) = tree.state.downcast_mut::<FragmentState<Link>>().geometry.as_mut() {
            operation.custom(None, layout.bounds(), geometry);
        }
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
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
        let state = tree.state.downcast_ref::<FragmentState<Link>>();
        if let Some(geometry) = &state.geometry {
            for tag in &*self.tags {
                use iced::advanced::svg::{Renderer as _, Svg};
                if let Some(slot) = geometry.paragraph.span_bounds(tag.span).first() {
                    let bounds = Rectangle {
                        x: layout.position().x + slot.x + 8.0,
                        y: layout.position().y + slot.center_y() - 5.0,
                        width: 13.0,
                        height: 13.0,
                    };
                    if bounds.intersects(viewport) {
                        renderer.draw_svg(
                            Svg::new(tag.icon.clone()).color(theme.palette().primary),
                            bounds,
                            *viewport,
                        );
                    }
                }
            }
            geometry.draw_selection(&self.selection, renderer, theme, layout.position(), *viewport);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<FragmentState<Link>>();
        if !self.tags.is_empty()
            && matches!(event, Event::Mouse(_) | Event::Window(iced::window::Event::RedrawRequested(_)))
        {
            let hovered = cursor.position_in(layout.bounds())
                .filter(|_| cursor.is_over(*viewport) && !self.selection.0.get().dragged)
                .and_then(|point| {
                    let paragraph = &state.geometry.as_ref()?.paragraph;
                    let index = paragraph.hit_span(point)?;
                    let tag = self.tags.iter().position(|tag| tag.span == index && !tag.tip.is_empty())?;
                    let part = paragraph.span_bounds(index).iter().position(|r| r.contains(point))?;
                    Some((tag, part))
                });
            if state.hovered_tag != hovered {
                state.hovered_tag = hovered;
                shell.request_redraw();
            }
        }
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                state.window_position = Some(*position);
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                if let Some(context) = self.on_context
                    && let Some(index) = self.link_at(state, layout, cursor, viewport)
                    && let Some(link) = &self.spans[index].link
                    && let Some(point) = state.window_position.or_else(|| cursor.position())
                    && let Some(message) = context(link, point)
                {
                    shell.publish(message);
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.pressed = self.link_at(state, layout, cursor, viewport);
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(span) = state.pressed.take()
                    && !self.selection.0.get().dragged
                    && self.link_at(state, layout, cursor, viewport) == Some(span)
                    && let Some(link) = self.spans[span].link.clone()
                {
                    shell.publish((self.on_link)(link));
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        _renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        let state = tree.state.downcast_mut::<FragmentState<Link>>();
        let (index, part) = state.hovered_tag?;
        let tag = self.tags.get(index)?;
        let relative = *state.geometry.as_ref()?.paragraph.span_bounds(tag.span).get(part)?;
        let anchor = relative + (layout.position() - Point::ORIGIN) + translation;
        let visible = anchor.intersection(viewport)?;
        Some(crate::tooltip::tag_tooltip::below(visible, &tag.tip, &mut state.tooltip_tree))
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self
            .link_at(tree.state.downcast_ref::<FragmentState<Link>>(), layout, cursor, viewport)
            .is_some()
        {
            mouse::Interaction::Pointer
        } else if cursor.is_over(layout.bounds()) && cursor.is_over(*viewport) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

impl<Message, Link> FragmentView<'_, Message, Link> {
    fn link_at(
        &self,
        state: &FragmentState<Link>,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) -> Option<usize> {
        if !cursor.is_over(*viewport) {
            return None;
        }
        let point = cursor.position_in(layout.bounds())?;
        let paragraph = &state.geometry.as_ref()?.paragraph;
        let index = paragraph.hit_span(point)?;
        self.spans.get(index)?.link.as_ref()?;
        paragraph.span_bounds(index).iter().any(|bounds| bounds.contains(point)).then_some(index)
    }
}

#[cfg(test)]
mod media_tests;
