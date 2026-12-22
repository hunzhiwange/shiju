use super::{FragmentId, Geometry, Selection, chat_text_selection_color, fragment_range, ordered};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Layout, Renderer as _, Widget, layout, renderer};
use iced::{Element, Length, Rectangle, Renderer, Size, Theme, mouse};

// This layer follows the image's actual layout without intercepting its click.
pub fn selectable_image<'a, Message: 'a>(
    content: Element<'a, Message>,
    selection: Selection,
    id: FragmentId,
    file: &str,
    label: &str,
) -> Element<'a, Message> {
    let mut geometry = Geometry::new(id, label, Paragraph::default());
    geometry.image = Some(file.into());
    iced::widget::stack![content, Element::new(ImageSelection { selection, geometry })].into()
}

struct ImageSelection {
    selection: Selection,
    geometry: Geometry,
}

impl<Message> Widget<Message, Theme, Renderer> for ImageSelection {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn operate(&mut self, _: &mut Tree, layout: Layout<'_>, _: &Renderer, op: &mut dyn Operation) {
        op.custom(None, layout.bounds(), &mut self.geometry);
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some((a, b)) = self.selection.0.get().range else { return };
        let (start, end) = ordered(a, b);
        if let Some((from, to)) = fragment_range(&self.geometry, start, end)
            && from < to
            && let Some(bounds) = layout.bounds().intersection(viewport)
        {
            renderer.fill_quad(
                renderer::Quad { bounds, ..Default::default() },
                chat_text_selection_color(theme).scale_alpha(0.72),
            );
        }
    }
}
