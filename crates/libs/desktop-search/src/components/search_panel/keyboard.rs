use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer, widget::Tree};
use iced::keyboard::{self, Key, key::Named};
use iced::{Event, Length, Rectangle, Renderer, Size, Theme, mouse};

use super::Message;

pub(super) struct Arrows;

impl Widget<Message, Theme, Renderer> for Arrows {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let Event::Keyboard(keyboard::Event::KeyPressed {
            modified_key: Key::Named(key),
            modifiers,
            text,
            ..
        }) = event
        else {
            return;
        };
        if !modifiers.is_empty()
            || text.as_deref().and_then(|text| text.chars().next()).is_some_and(|c| !c.is_control())
        {
            return;
        }
        let down = match key {
            Named::ArrowUp => false,
            Named::ArrowDown => true,
            _ => return,
        };
        shell.publish(Message::Navigate { down });
        shell.capture_event();
    }
}
