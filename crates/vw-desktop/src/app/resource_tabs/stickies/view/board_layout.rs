use super::*;
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::{Event, Size, keyboard, touch};
use renderer::Renderer as _;
use widget::Tree;

const INSET: f32 = 20.0;
const GAP: f32 = 12.0;
const CARD_HEIGHT: f32 = 170.0;
const DRAG_THRESHOLD: f32 = 6.0;

pub(super) fn columns(width: f32) -> usize {
    ((width - 18.0) / 192.0).floor().max(1.0) as usize
}

pub(super) fn cards(
    state: &State,
    pane: &Pane,
    indices: &[usize],
    split: bool,
    i18n: I18n,
    viewport: Size,
) -> View<'static> {
    let columns = columns(viewport.width);
    let card_width =
        ((viewport.width - 2.0 * INSET - GAP * (columns - 1) as f32) / columns as f32).max(1.0);
    let (x, y) = pane.board_offset;
    let mut cards: Vec<_> = indices
        .iter()
        .enumerate()
        .map(|(slot, &index)| {
            let position = state.board.notes[index].position;
            let origin = position.map_or_else(
                || {
                    Point::new(
                        (x + f64::from(INSET + (slot % columns) as f32 * (card_width + GAP)))
                            as f32,
                        (y + f64::from(INSET + (slot / columns) as f32 * (CARD_HEIGHT + GAP)))
                            as f32,
                    )
                },
                |position| {
                    Point::new((x + position.x as f64) as f32, (y + position.y as f64) as f32)
                },
            );
            (position.map_or(0, |position| position.layer), index, origin)
        })
        .collect();
    cards.sort_by_key(|&(layer, _, _)| layer);

    let mut entries = Vec::with_capacity(cards.len());
    let mut faces = Vec::with_capacity(cards.len());
    for (_, index, origin) in cards {
        entries.push((index, origin));
        let face = content::card_face(
            state,
            pane,
            index,
            split && pane.selected == Some(index),
            false,
            i18n,
        );
        faces.push(content::with_card_menu(face, state, pane, index, i18n));
    }
    Element::new(Sheets {
        generation: state.generation,
        entries,
        faces,
        card_size: Size::new(card_width, CARD_HEIGHT),
        offset: pane.board_offset,
    })
}

struct Sheets {
    generation: u64,
    entries: Vec<(usize, Point)>,
    faces: Vec<View<'static>>,
    card_size: Size,
    offset: (f64, f64),
}

#[derive(Default)]
struct Gesture {
    generation: u64,
    notes: Vec<usize>,
    press: Option<Press>,
    pan_pointer: Option<Point>,
    last_click: Option<(usize, mouse::Click)>,
}

struct Press {
    slot: usize,
    pointer: Point,
    grab_offset: Vector,
    destination: Option<Point>,
}

impl Sheets {
    fn hit(layout: Layout<'_>, pointer: Point) -> Option<usize> {
        layout
            .children()
            .enumerate()
            .rev()
            .find_map(|(slot, card)| card.bounds().contains(pointer).then_some(slot))
    }

    fn destination(layout: Layout<'_>, press: &Press, pointer: Point) -> Point {
        pointer - press.grab_offset - Vector::new(layout.position().x, layout.position().y)
    }
}

impl Widget<Message, Theme, Renderer> for Sheets {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Gesture>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Gesture {
            generation: self.generation,
            notes: self.entries.iter().map(|&(index, _)| index).collect(),
            ..Default::default()
        })
    }

    fn children(&self) -> Vec<Tree> {
        self.faces.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let gesture = tree.state.downcast_mut::<Gesture>();
        if !gesture.notes.iter().copied().eq(self.entries.iter().map(|&(index, _)| index)) {
            tree.state = self.state();
            tree.children = self.children();
        } else if gesture.generation != self.generation {
            gesture.generation = self.generation;
            gesture.press = None;
            gesture.pan_pointer = None;
            gesture.last_click = None;
        }
        tree.diff_children(&self.faces);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let press = tree.state.downcast_ref::<Gesture>().press.as_ref();
        let card_limits = layout::Limits::new(self.card_size, self.card_size);
        let children = self
            .faces
            .iter_mut()
            .zip(&mut tree.children)
            .zip(&self.entries)
            .enumerate()
            .map(|(slot, ((face, tree), &(_, origin)))| {
                let position = press
                    .filter(|press| press.slot == slot)
                    .and_then(|press| press.destination)
                    .unwrap_or(origin);
                face.as_widget_mut().layout(tree, renderer, &card_limits).move_to(position)
            })
            .collect();
        let size = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        layout::Node::with_children(size, children)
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
        use mouse::{Button, Event as Mouse};

        let gesture = tree.state.downcast_mut::<Gesture>();
        let pointer =
            cursor.position_over(*viewport).filter(|point| layout.bounds().contains(*point));
        if let Some(last) = &mut gesture.pan_pointer {
            match event {
                Event::Mouse(Mouse::CursorMoved { position }) => {
                    shell.publish(send(Action::PanBoard(*position - *last)));
                    *last = *position;
                    shell.capture_event();
                    return;
                }
                Event::Mouse(Mouse::ButtonReleased(Button::Left) | Mouse::CursorLeft)
                | Event::Window(window::Event::Unfocused) => {
                    gesture.pan_pointer = None;
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                Event::Mouse(Mouse::WheelScrolled { .. }) => {
                    shell.capture_event();
                    return;
                }
                _ => {}
            }
        }

        if gesture.press.is_some() {
            match event {
                Event::Mouse(Mouse::CursorMoved { .. }) => {
                    let press = gesture.press.as_mut().unwrap();
                    if let Some(point) = pointer
                        && (press.destination.is_some()
                            || point.distance(press.pointer) >= DRAG_THRESHOLD)
                    {
                        press.destination = Some(Self::destination(layout, press, point));
                        gesture.last_click = None;
                        shell.invalidate_layout();
                        shell.request_redraw();
                    }
                    shell.capture_event();
                    return;
                }
                Event::Mouse(Mouse::ButtonReleased(Button::Left)) => {
                    let press = gesture.press.take().unwrap();
                    let index = self.entries[press.slot].0;
                    if let Some(point) = pointer {
                        if press.destination.is_some()
                            || point.distance(press.pointer) >= DRAG_THRESHOLD
                        {
                            let origin = Self::destination(layout, &press, point);
                            shell.publish(send(Action::Place(
                                index,
                                self.generation,
                                (f64::from(origin.x) - self.offset.0).round() as i64,
                                (f64::from(origin.y) - self.offset.1).round() as i64,
                            )));
                            gesture.last_click = None;
                        } else if Self::hit(layout, point) == Some(press.slot) {
                            let previous = gesture.last_click.filter(|&(last, _)| last == index);
                            let click = mouse::Click::new(
                                point,
                                Button::Left,
                                previous.map(|(_, click)| click),
                            );
                            gesture.last_click = Some((index, click));
                            let action = if cfg!(not(target_arch = "wasm32"))
                                && click.kind() == mouse::click::Kind::Double
                            {
                                Action::Float(index)
                            } else {
                                Action::Select(index)
                            };
                            shell.publish(send(action));
                        }
                    }
                    shell.invalidate_layout();
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                Event::Mouse(Mouse::CursorLeft | Mouse::ButtonPressed(Button::Right))
                | Event::Window(window::Event::Unfocused)
                | Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => {
                    gesture.press = None;
                    gesture.last_click = None;
                    shell.invalidate_layout();
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                Event::Mouse(Mouse::WheelScrolled { .. }) => {
                    shell.capture_event();
                    return;
                }
                _ => {}
            }
        }

        let hit = pointer.and_then(|point| Self::hit(layout, point));
        for (slot, ((face, tree), card)) in
            self.faces.iter_mut().zip(&mut tree.children).zip(layout.children()).enumerate().rev()
        {
            let cursor = if hit == Some(slot) { cursor } else { mouse::Cursor::Unavailable };
            face.as_widget_mut()
                .update(tree, event, card, cursor, renderer, clipboard, shell, viewport);
            if shell.is_event_captured() {
                return;
            }
        }
        let Some(point) = pointer else { return };
        if let Event::Mouse(Mouse::WheelScrolled { delta }) = event {
            let (x, y) = match *delta {
                mouse::ScrollDelta::Pixels { x, y } => (x, y),
                mouse::ScrollDelta::Lines { x, y } => (x * 48.0, y * 48.0),
            };
            shell.publish(send(Action::PanBoard(Vector::new(x, y))));
            gesture.last_click = None;
            shell.capture_event();
            return;
        }
        if let Some(slot) = hit {
            match event {
                Event::Mouse(Mouse::ButtonPressed(Button::Left)) => {
                    let card = layout.child(slot);
                    gesture.press = Some(Press {
                        slot,
                        pointer: point,
                        grab_offset: point - card.position(),
                        destination: None,
                    });
                    shell.request_redraw();
                    shell.capture_event();
                }
                Event::Touch(touch::Event::FingerPressed { .. }) => {
                    shell.publish(send(Action::Select(self.entries[slot].0)));
                    shell.capture_event();
                }
                _ => {}
            }
        } else if let Event::Mouse(Mouse::ButtonPressed(Button::Left)) = event {
            gesture.pan_pointer = Some(point);
            gesture.last_click = None;
            shell.request_redraw();
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let gesture = tree.state.downcast_ref::<Gesture>();
        if gesture.press.is_some() || gesture.pan_pointer.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let Some(point) =
            cursor.position_over(*viewport).filter(|point| layout.bounds().contains(*point))
        else {
            return mouse::Interaction::None;
        };
        let Some(slot) = Self::hit(layout, point) else { return mouse::Interaction::Grab };
        let card = layout.child(slot);
        let interaction = self.faces[slot].as_widget().mouse_interaction(
            &tree.children[slot],
            card,
            cursor,
            viewport,
            renderer,
        );
        if interaction == mouse::Interaction::None { mouse::Interaction::Grab } else { interaction }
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
        let Some(viewport) = layout.bounds().intersection(viewport) else { return };
        let gesture = tree.state.downcast_ref::<Gesture>();
        let raised = gesture
            .press
            .as_ref()
            .filter(|press| press.destination.is_some())
            .map(|press| press.slot);
        let hit = if raised.is_none() {
            cursor.position_over(viewport).and_then(|point| Self::hit(layout, point))
        } else {
            raised
        };
        let mut draw = |slot: usize, card: Layout<'_>| {
            if card.bounds().intersects(&viewport) {
                let cursor = if hit == Some(slot) { cursor } else { mouse::Cursor::Unavailable };
                renderer.with_layer(viewport, |renderer| {
                    self.faces[slot].as_widget().draw(
                        &tree.children[slot],
                        renderer,
                        theme,
                        style,
                        card,
                        cursor,
                        &viewport,
                    );
                });
            }
        };
        for (slot, card) in layout.children().enumerate() {
            if raised != Some(slot) {
                draw(slot, card);
            }
        }
        if let Some(slot) = raised {
            draw(slot, layout.child(slot));
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        for ((face, tree), layout) in
            self.faces.iter_mut().zip(&mut tree.children).zip(layout.children())
        {
            face.as_widget_mut().operate(tree, layout, renderer, operation);
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        overlay::from_children(&mut self.faces, tree, layout, renderer, viewport, translation)
    }
}
