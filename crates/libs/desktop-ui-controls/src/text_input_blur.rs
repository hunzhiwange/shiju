use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer, text};
use iced::widget::{TextInput, text_input};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, mouse, window};

pub fn on_blur<'a, Message: Clone + 'a>(
    input: TextInput<'a, Message>,
    message: Message,
) -> Element<'a, Message> {
    Element::new(BlurInput { input: input.into(), message })
}

struct BlurInput<'a, Message> {
    input: Element<'a, Message>,
    message: Message,
}

#[derive(Default)]
struct FocusState {
    focused: bool,
}

fn is_focused(input: &Tree) -> bool {
    input
        .state
        .downcast_ref::<text_input::State<<Renderer as text::Renderer>::Paragraph>>()
        .is_focused()
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for BlurInput<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<FocusState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(FocusState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(self.input.as_widget())]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(self.input.as_widget());
    }

    fn size(&self) -> Size<Length> {
        self.input.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.input.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let input = &mut tree.children[0];
        self.input.as_widget_mut().operate(input, layout, renderer, operation);
        // Operations have no shell. Remember focus until update can report its loss.
        tree.state.downcast_mut::<FocusState>().focused |= is_focused(input);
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
        let input = &mut tree.children[0];
        self.input
            .as_widget_mut()
            .update(input, event, layout, cursor, renderer, clipboard, shell, viewport);
        let focused =
            is_focused(input) && !matches!(event, Event::Window(window::Event::Unfocused));
        let focus = tree.state.downcast_mut::<FocusState>();
        if std::mem::replace(&mut focus.focused, focused) && !focused {
            shell.publish(self.message.clone());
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
        self.input.as_widget().draw(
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
        self.input.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
}
