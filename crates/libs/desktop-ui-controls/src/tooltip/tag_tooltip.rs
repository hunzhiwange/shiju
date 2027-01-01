use iced::advanced::{Layout, layout, overlay, renderer, widget::Tree};
use iced::widget::{container, text};
use iced::{Element, Point, Rectangle, Renderer, Size, Theme, mouse};

struct Tip<'a, Message> {
    anchor: Rectangle,
    content: Element<'a, Message>,
    tree: &'a mut Tree,
}

pub fn below<'a, Message: 'a>(
    anchor: Rectangle,
    label: &'a str,
    cache: &'a mut Option<Tree>,
) -> overlay::Element<'a, Message, Theme, Renderer> {
    let content: Element<'_, Message> =
        container(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph))
            .max_width(380)
            .padding([5, 9])
            .style(super::tooltip_dark_style)
            .into();
    // Iced can recreate the overlay between layout and draw. Keep the shaped text.
    let tree = cache.get_or_insert_with(|| Tree::new(&content));
    overlay::Element::new(Box::new(Tip { anchor, content, tree }))
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for Tip<'_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let limits = layout::Limits::new(Size::ZERO, bounds);
        let node = self.content.as_widget_mut().layout(self.tree, renderer, &limits);
        let size = node.size();
        let x = (self.anchor.center_x() - size.width / 2.0)
            .clamp(0.0, (bounds.width - size.width).max(0.0));
        let y = self.anchor.y + self.anchor.height + 3.0;
        node.move_to(Point::new(x, y.min((bounds.height - size.height).max(0.0))))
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
}
