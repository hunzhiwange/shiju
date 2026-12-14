use iced::advanced::{Layout, Widget, layout, mouse, renderer, widget::Tree};
use iced::border::{Border, Radius};
use iced::{Background, Color, Element as IcedElement, Length, Rectangle, Size, Theme};

fn is_dark_theme(theme: &Theme) -> bool {
    let palette = theme.palette();
    palette.background.r + palette.background.g + palette.background.b < 1.5
}

fn divider_line_color(theme: &Theme) -> Color {
    let is_dark = is_dark_theme(theme);
    if is_dark { Color::from_rgb8(60, 60, 60) } else { Color::from_rgba8(226, 226, 226, 1.0) }
}

pub struct HResizeHandle;

impl HResizeHandle {
    pub const HIT_WIDTH: f32 = 6.0;
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for HResizeHandle
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size { width: Length::Fixed(Self::HIT_WIDTH), height: Length::Fill }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(
            Length::Fixed(Self::HIT_WIDTH),
            Length::Fill,
            Size::new(Self::HIT_WIDTH, 0.0),
        );
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _state: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn mouse_interaction(
        &self,
        _state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::Idle
        }
    }
}

impl<'a, Message, Renderer> From<HResizeHandle> for IcedElement<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn from(widget: HResizeHandle) -> Self {
        Self::new(widget)
    }
}

pub struct VResizeHandle;

impl VResizeHandle {
    pub const HIT_HEIGHT: f32 = 8.0;
}

impl<Message, Renderer> Widget<Message, Theme, Renderer> for VResizeHandle
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fixed(Self::HIT_HEIGHT) }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(
            Length::Fill,
            Length::Fixed(Self::HIT_HEIGHT),
            Size::new(0.0, Self::HIT_HEIGHT),
        );
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let line_height = bounds.height.min(1.0);
        let line_offset = (bounds.height - line_height) / 2.0;
        let line_y = bounds.y + line_offset;
        let palette = theme.extended_palette();
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { y: line_y, height: bounds.height - line_offset, ..bounds },
                ..Default::default()
            },
            palette.background.base.color,
        );
        let color = if cursor.is_over(bounds) {
            palette.primary.base.color
        } else {
            divider_line_color(theme)
        };
        renderer.fill_quad(
            renderer::Quad {
                bounds: Rectangle { y: line_y, height: line_height, ..bounds },
                ..Default::default()
            },
            color,
        );
    }

    fn mouse_interaction(
        &self,
        _state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::ResizingVertically
        } else {
            mouse::Interaction::Idle
        }
    }
}

impl<'a, Message, Renderer> From<VResizeHandle> for IcedElement<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn from(widget: VResizeHandle) -> Self {
        Self::new(widget)
    }
}

pub struct TopBorderCover;

impl<Message, Renderer> Widget<Message, Theme, Renderer> for TopBorderCover
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fill }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::new(0.0, 0.0));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();

        let top_strip = Rectangle { x: bounds.x, y: bounds.y, width: bounds.width, height: 1.0 };
        let line_color = divider_line_color(theme);

        renderer.fill_quad(
            renderer::Quad {
                bounds: top_strip,
                border: Border { color: Color::TRANSPARENT, width: 0.0, radius: Radius::from(0.0) },
                ..Default::default()
            },
            Background::Color(line_color),
        );
    }
}

impl<'a, Message, Renderer> From<TopBorderCover> for IcedElement<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn from(widget: TopBorderCover) -> Self {
        Self::new(widget)
    }
}

pub struct SessionPanelRightBorder;

impl<Message, Renderer> Widget<Message, Theme, Renderer> for SessionPanelRightBorder
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fill }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::new(0.0, 0.0));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let line_color = divider_line_color(theme);

        let right_line = Rectangle {
            x: bounds.x + bounds.width - 1.0,
            y: bounds.y,
            width: 1.0,
            height: bounds.height,
        };

        renderer.fill_quad(
            renderer::Quad {
                bounds: right_line,
                border: Border { color: Color::TRANSPARENT, width: 0.0, radius: Radius::from(0.0) },
                ..Default::default()
            },
            Background::Color(line_color),
        );
    }
}

impl<'a, Message, Renderer> From<SessionPanelRightBorder>
    for IcedElement<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn from(widget: SessionPanelRightBorder) -> Self {
        Self::new(widget)
    }
}

pub struct SessionPanelLeftBorder;

impl<Message, Renderer> Widget<Message, Theme, Renderer> for SessionPanelLeftBorder
where
    Renderer: iced::advanced::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fill }
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.resolve(Length::Fill, Length::Fill, Size::new(0.0, 0.0));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _state: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let line_color = divider_line_color(theme);

        let left_line = Rectangle { x: bounds.x, y: bounds.y, width: 1.0, height: bounds.height };

        renderer.fill_quad(
            renderer::Quad {
                bounds: left_line,
                border: Border { color: Color::TRANSPARENT, width: 0.0, radius: Radius::from(0.0) },
                ..Default::default()
            },
            Background::Color(line_color),
        );
    }
}

impl<'a, Message, Renderer> From<SessionPanelLeftBorder>
    for IcedElement<'a, Message, Theme, Renderer>
where
    Renderer: iced::advanced::Renderer,
{
    fn from(widget: SessionPanelLeftBorder) -> Self {
        Self::new(widget)
    }
}
#[cfg(test)]
#[path = "handles_tests.rs"]
mod handles_tests;
