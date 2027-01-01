pub use desktop_editor::components::markdown_editor::*;

use crate::app::Message;
use desktop_ui_controls::overlays::PointBelowOverlay;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::widget::{Space, container, stack};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, keyboard, mouse};

pub(crate) fn selection_bar<'a>(
    field: Element<'a, Message>,
    anchor: Option<Point>,
    context: bool,
    tools: impl FnOnce() -> Element<'a, Message>,
    change: impl Fn(Option<Point>) -> Message + 'a,
) -> Element<'a, Message> {
    let close = change(None);
    let observer = SelectionObserver { visible: anchor.is_some(), change };
    let field = stack![field, Element::new(observer)];
    let panel: Element<'a, Message> = if anchor.is_some() {
        container(tools())
            .width(236)
            .padding(6)
            .style(super::system_settings_common::settings_modal_card_style)
            .into()
    } else {
        Space::new().into()
    };
    // Center eight 28px buttons with 6px padding, leaving the selected line visible.
    let mut point = anchor.unwrap_or(Point::ORIGIN);
    point.x -= 118.0;
    let above = if context { 135.0 } else { 66.0 };
    point.y += if point.y >= above { -above } else { 26.0 };
    PointBelowOverlay::new(field, panel)
        .show(anchor.is_some())
        .anchor(point)
        .snap_within_target_bounds(true)
        .close_on_target_click(true)
        .capture_outside_click(false)
        .on_close(close.clone())
        .on_key_press(move |key, _| {
            matches!(key, keyboard::Key::Named(keyboard::key::Named::Escape)).then(|| close.clone())
        })
        .into()
}

struct SelectionObserver<F> {
    visible: bool,
    change: F,
}

#[derive(Default)]
struct SelectionDrag(bool);

impl<F: Fn(Option<Point>) -> Message> Widget<Message, Theme, Renderer> for SelectionObserver<F> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SelectionDrag>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SelectionDrag::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let drag = tree.state.downcast_mut::<SelectionDrag>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                drag.0 = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if std::mem::take(&mut drag.0) =>
            {
                if let Some(point) = cursor.position_in(layout.bounds()) {
                    shell.publish((self.change)(Some(point)));
                }
            }
            Event::Window(iced::window::Event::Unfocused) => {
                drag.0 = false;
                if self.visible {
                    shell.publish((self.change)(None));
                }
            }
            _ => {}
        }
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
}
