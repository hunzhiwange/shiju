use desktop_ui_controls::tab_overflow::{Tab, strip_row};
use iced::advanced::mouse::{Click, click};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, overlay, renderer};
use iced::widget::{Id, Row, responsive};
use iced::{Border, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};
use iced::{keyboard, mouse, window};

use super::{GROUP_TAB_HEIGHT, GROUP_TAB_PADDING, Message, TAB_TOOLBAR_BUTTON_WIDTH};

const SPACING: f32 = 4.0;
const DRAG_THRESHOLD: f32 = 5.0;

pub(crate) fn group_strip(
    instance: &Id,
    ids: &[u64],
    tabs: Vec<Tab<'static, Message>>,
    more_label: &'static str,
    on_new: Message,
    on_move: impl Fn(u64, u64) -> Message + Clone + 'static,
) -> Element<'static, Message> {
    let instance = instance.clone();
    let ids = ids.to_vec();
    responsive(move |size| {
        let (row, count) = strip_row(&tabs, size.width, GROUP_TAB_HEIGHT, SPACING, more_label);
        Element::new(GroupStrip {
            row,
            instance: instance.clone(),
            ids: ids[..count].to_vec(),
            close: tabs[..count].iter().position(|tab| tab.active && tab.close.is_some()),
            on_new: on_new.clone(),
            on_move: on_move.clone(),
        })
    })
    .height(GROUP_TAB_HEIGHT)
    .into()
}

struct GroupStrip<F> {
    row: Row<'static, Message>,
    instance: Id,
    ids: Vec<u64>,
    close: Option<usize>,
    on_new: Message,
    on_move: F,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Title(usize, u64),
    Close(usize, u64),
    Blank,
}

#[derive(Default)]
struct State {
    drag: Option<Drag>,
    pressed: Option<Target>,
    previous: Option<(Target, Click)>,
}

impl State {
    fn is_double_click(&mut self, layout: Layout<'_>, target: Target, point: Point) -> bool {
        let last = self.previous.take().and_then(|(old, click)| {
            // Selecting a group can shift its new close button under the first click.
            if let Target::Close(index, id) = target
                && old == Target::Title(index, id)
                && close_bounds(layout.child(index)).contains(click.position())
            {
                return Some(click);
            }
            (old == target).then_some(click)
        });
        let click = Click::new(point, mouse::Button::Left, last);
        if click.kind() == click::Kind::Double {
            return true;
        }
        if !matches!(target, Target::Close(..)) {
            self.previous = Some((target, click));
        }
        false
    }
}

struct Drag {
    instance: Id,
    id: u64,
    from: usize,
    origin: Point,
    moving: bool,
}

fn close_bounds(child: Layout<'_>) -> Rectangle {
    let mut bounds = child.bounds().shrink(GROUP_TAB_PADDING);
    bounds.x += bounds.width - TAB_TOOLBAR_BUTTON_WIDTH;
    bounds.width = TAB_TOOLBAR_BUTTON_WIDTH;
    bounds
}

fn target_at(
    layout: Layout<'_>,
    ids: &[u64],
    close: Option<usize>,
    point: Point,
) -> Option<Target> {
    for (index, child) in layout.children().enumerate() {
        if point.x >= child.bounds().x + child.bounds().width {
            continue;
        }
        let &id = ids.get(index)?;
        if !child.bounds().shrink(GROUP_TAB_PADDING).contains(point) {
            return None;
        }
        return Some(if close == Some(index) && close_bounds(child).contains(point) {
            Target::Close(index, id)
        } else {
            Target::Title(index, id)
        });
    }
    Some(Target::Blank)
}

fn destination(
    layout: Layout<'_>,
    count: usize,
    from: usize,
    cursor: mouse::Cursor,
) -> Option<usize> {
    let point = cursor.position_over(layout.bounds())?;
    if let Some(more) = layout.children().nth(count)
        && point.x >= more.bounds().x
    {
        return None;
    }
    // The slot changes when the pointer crosses the midpoint of a neighbouring group.
    Some(
        layout
            .children()
            .take(count)
            .enumerate()
            .filter(|(index, child)| *index != from && child.bounds().center_x() <= point.x)
            .count(),
    )
}

impl<F: Fn(u64, u64) -> Message> Widget<Message, Theme, Renderer> for GroupStrip<F> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.row.children()
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state
            .drag
            .as_ref()
            .is_some_and(|d| d.instance != self.instance || self.ids.get(d.from) != Some(&d.id))
        {
            *state = State::default();
            tree.children.clear();
        }
        self.row.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.row.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.row.layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.row.operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        mut cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        use mouse::{Button, Event as Mouse};
        let state = tree.state.downcast_mut::<State>();
        let hit = |point| target_at(layout, &self.ids, self.close, point);
        let mut create = false;
        match event {
            Event::Mouse(Mouse::ButtonPressed(Button::Left)) => {
                let origin =
                    cursor.position_over(layout.bounds()).filter(|p| viewport.contains(*p));
                state.pressed = origin.and_then(hit);
                state.drag = match (origin, state.pressed) {
                    (Some(origin), Some(Target::Title(from, id))) if self.ids.len() > 1 => {
                        Some(Drag {
                            instance: self.instance.clone(),
                            id,
                            from,
                            origin,
                            moving: false,
                        })
                    }
                    _ => None,
                };
                if state.pressed == Some(Target::Blank) {
                    shell.capture_event();
                }
            }
            Event::Mouse(Mouse::CursorMoved { position }) => {
                if let Some(drag) = &mut state.drag {
                    drag.moving |= (position.x - drag.origin.x).abs() >= DRAG_THRESHOLD;
                    if drag.moving {
                        // Keep the right-click area's window coordinates current during a drag.
                        cursor = mouse::Cursor::Unavailable;
                        shell.request_redraw();
                        shell.capture_event();
                    }
                }
            }
            Event::Mouse(Mouse::ButtonReleased(Button::Left)) => {
                let pressed = state.pressed.take();
                if let Some(drag) = state.drag.take().filter(|d| d.moving) {
                    state.previous = None;
                    if let Some(to) = destination(layout, self.ids.len(), drag.from, cursor)
                        && to != drag.from
                    {
                        shell.publish((self.on_move)(drag.id, self.ids[to]));
                    }
                    // Release the pressed button without activating the dragged group.
                    cursor = mouse::Cursor::Unavailable;
                    shell.request_redraw();
                } else if let Some(target) = pressed
                    && let Some(point) = cursor.position_over(layout.bounds())
                    && hit(point) == Some(target)
                {
                    create = state.is_double_click(layout, target, point);
                    if create {
                        // Reset the pressed button without selecting the old group again.
                        cursor = mouse::Cursor::Unavailable;
                    }
                } else {
                    state.previous = None;
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
            | Event::Mouse(Mouse::CursorLeft | Mouse::ButtonPressed(Button::Right))
            | Event::Window(window::Event::Unfocused) => {
                let pressed = state.pressed;
                *state = State::default();
                if matches!(pressed, Some(Target::Title(..) | Target::Close(..))) {
                    self.row.update(
                        tree,
                        &Event::Mouse(Mouse::ButtonReleased(Button::Left)),
                        layout,
                        mouse::Cursor::Unavailable,
                        renderer,
                        clipboard,
                        shell,
                        viewport,
                    );
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.row.update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if create {
            shell.publish(self.on_new.clone());
            shell.capture_event();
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
        let preview =
            tree.state.downcast_ref::<State>().drag.as_ref().filter(|drag| drag.moving).and_then(
                |drag| {
                    Some((
                        drag,
                        destination(layout, self.ids.len(), drag.from, cursor)?,
                        cursor.position()?,
                    ))
                },
            );
        let Some((drag, to, point)) = preview else {
            return self.row.draw(tree, renderer, theme, style, layout, cursor, viewport);
        };
        let Some(clip) = layout.bounds().intersection(viewport) else { return };
        let source = layout.child(drag.from).bounds();
        let step = source.width + SPACING;
        let last = layout.child(self.ids.len() - 1).bounds();
        let offset = (point.x - drag.origin.x)
            .clamp(layout.bounds().x - source.x, last.x + last.width - source.x - source.width);
        let palette = theme.extended_palette();
        let accent = palette.primary.base.color;
        renderer.with_layer(clip, |renderer| {
            // Draw the same tab widgets in their preview positions, keeping hit testing stable.
            let draw_range = |renderer: &mut Renderer, range: std::ops::Range<usize>, dx| {
                if range.is_empty() {
                    return;
                }
                let bounds =
                    layout.child(range.start).bounds().union(&layout.child(range.end - 1).bounds());
                renderer.with_translation(Vector::new(dx, 0.0), |renderer| {
                    self.row.draw(
                        tree,
                        renderer,
                        theme,
                        style,
                        layout,
                        mouse::Cursor::Unavailable,
                        &bounds,
                    );
                });
            };
            draw_range(renderer, 0..drag.from.min(to), 0.0);
            if drag.from < to {
                draw_range(renderer, drag.from + 1..to + 1, -step);
            } else {
                draw_range(renderer, to..drag.from, step);
            }
            draw_range(renderer, drag.from.max(to) + 1..layout.children().len(), 0.0);
            let bounds = source + Vector::new(offset, 0.0);
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default().rounded(7),
                    ..Default::default()
                },
                palette.background.base.color,
            );
            draw_range(renderer, drag.from..drag.from + 1, offset);
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default().rounded(7).width(1).color(accent),
                    ..Default::default()
                },
                accent.scale_alpha(0.1),
            );
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if let Some(drag) = &tree.state.downcast_ref::<State>().drag {
            return if drag.moving {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Grab
            };
        }
        self.row.mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if tree.state.downcast_ref::<State>().drag.as_ref().is_some_and(|d| d.moving) {
            return None;
        }
        self.row.overlay(tree, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
#[path = "group_strip_tests.rs"]
mod tests;
