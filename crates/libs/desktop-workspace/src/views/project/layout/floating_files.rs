use desktop_assets::assets::{self, Icon};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::svg::{self, Renderer as _};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::animation::{Animation, Easing};
use iced::time::{Duration, Instant};
use iced::widget::{container, stack};
use iced::{Border, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

use super::work_resources::MIN_FILE_MANAGER_WIDTH;
use crate::interaction::InteractionState;

pub fn interacting(state: &InteractionState) -> bool {
    state.file_tree_menu_path.is_some()
        || state.file_tree_rename_path.is_some()
        || state.file_tree_create.is_some()
        || state.file_tree_drag_source.is_some()
        || state.file_tree_pending_delete.is_some()
}

pub fn view<'a, M: 'a>(
    base: Element<'a, M>,
    files: Element<'a, M>,
    width: f32,
    left: bool,
    keep_open: bool,
    resizing: bool,
    on_resize: impl Fn(f32, f32, f32) -> M + 'a,
) -> Element<'a, M> {
    let content = container(files).width(Length::Fill).height(Length::Fill).padding(6).style(
        |theme: &Theme| container::Style {
            background: Some(theme.palette().background.into()),
            border: Border {
                color: theme.extended_palette().background.strong.color.scale_alpha(0.4),
                width: 1.0,
                radius: 10.0.into(),
            },
            ..Default::default()
        },
    );
    let panel = Element::new(Panel {
        content: content.into(),
        width,
        left,
        keep_open,
        resizing,
        on_resize: Box::new(on_resize),
    });
    stack![base, panel].width(Length::Fill).height(Length::Fill).into()
}

struct Panel<'a, M> {
    content: Element<'a, M>,
    width: f32,
    left: bool,
    keep_open: bool,
    resizing: bool,
    on_resize: Box<dyn Fn(f32, f32, f32) -> M + 'a>,
}

struct Motion {
    open: Animation<bool>,
    close_at: Option<Instant>,
}

impl Motion {
    fn new(open: bool) -> Self {
        Self {
            open: Animation::new(open)
                .duration(Duration::from_millis(120))
                .easing(Easing::EaseInOutCubic),
            close_at: None,
        }
    }

    fn update(&mut self, now: Instant, near: bool, inside: bool, keep_open: bool) {
        if near || ((inside || keep_open) && (self.open.value() || self.open.is_animating(now))) {
            self.close_at = None;
            self.open.go_mut(true, now);
        } else if self.open.value() {
            let deadline = self.close_at.get_or_insert(now + Duration::from_millis(60));
            if now >= *deadline {
                self.close_at = None;
                self.open.go_mut(false, now);
            }
        }
    }
}

const BUTTON_SIZE: f32 = 32.0;
const PANEL_MARGIN: f32 = 24.0;
const MAX_PANEL_WIDTH: f32 = 600.0;
const RESIZE_OUTER_HIT: f32 = 4.0;
const RESIZE_INNER_HIT: f32 = 5.0;

fn panel_width_bounds(available_width: f32, requested_width: f32) -> (f32, f32, f32) {
    let max_width = (available_width - PANEL_MARGIN).clamp(0.0, MAX_PANEL_WIDTH);
    let min_width = MIN_FILE_MANAGER_WIDTH.min(max_width);
    let width = requested_width.clamp(min_width, max_width);
    (width, min_width, max_width)
}

fn resize_bounds(panel_bounds: Rectangle, left: bool) -> Rectangle {
    let x = if left {
        panel_bounds.x + panel_bounds.width - RESIZE_INNER_HIT
    } else {
        panel_bounds.x - RESIZE_OUTER_HIT
    };
    Rectangle {
        x,
        y: panel_bounds.y,
        width: RESIZE_OUTER_HIT + RESIZE_INNER_HIT,
        height: panel_bounds.height,
    }
}

fn button_bounds(bounds: Rectangle, left: bool) -> Rectangle {
    let inset = 8.0;
    Rectangle {
        x: if left { bounds.x + inset } else { bounds.x + bounds.width - inset - BUTTON_SIZE },
        y: bounds.center_y() - BUTTON_SIZE / 2.0,
        width: BUTTON_SIZE,
        height: BUTTON_SIZE,
    }
}

fn near_button(bounds: Rectangle, left: bool, cursor: mouse::Cursor) -> bool {
    let center = button_bounds(bounds, left).center();
    cursor.position_over(bounds).is_some_and(|p| p.distance(center) <= 26.0)
}

fn reveal(bounds: Rectangle, left: bool, progress: f32) -> Rectangle {
    let button = button_bounds(bounds, left);
    Rectangle {
        x: button.x + (bounds.x - button.x) * progress,
        y: button.y + (bounds.y - button.y) * progress,
        width: BUTTON_SIZE + (bounds.width - BUTTON_SIZE) * progress,
        height: BUTTON_SIZE + (bounds.height - BUTTON_SIZE) * progress,
    }
}

impl<M> Widget<M, Theme, Renderer> for Panel<'_, M> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<Motion>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(Motion::new(self.keep_open || self.resizing))
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.children[0].diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let space = limits.resolve(Length::Fill, Length::Fill, Size::ZERO);
        let (width, _, _) = panel_width_bounds(space.width, self.width);
        let child_limits = layout::Limits::new(Size::ZERO, Size::new(width, space.height));
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &child_limits)
            .move_to(Point::new(if self.left { 0.0 } else { (space.width - width).max(0.0) }, 0.0));
        layout::Node::with_children(space, vec![child])
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let motion = tree.state.downcast_mut::<Motion>();
        let bounds = layout.bounds();
        let panel_layout = layout.children().next().expect("floating files panel layout");
        let panel_bounds = panel_layout.bounds();
        let now = Instant::now();
        let near = near_button(panel_bounds, self.left, cursor);
        let open_ready = motion.open.value() && motion.open.interpolate(0.0, 1.0, now) >= 1.0;
        let on_resize = open_ready && cursor.is_over(resize_bounds(panel_bounds, self.left));
        motion.update(
            now,
            near,
            cursor.is_over(panel_bounds) || on_resize,
            self.keep_open || self.resizing,
        );
        if let Some(deadline) = motion.close_at {
            shell.request_redraw_at(deadline);
        }
        if motion.open.is_animating(now) {
            shell.request_redraw();
        }

        // Keep the row tree and its overlay anchored while revealing the panel.
        let progress = motion.open.interpolate(0.0, 1.0, now);
        let visible = reveal(panel_bounds, self.left, progress);
        let over = cursor.is_over(visible);
        if on_resize
            && matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)))
        {
            let (width, min_width, max_width) = panel_width_bounds(bounds.width, self.width);
            shell.publish((self.on_resize)(width, min_width, max_width));
            shell.capture_event();
            return;
        }
        if motion.open.value() {
            let content_cursor = if over && progress >= 1.0 && !on_resize && !self.resizing {
                cursor
            } else {
                mouse::Cursor::Unavailable
            };
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                panel_layout,
                content_cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        if (over || near || on_resize || self.resizing)
            && matches!(
                event,
                Event::Mouse(mouse::Event::ButtonPressed(_) | mouse::Event::WheelScrolled { .. })
            )
        {
            shell.capture_event();
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let motion = tree.state.downcast_ref::<Motion>();
        let panel_layout = layout.children().next().expect("floating files panel layout");
        let panel_bounds = panel_layout.bounds();
        let progress = motion.open.interpolate(0.0, 1.0, Instant::now());
        let visible = reveal(panel_bounds, self.left, progress);
        let Some(clip) = visible.intersection(viewport) else { return };
        let on_resize = motion.open.value()
            && progress >= 1.0
            && cursor.is_over(resize_bounds(panel_bounds, self.left));
        let content_cursor = if !on_resize && !self.resizing {
            cursor
        } else {
            mouse::Cursor::Unavailable
        };
        renderer.with_layer(clip, |renderer| {
            if progress > 0.0 {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    panel_layout,
                    content_cursor,
                    viewport,
                );
            }
            if progress < 0.24 {
                let opacity = 0.5 * (1.0 - progress / 0.24);
                let palette = theme.extended_palette().primary.base;
                let button = button_bounds(panel_bounds, self.left);
                renderer.fill_quad(
                    renderer::Quad {
                        bounds: button,
                        border: Border { radius: (BUTTON_SIZE / 2.0).into(), ..Border::default() },
                        ..renderer::Quad::default()
                    },
                    palette.color.scale_alpha(opacity),
                );
                let icon = svg::Svg::new(assets::get_icon(Icon::GitBranch))
                    .color(palette.text.scale_alpha(opacity));
                renderer.draw_svg(icon, button.shrink(8.0), clip);
            }
        });
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let motion = tree.state.downcast_ref::<Motion>();
        let panel_layout = layout.children().next().expect("floating files panel layout");
        let panel_bounds = panel_layout.bounds();
        let progress = motion.open.interpolate(0.0, 1.0, Instant::now());
        if self.resizing {
            return mouse::Interaction::ResizingHorizontally;
        }
        if progress < 1.0 && near_button(panel_bounds, self.left, cursor) {
            return mouse::Interaction::Pointer;
        }
        if motion.open.value()
            && progress >= 1.0
            && cursor.is_over(resize_bounds(panel_bounds, self.left))
        {
            return mouse::Interaction::ResizingHorizontally;
        }
        if !cursor.is_over(reveal(panel_bounds, self.left, progress)) {
            return mouse::Interaction::None;
        }
        let interaction = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            panel_layout,
            cursor,
            viewport,
            renderer,
        );
        if interaction == mouse::Interaction::None { mouse::Interaction::Idle } else { interaction }
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        if tree.state.downcast_ref::<Motion>().open.value() {
            let panel_layout = layout.children().next().expect("floating files panel layout");
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                panel_layout,
                renderer,
                operation,
            );
        }
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, M, Theme, Renderer>> {
        if !tree.state.downcast_ref::<Motion>().open.value() {
            return None;
        }
        let panel_layout = layout.children().next().expect("floating files panel layout");
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            panel_layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "floating_files_tests.rs"]
mod tests;
