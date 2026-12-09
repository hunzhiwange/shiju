//! Adds keyboard focus to the existing Iced composer button and picker rows.
use iced::advanced::widget::operation::{
    Focusable, Scrollable, focusable, scrollable::AbsoluteOffset,
};
use iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer, widget,
};
use iced::keyboard::{self, Key, key::Named};
use iced::{Border, Color, Element, Event, Length, Rectangle, Size, Task, Theme, Vector};

type KeyAction<'a, Message> = dyn Fn(Named) -> Option<Message> + 'a;

pub(super) fn id(picker: &str, target: &str) -> widget::Id {
    widget::Id::from(format!("{picker}:execution-model:{target}"))
}

pub(super) fn focus<Message>(id: widget::Id) -> Task<Message> {
    iced::widget::operation::focus(id)
}

pub(super) fn unfocus<Message: iced::advanced::graphics::futures::MaybeSend + 'static>(id: widget::Id) -> Task<Message> {
    struct Unfocus(widget::Id);

    impl widget::Operation for Unfocus {
        fn focusable(&mut self, id: Option<&widget::Id>, _: Rectangle, state: &mut dyn Focusable) {
            if id == Some(&self.0) {
                state.unfocus();
            }
        }

        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
            operate(self);
        }
    }

    widget::operate(Unfocus(id)).discard()
}

pub(super) fn activate(key: Named) -> bool {
    matches!(key, Named::Enter | Named::Space)
}

struct State {
    focused: bool,
    id: Option<widget::Id>,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
    }
}

pub(super) struct Focus<'a, Message> {
    content: Element<'a, Message>,
    target: Option<(widget::Id, Box<KeyAction<'a, Message>>)>,
}

impl<'a, Message: 'a> Focus<'a, Message> {
    pub(super) fn target(
        content: Element<'a, Message>,
        id: widget::Id,
        on_key: impl Fn(Named) -> Option<Message> + 'a,
    ) -> Element<'a, Message> {
        Element::new(Self { content, target: Some((id, Box::new(on_key))) })
    }

    pub(super) fn scope(content: Element<'a, Message>) -> Element<'a, Message> {
        Element::new(Self { content, target: None })
    }
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Focus<'_, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State {
            focused: false,
            id: self.target.as_ref().map(|(id, _)| id.clone()),
        })
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        let id = self.target.as_ref().map(|(id, _)| id);
        let state = tree.state.downcast_mut::<State>();
        if state.id.as_ref() != id {
            state.id = id.cloned();
            state.focused = false;
        }
        tree.children[0].diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if let Some((id, _)) = &self.target {
            operation.focusable(Some(id), layout.bounds(), tree.state.downcast_mut::<State>());
        }
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modifiers,
            repeat,
            ..
        }) = event
        {
            if let Some((_, on_key)) = &self.target {
                if tree.state.downcast_ref::<State>().is_focused()
                    && (!repeat || !activate(*key))
                    && let Some(action) = on_key(*key)
                {
                    shell.publish(action);
                    shell.capture_event();
                    return;
                }
            } else if *key == Named::Tab {
                // Operate on this popup alone so Tab cannot focus the underlying form.
                let child = &mut tree.children[0];
                let mut apply = |operation: &mut dyn widget::Operation| {
                    self.content.as_widget_mut().operate(child, layout, renderer, operation);
                };
                // The standard operation clears focus at the end; a second pass wraps.
                for _ in 0..2 {
                    let mut next: Box<dyn widget::Operation> = if modifiers.shift() {
                        Box::new(focusable::focus_previous::<()>())
                    } else {
                        Box::new(focusable::focus_next::<()>())
                    };
                    apply(next.as_mut());
                    if let widget::operation::Outcome::Chain(mut operation) = next.finish() {
                        apply(operation.as_mut());
                    }
                    let mut focused = FocusedBounds(None);
                    apply(&mut focused);
                    if let Some(bounds) = focused.0 {
                        apply(&mut Reveal(bounds));
                        break;
                    }
                }
                shell.capture_event();
                shell.request_redraw();
                return;
            }
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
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
        if self.target.is_some() && tree.state.downcast_ref::<State>().is_focused() {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border::default().color(theme.palette().primary).width(1.0).rounded(7),
                    ..renderer::Quad::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Message, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

struct FocusedBounds(Option<Rectangle>);

impl widget::Operation for FocusedBounds {
    fn focusable(&mut self, _: Option<&widget::Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if state.is_focused() {
            self.0 = Some(bounds);
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
        operate(self);
    }
}

struct Reveal(Rectangle);

impl widget::Operation for Reveal {
    fn scrollable(
        &mut self,
        _: Option<&widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if !content.contains(self.0.center()) {
            return;
        }
        let top = self.0.y - translation.y;
        let bottom = top + self.0.height;
        let delta = if top < bounds.y {
            top - bounds.y
        } else {
            (bottom - bounds.y - bounds.height).max(0.0)
        };
        if delta != 0.0 {
            state.scroll_by(AbsoluteOffset { x: 0.0, y: delta }, bounds, content);
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn widget::Operation)) {
        operate(self);
    }
}
