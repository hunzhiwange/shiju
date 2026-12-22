use desktop_assets::assets::{self, Icon};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::svg::{self, Renderer as _};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::animation::{Animation, Easing};
use iced::time::{Duration, Instant};
use iced::widget::{container, stack};
use iced::{Border, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, window};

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
) -> Element<'a, M> {
    let content =
        container(files).width(width).height(Length::Fill).padding(6).style(|theme: &Theme| {
            container::Style {
                background: Some(theme.palette().background.into()),
                border: Border {
                    color: theme.extended_palette().background.strong.color.scale_alpha(0.4),
                    width: 1.0,
                    radius: 10.0.into(),
                },
                ..Default::default()
            }
        });
    let panel = container(Element::new(Panel { content: content.into(), left, keep_open }));
    let panel = if left { panel.align_left(Length::Fill) } else { panel.align_right(Length::Fill) };
    stack![base, panel].width(Length::Fill).height(Length::Fill).into()
}

struct Panel<'a, M> {
    content: Element<'a, M>,
    left: bool,
    keep_open: bool,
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
        widget::tree::State::new(Motion::new(self.keep_open))
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.children[0].diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        let now = Instant::now();
        let near = near_button(bounds, self.left, cursor);
        motion.update(now, near, cursor.is_over(bounds), self.keep_open);
        if let Some(deadline) = motion.close_at {
            shell.request_redraw_at(deadline);
        }
        if motion.open.is_animating(now) {
            shell.request_redraw();
        }

        // Keep the row tree and its overlay anchored while revealing the panel.
        let progress = motion.open.interpolate(0.0, 1.0, now);
        let visible = reveal(bounds, self.left, progress);
        let over = cursor.is_over(visible);
        if motion.open.value() {
            let cursor = if over && progress >= 1.0 { cursor } else { mouse::Cursor::Unavailable };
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
        if (over || near)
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
        let progress = motion.open.interpolate(0.0, 1.0, Instant::now());
        let visible = reveal(layout.bounds(), self.left, progress);
        let Some(clip) = visible.intersection(viewport) else { return };
        renderer.with_layer(clip, |renderer| {
            if progress > 0.0 {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    cursor,
                    viewport,
                );
            }
            if progress < 0.24 {
                let opacity = 0.7 * (1.0 - progress / 0.24);
                let palette = theme.extended_palette().primary.base;
                let button = button_bounds(layout.bounds(), self.left);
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
        let progress = motion.open.interpolate(0.0, 1.0, Instant::now());
        if progress < 1.0 && near_button(layout.bounds(), self.left, cursor) {
            return mouse::Interaction::Pointer;
        }
        if !cursor.is_over(reveal(layout.bounds(), self.left, progress)) {
            return mouse::Interaction::None;
        }
        let interaction = self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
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
            self.content.as_widget_mut().operate(
                &mut tree.children[0],
                layout,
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
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "floating_files_tests.rs"]
mod tests;
