use crate::components::markdown_editor::{PreviewDocument, TaskToggle, selectable_preview};
use desktop_i18n::I18n;
use desktop_ui_controls::selectable_text::markdown_selection::SelectionMessage;
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Scrollable, container, markdown, scrollable};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

pub fn render_preview<'a, Message: SelectionMessage + 'a>(
    source: &'a str,
    document: &'a PreviewDocument,
    i18n: I18n,
    theme: &Theme,
    on_link: impl Fn(markdown::Uri) -> Message + 'a,
    on_path: impl Fn(String) -> Message + 'a,
    on_toggle: Option<impl Fn(TaskToggle) -> Message + 'a>,
) -> Scrollable<'a, Message> {
    let body = selectable_preview(
        document,
        source,
        theme,
        iced::widget::text::LineHeight::default(),
        i18n,
        |_| None,
        on_link,
        on_path,
        on_toggle,
    );
    scrollable(container(body).padding([12, 14]).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .spacing(7)
}

pub struct MarkdownContent<'a, Message> {
    view: Element<'a, Message>,
    slot: usize,
}

impl<'a, Message: 'a> MarkdownContent<'a, Message> {
    pub fn editing(view: Element<'a, Message>) -> Element<'a, Message> {
        Element::new(Self { view, slot: 0 })
    }

    pub fn previewing(view: Element<'a, Message>) -> Element<'a, Message> {
        Element::new(Self { view, slot: 1 })
    }
}

impl<Message> Widget<Message, Theme, Renderer> for MarkdownContent<'_, Message> {
    fn tag(&self) -> tree::Tag {
        struct MarkdownContentTag;
        tree::Tag::of::<MarkdownContentTag>()
    }

    fn children(&self) -> Vec<Tree> {
        let mut children = vec![Tree::empty(), Tree::empty()];
        children[self.slot] = Tree::new(&self.view);
        children
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[self.slot].diff(&self.view);
    }

    fn size(&self) -> Size<Length> {
        self.view.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.view.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.view.as_widget_mut().layout(&mut tree.children[self.slot], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.view.as_widget_mut().operate(
            &mut tree.children[self.slot],
            layout,
            renderer,
            operation,
        );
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
        self.view.as_widget_mut().update(
            &mut tree.children[self.slot],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        self.view.as_widget().draw(
            &tree.children[self.slot],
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
        self.view.as_widget().mouse_interaction(
            &tree.children[self.slot],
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
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.view.as_widget_mut().overlay(
            &mut tree.children[self.slot],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "markdown_content_tests.rs"]
mod tests;
