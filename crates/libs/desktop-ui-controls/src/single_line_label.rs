use crate::selectable_text::markdown_selection::{FragmentId, Geometry, Selection};
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::{Layout, Widget, layout, mouse, overlay, renderer, widget};
use iced::{Color, Element, Font, Length, Pixels, Rectangle, Renderer, Size, Theme, alignment};

type Paragraph = <Renderer as text::Renderer>::Paragraph;

pub type SingleLineLabel = EllipsizedLabel<1>;
pub type TwoLineLabel = EllipsizedLabel<2>;

#[derive(Clone)]
pub struct EllipsizedLabel<const LINES: usize> {
    value: String,
    size: Pixels,
    font: Option<Font>,
    color: Option<Color>,
    width: Length,
    centered: bool,
    overflow_tooltip: bool,
    selection: Option<(Selection, FragmentId)>,
}

impl<const LINES: usize> EllipsizedLabel<LINES> {
    pub fn new(value: String, size: f32) -> Self {
        const LINE_BREAKS: [char; 7] =
            ['\n', '\r', '\x0b', '\x0c', '\u{85}', '\u{2028}', '\u{2029}'];
        let value = if LINES == 1 && value.contains(LINE_BREAKS) {
            value.replace("\r\n", " ").replace(LINE_BREAKS, " ")
        } else {
            value
        };
        Self {
            value,
            size: Pixels(size),
            font: None,
            color: None,
            width: Length::Fill,
            centered: false,
            overflow_tooltip: false,
            selection: None,
        }
    }

    pub fn font(mut self, font: Font) -> Self {
        self.font = Some(font);
        self
    }

    pub fn color_maybe(mut self, color: Option<Color>) -> Self {
        self.color = color;
        self
    }

    pub fn shrink(mut self) -> Self {
        self.width = Length::Shrink;
        self
    }

    pub fn centered(mut self) -> Self {
        self.centered = true;
        self
    }

    pub fn overflow_tooltip(mut self, enabled: bool) -> Self {
        self.overflow_tooltip = enabled;
        self
    }

    pub fn selectable(mut self, selection: Selection, id: FragmentId) -> Self {
        self.selection = Some((selection, id));
        self
    }
}

struct State {
    label: String,
    width: f32,
    size: Pixels,
    font: Font,
    paragraph: Paragraph,
    truncated: bool,
    hovered: bool,
    geometry: Option<Geometry>,
}

impl<Message, const LINES: usize> Widget<Message, Theme, Renderer> for EllipsizedLabel<LINES> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Self>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State {
            label: String::new(),
            width: f32::NAN,
            size: Pixels(0.0),
            font: Font::DEFAULT,
            paragraph: Paragraph::default(),
            truncated: false,
            hovered: false,
            geometry: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let width = limits.max().width;
        let size = self.size;
        let line_height = text::LineHeight::default();
        let height = f32::from(line_height.to_absolute(size)) * LINES as f32;
        let state = tree.state.downcast_mut::<State>();
        let font = self.font.unwrap_or_else(|| renderer.default_font());
        if state.width != width
            || state.size != size
            || state.font != font
            || state.label != self.value
            || state.geometry.is_some() != self.selection.is_some()
        {
            // Measure past the last visible line so overflow is detectable.
            let (bounds, wrapping) = if LINES == 1 {
                (Size::new(f32::INFINITY, height), text::Wrapping::None)
            } else {
                (Size::new(width, f32::INFINITY), text::Wrapping::WordOrGlyph)
            };
            let format = text::Text {
                content: self.value.as_str(),
                bounds,
                size,
                line_height,
                font,
                align_x: text::Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: text::Shaping::Advanced,
                wrapping,
            };
            let fits = |paragraph: &Paragraph| {
                paragraph.min_width() <= width && (LINES == 1 || paragraph.min_height() <= height)
            };
            let full = Paragraph::with_text(format);
            let mut visible = std::borrow::Cow::Borrowed(self.value.as_str());
            state.truncated = !fits(&full);
            state.paragraph = if !state.truncated {
                full
            } else {
                let cuts: Vec<_> = self.value.char_indices().map(|(index, _)| index).collect();
                let mut shortest = Paragraph::with_text(format.with_content("…"));
                if !fits(&shortest) {
                    visible = "".into();
                    shortest = Paragraph::default();
                } else {
                    visible = "…".into();
                    let mut low = 1;
                    let mut high = cuts.len();
                    while low < high {
                        let mid = low + (high - low) / 2;
                        let candidate = format!("{}…", &self.value[..cuts[mid]]);
                        let paragraph =
                            Paragraph::with_text(format.with_content(candidate.as_str()));
                        if fits(&paragraph) {
                            shortest = paragraph;
                            visible = candidate.into();
                            low = mid + 1;
                        } else {
                            high = mid;
                        }
                    }
                }
                shortest
            };
            state.geometry = self.selection.as_ref().map(|(_, id)| {
                Geometry::new(*id, &visible, state.paragraph.clone()).with_full_text(&self.value)
            });
            state.label.clone_from(&self.value);
            state.width = width;
            state.size = size;
            state.font = font;
        }
        if let (Some(geometry), Some((_, id))) = (&mut state.geometry, &self.selection) {
            geometry.id = *id;
        }
        let intrinsic_width =
            if self.width == Length::Shrink { state.paragraph.min_width() } else { width };
        layout::Node::new(limits.resolve(
            self.width,
            Length::Shrink,
            Size::new(intrinsic_width, height),
        ))
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        operation.text(None, layout.bounds(), &self.value);
        let state = tree.state.downcast_mut::<State>();
        let width = state.paragraph.min_width();
        if let Some(geometry) = &mut state.geometry
            && width > 0.0
        {
            let mut bounds = layout.bounds();
            if self.centered {
                bounds.x += (bounds.width - width) / 2.0;
            }
            bounds.width = width.min(bounds.width);
            operation.custom(None, bounds, geometry);
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if let Some(clip) = bounds.intersection(viewport) {
            let state = tree.state.downcast_ref::<State>();
            let paragraph = &state.paragraph;
            let mut position = layout.position();
            if self.centered {
                position.x += (bounds.width - paragraph.min_width()) / 2.0;
            }
            renderer.fill_paragraph(
                paragraph,
                position,
                self.color.unwrap_or(style.text_color),
                clip,
            );
            if let (Some(geometry), Some((selection, _))) = (&state.geometry, &self.selection) {
                geometry.draw_selection(selection, renderer, theme, position, clip);
            }
        }
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if !self.overflow_tooltip
            || !matches!(
                event,
                iced::Event::Mouse(_)
                    | iced::Event::Window(iced::window::Event::RedrawRequested(_))
            )
        {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        let hovered =
            state.truncated && cursor.is_over(*viewport) && cursor.is_over(layout.bounds());
        if state.hovered != hovered {
            state.hovered = hovered;
            shell.invalidate_layout();
            shell.request_redraw();
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        let state = tree.state.downcast_ref::<State>();
        if !self.overflow_tooltip || !state.truncated || !state.hovered {
            return None;
        }
        let content: Element<'_, ()> = iced::widget::container(
            iced::widget::text(self.value.as_str())
                .size(12)
                .shaping(text::Shaping::Advanced)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .padding([6, 10])
        .style(crate::tooltip::tooltip_dark_style)
        .into();
        Some(overlay::Element::new(Box::new(OverflowTooltip {
            anchor: layout.bounds() + translation,
            tree: widget::Tree::new(&content),
            content,
        })))
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.selection.is_some() && cursor.is_over(*viewport) {
            let mut bounds = layout.bounds();
            let width = tree.state.downcast_ref::<State>().paragraph.min_width();
            if self.centered {
                bounds.x += (bounds.width - width) / 2.0;
            }
            bounds.width = width.min(bounds.width);
            if bounds.width > 0.0 && cursor.is_over(bounds) {
                return mouse::Interaction::Text;
            }
        }
        mouse::Interaction::None
    }
}

struct OverflowTooltip<'a> {
    anchor: Rectangle,
    tree: widget::Tree,
    content: Element<'a, ()>,
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for OverflowTooltip<'_> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let bottom = (self.anchor.y - 8.0).max(0.0);
        let limits = layout::Limits::new(Size::ZERO, Size::new(bounds.width, bottom));
        let node = self.content.as_widget_mut().layout(&mut self.tree, renderer, &limits);
        let size = node.size();
        let x = (self.anchor.center_x() - size.width / 2.0)
            .clamp(0.0, (bounds.width - size.width).max(0.0));
        node.move_to(iced::Point::new(x, bottom - size.height))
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
            &self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }
}

impl<Message, const LINES: usize> From<EllipsizedLabel<LINES>> for Element<'_, Message> {
    fn from(label: EllipsizedLabel<LINES>) -> Self {
        Self::new(label)
    }
}

#[cfg(test)]
#[path = "single_line_label_tests.rs"]
mod tests;
