use super::MarkdownContent;
use crate::components::editor::Editor;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Operation, Tree, operation};
use iced::advanced::{Layout, layout};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Id, Space, scrollable};
use iced::{Element, Font, Length, Rectangle, Renderer, Size, Vector};

#[derive(Default)]
struct ScrollOffsets(Vec<Vector>);

impl Operation for ScrollOffsets {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        _bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn operation::Scrollable,
    ) {
        self.0.push(translation);
    }
}

#[test]
fn switching_markdown_views_keeps_the_editing_scroll_offsets() {
    let renderer = iced::futures::executor::block_on(Renderer::new(
        Font::DEFAULT,
        14.0.into(),
        Some("tiny-skia"),
    ))
    .expect("headless renderer");
    let id = Id::unique();
    let scroll_view = || {
        scrollable(Space::new().width(1000).height(1000))
            .id(id.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .direction(Direction::Both { vertical: Scrollbar::new(), horizontal: Scrollbar::new() })
    };
    let edit_view = || MarkdownContent::editing(scroll_view().into());
    let mut tree = Tree::new(edit_view());
    let scroll_state = |view: &mut Element<'_, ()>, tree: &mut Tree, offset| {
        let size = Size::new(300.0, 200.0);
        let layout =
            view.as_widget_mut().layout(tree, &renderer, &layout::Limits::new(Size::ZERO, size));
        let layout = Layout::new(&layout);
        if let Some(offset) = offset {
            view.as_widget_mut().operate(
                tree,
                layout,
                &renderer,
                &mut operation::scrollable::scroll_to(id.clone(), offset),
            );
        }
        let mut offsets = ScrollOffsets::default();
        view.as_widget_mut().operate(tree, layout, &renderer, &mut offsets);
        offsets.0
    };

    let editor_offset = Vector::new(37.0, 594.0);
    let mut editing = edit_view();
    assert_eq!(
        scroll_state(
            &mut editing,
            &mut tree,
            Some(operation::scrollable::AbsoluteOffset {
                x: Some(editor_offset.x),
                y: Some(editor_offset.y),
            }),
        ),
        [editor_offset],
    );

    let mut preview = MarkdownContent::previewing(scroll_view().into());
    tree.diff(&preview);
    assert_eq!(scroll_state(&mut preview, &mut tree, None), [Vector::ZERO]);
    scroll_state(
        &mut preview,
        &mut tree,
        Some(operation::scrollable::AbsoluteOffset { x: Some(0.0), y: Some(200.0) }),
    );

    let mut editing = edit_view();
    tree.diff(&editing);
    assert_eq!(scroll_state(&mut editing, &mut tree, None), [editor_offset]);
}

#[test]
fn markdown_preview_uses_unsaved_source_and_keeps_undo_history() {
    let mut editor = Editor::new("", "MD");
    let _ = editor.inner.update(&iced_code_editor::Message::Paste("# 标题".into()));
    editor.toggle_markdown_preview();
    let (source, document) = editor.markdown_preview().expect("preview");
    assert_eq!(source, "# 标题");
    assert!(!document.is_empty());

    editor.toggle_markdown_preview();
    assert!(editor.markdown_preview().is_none());
    let _ = editor.inner.update(&iced_code_editor::Message::Undo);
    assert!(editor.content().is_empty());
}

#[test]
fn task_toggle_updates_preview_and_can_be_undone_in_source() {
    use crate::components::markdown_editor::TaskToggle;

    let source = "标题\n\n- [ ] 任务";
    let mut editor = Editor::new(source, "md");
    let toggle = TaskToggle { index: 0, checked: true };
    assert!(!editor.toggle_markdown_task(toggle));
    editor.toggle_markdown_preview();
    assert!(editor.toggle_markdown_task(toggle));
    assert_eq!(editor.markdown_preview().unwrap().0, "标题\n\n- [x] 任务");
    assert_eq!(editor.content(), editor.markdown_preview().unwrap().0);
    editor.close_markdown_preview();
    let _ = editor.inner.update(&iced_code_editor::Message::Undo);
    assert_eq!(editor.content(), source);
}
