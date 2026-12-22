use std::path::PathBuf;

use super::AttachmentDropZone;
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, clipboard, layout, mouse, renderer, widget,
};
use iced::{
    Background, Color, Element, Event, Length, Point, Rectangle, Size, Theme, Transformation,
};

#[derive(Debug, Clone, PartialEq, Eq)]
enum TestMessage {
    Outer(PathBuf),
    Inner(PathBuf),
    ChildUpdated,
}

struct DummyClipboard;

impl Clipboard for DummyClipboard {
    fn read(&self, _kind: clipboard::Kind) -> Option<String> {
        None
    }

    fn write(&mut self, _kind: clipboard::Kind, _contents: String) {}
}

#[derive(Default)]
struct RecordingRenderer {
    fills: Vec<Rectangle>,
}

impl iced::advanced::Renderer for RecordingRenderer {
    fn start_layer(&mut self, _bounds: Rectangle) {}
    fn end_layer(&mut self) {}
    fn start_transformation(&mut self, _transformation: Transformation) {}
    fn end_transformation(&mut self) {}

    fn fill_quad(&mut self, quad: renderer::Quad, _background: impl Into<Background>) {
        self.fills.push(quad.bounds);
    }

    fn reset(&mut self, _new_bounds: Rectangle) {
        self.fills.clear();
    }

    fn allocate_image(
        &mut self,
        _handle: &iced::advanced::image::Handle,
        _callback: impl FnOnce(Result<iced::advanced::image::Allocation, iced::advanced::image::Error>)
        + Send
        + 'static,
    ) {
    }
}

struct BoxContent {
    size: Size,
}

impl Widget<TestMessage, Theme, RecordingRenderer> for BoxContent {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size.width), Length::Fixed(self.size.height))
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &RecordingRenderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(self.size)
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut RecordingRenderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        renderer.fill_quad(
            renderer::Quad { bounds: layout.bounds(), ..renderer::Quad::default() },
            Color::BLACK,
        );
    }

    fn update(
        &mut self,
        _tree: &mut widget::Tree,
        _event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &RecordingRenderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, TestMessage>,
        _viewport: &Rectangle,
    ) {
        shell.publish(TestMessage::ChildUpdated);
    }
}

struct OffsetContainer<'a> {
    size: Size,
    offset: Point,
    child: Element<'a, TestMessage, Theme, RecordingRenderer>,
}

impl<'a> Widget<TestMessage, Theme, RecordingRenderer> for OffsetContainer<'a> {
    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&[&self.child]);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size.width), Length::Fixed(self.size.height))
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &RecordingRenderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self.child.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(self.size, vec![child.move_to(self.offset)])
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut RecordingRenderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child_layout,
                cursor,
                viewport,
            );
        }
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &RecordingRenderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, TestMessage>,
        viewport: &Rectangle,
    ) {
        if let Some(child_layout) = layout.children().next() {
            self.child.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child_layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }
}

fn highlight(_theme: &Theme) -> (Color, Color) {
    (Color::WHITE, Color::WHITE)
}

#[test]
fn drop_zone_nested_inner_zone_captures_drop_and_hover_once_within_viewport() {
    let inner_content: Element<'static, TestMessage, Theme, RecordingRenderer> =
        Element::new(BoxContent { size: Size::new(80.0, 40.0) });
    let inner = AttachmentDropZone::new(inner_content, 8.0, TestMessage::Inner, highlight);
    let container = OffsetContainer {
        size: Size::new(200.0, 120.0),
        offset: Point::new(10.0, 10.0),
        child: Element::new(inner),
    };
    let mut outer =
        AttachmentDropZone::new(Element::new(container), 12.0, TestMessage::Outer, highlight);

    let mut tree = widget::Tree::new(&outer as &dyn Widget<TestMessage, Theme, RecordingRenderer>);
    let mut renderer = RecordingRenderer::default();
    let outer_node = outer.layout(
        &mut tree,
        &renderer,
        &layout::Limits::NONE.max_width(200.0).max_height(120.0),
    );
    let viewport = Rectangle::new(Point::ORIGIN, Size::new(200.0, 120.0));
    let mut clipboard = DummyClipboard;

    let mut messages = Vec::new();
    let mut shell = Shell::new(&mut messages);
    outer.update(
        &mut tree,
        &Event::Window(iced::window::Event::FileHovered("/tmp/评论图片.png".into())),
        Layout::new(&outer_node),
        mouse::Cursor::Available(Point::new(25.0, 25.0)),
        &renderer,
        &mut clipboard,
        &mut shell,
        &viewport,
    );
    assert!(shell.is_event_captured());

    outer.draw(
        &tree,
        &mut renderer,
        &Theme::Light,
        &renderer::Style::default(),
        Layout::new(&outer_node),
        mouse::Cursor::Available(Point::new(25.0, 25.0)),
        &viewport,
    );
    let inner_bounds = Rectangle::new(Point::new(10.0, 10.0), Size::new(80.0, 40.0));
    assert_eq!(renderer.fills.len(), 5);
    assert_eq!(renderer.fills[..2], [inner_bounds, inner_bounds]);
    assert_eq!(renderer.fills[2].center(), inner_bounds.center());

    // Moving inside the same window does not require a second FileHovered.
    for (position, target) in [
        (Point::new(220.0, 90.0), None),
        (Point::new(150.0, 90.0), Some(viewport)),
        (Point::new(25.0, 25.0), Some(inner_bounds)),
    ] {
        let cursor = mouse::Cursor::Available(position);
        let mut shell = Shell::new(&mut messages);
        outer.update(
            &mut tree,
            &Event::Mouse(mouse::Event::CursorMoved { position }),
            Layout::new(&outer_node),
            cursor,
            &renderer,
            &mut clipboard,
            &mut shell,
            &viewport,
        );
        assert!(!shell.is_event_captured());
        renderer.fills.clear();
        outer.draw(
            &tree,
            &mut renderer,
            &Theme::Dark,
            &renderer::Style::default(),
            Layout::new(&outer_node),
            cursor,
            &viewport,
        );
        assert_eq!(renderer.fills.get(1).copied(), target);
        assert_eq!(renderer.fills.len(), if target.is_some() { 5 } else { 1 });
    }

    messages.clear();
    let mut shell = Shell::new(&mut messages);
    outer.update(
        &mut tree,
        &Event::Window(iced::window::Event::FileDropped("/tmp/评论图片.png".into())),
        Layout::new(&outer_node),
        mouse::Cursor::Available(Point::new(25.0, 25.0)),
        &renderer,
        &mut clipboard,
        &mut shell,
        &viewport,
    );
    assert!(shell.is_event_captured());
    assert_eq!(
        messages,
        vec![TestMessage::ChildUpdated, TestMessage::Inner("/tmp/评论图片.png".into())]
    );

    messages.clear();
    let mut shell = Shell::new(&mut messages);
    outer.update(
        &mut tree,
        &Event::Window(iced::window::Event::FileDropped("/tmp/正文附件.pdf".into())),
        Layout::new(&outer_node),
        mouse::Cursor::Available(Point::new(150.0, 90.0)),
        &renderer,
        &mut clipboard,
        &mut shell,
        &viewport,
    );
    assert!(shell.is_event_captured());
    assert_eq!(
        messages,
        vec![TestMessage::ChildUpdated, TestMessage::Outer("/tmp/正文附件.pdf".into())]
    );

    let clipped_viewport = Rectangle::new(Point::ORIGIN, Size::new(100.0, 50.0));
    messages.clear();
    let mut shell = Shell::new(&mut messages);
    outer.update(
        &mut tree,
        &Event::Window(iced::window::Event::FileDropped("/tmp/视口外.pdf".into())),
        Layout::new(&outer_node),
        mouse::Cursor::Available(Point::new(150.0, 90.0)),
        &renderer,
        &mut clipboard,
        &mut shell,
        &clipped_viewport,
    );
    assert!(!shell.is_event_captured());
    assert_eq!(messages, vec![TestMessage::ChildUpdated]);
}

#[test]
fn cancelled_drag_does_not_highlight_on_subsequent_mouse_motion() {
    let size = Size::new(100.0, 50.0);
    let mut zone = AttachmentDropZone::new(
        Element::new(BoxContent { size }),
        8.0,
        TestMessage::Outer,
        highlight,
    );
    let mut tree = widget::Tree::new(&zone as &dyn Widget<TestMessage, Theme, RecordingRenderer>);
    let renderer = RecordingRenderer::default();
    let node = zone.layout(&mut tree, &renderer, &layout::Limits::NONE);
    let position = Point::new(20.0, 20.0);
    for (event, expected) in [
        (Event::Window(iced::window::Event::FileHovered("file.png".into())), true),
        (Event::Window(iced::window::Event::FilesHoveredLeft), false),
        (Event::Mouse(mouse::Event::CursorMoved { position }), false),
    ] {
        let mut messages = Vec::new();
        zone.update(
            &mut tree,
            &event,
            Layout::new(&node),
            mouse::Cursor::Available(position),
            &renderer,
            &mut DummyClipboard,
            &mut Shell::new(&mut messages),
            &Rectangle::new(Point::ORIGIN, size),
        );
        assert_eq!(super::contains_hovered_zone(&tree), expected);
        assert_eq!(messages, vec![TestMessage::ChildUpdated]);
    }
}

#[test]
fn paste_routes_attachments_to_innermost_zone_and_text_to_focused_editor() {
    use desktop_task_board::detail::{
        AttachmentPasteTarget as Target, CommentTarget, Event as DetailEvent,
    };
    use widget::Operation;
    use widget::operation::Outcome;

    let mut query = super::FindPasteTarget::default();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(200.0, 120.0));
    assert!(matches!(query.finish(), Outcome::None));
    query.custom(None, bounds, &mut Target::TaskBody);
    assert!(matches!(
        query.finish(),
        Outcome::Some(DetailEvent::PasteAtPointer { target: Target::TaskBody, editor: None })
    ));
    let mut remark = Target::Comment(CommentTarget::Task);
    query.custom(None, bounds, &mut remark);
    assert!(matches!(
        query.finish(),
        Outcome::Some(DetailEvent::PasteAtPointer {
            target: Target::Comment(CommentTarget::Task),
            editor: None
        })
    ));

    struct Focused;
    impl widget::operation::Focusable for Focused {
        fn is_focused(&self) -> bool {
            true
        }
        fn focus(&mut self) {}
        fn unfocus(&mut self) {}
    }

    let reply = CommentTarget::Reply("thread".into());
    let id = reply.editor_id();
    query.editors.push((id.clone(), Target::Comment(reply.clone())));
    query.focusable(Some(&id), bounds, &mut Focused);
    assert!(matches!(
        query.finish(),
        Outcome::Some(DetailEvent::PasteAtPointer {
            target: Target::Comment(CommentTarget::Task),
            editor: Some(Target::Comment(target)),
        }) if target == reply
    ));
    query.hovered = None;
    assert!(matches!(
        query.finish(),
        Outcome::Some(DetailEvent::PasteIntoTarget(Target::Comment(target))) if target == reply
    ));
    query.hovered = Some(remark);
    query.focusable(Some(&widget::Id::new("title")), bounds, &mut Focused);
    assert!(matches!(query.finish(), Outcome::None));
}
