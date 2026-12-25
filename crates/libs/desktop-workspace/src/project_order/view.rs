use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{icon_svg, icons::icon_btn_svg_style};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer, widget};
use iced::widget::{Space, container, hover, mouse_area, text, tooltip};
use iced::{
    Border, Color, Element, Event, Length, Point, Rectangle, Size, Subscription, Theme, keyboard,
    mouse, touch, window,
};

const ROW_DRAG_THRESHOLD: f32 = 5.0;

#[derive(Debug, Clone)]
pub enum DragEvent {
    Start(String),
    Hover(String),
    Leave(String),
    Drop,
    Cancel,
}

pub struct DragView<'a> {
    pub source: &'a str,
    pub target: Option<&'a str>,
}

pub fn with_handle<'a, Message: Clone + 'a>(
    row: Element<'a, Message>,
    logo_size: f32,
    left_padding: u16,
    i18n: I18n,
    path: &str,
    drag: Option<&DragView<'_>>,
    message: impl Fn(DragEvent) -> Message,
) -> Element<'a, Message> {
    if drag.is_some_and(|drag| drag.source != path) {
        return row;
    }

    let dragging = drag.is_some();
    let grip = container(icon_svg(Icon::ArrowsMove, 14.0).style(icon_btn_svg_style))
        .center(logo_size.min(22.0))
        .style(|theme: &Theme| container::Style {
            background: Some(theme.extended_palette().background.weak.color.into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        });
    let grip = mouse_area(grip).interaction(if dragging {
        mouse::Interaction::Grabbing
    } else {
        mouse::Interaction::Grab
    });
    let grip = if drag.is_none() {
        grip.on_press(message(DragEvent::Start(path.to_owned())))
    } else {
        grip
    };
    let grip = tooltip(grip, text(i18n.__("拖动排序")).size(12), tooltip::Position::Top)
        .gap(4)
        .padding(6)
        .style(tooltip_dark_style);
    let grip = container(grip).center(logo_size);
    hover(
        row,
        container(grip)
            .align_left(Length::Fill)
            .center_y(Length::Fill)
            .padding(iced::padding::left(u32::from(left_padding))),
    )
}

pub fn drop_target<'a, Message: Clone + 'a>(
    content: Element<'a, Message>,
    path: &str,
    drag: Option<&DragView<'_>>,
    can_drop: bool,
    message: impl Fn(DragEvent) -> Message,
) -> Element<'a, Message> {
    let Some(drag) = drag else { return content };
    if !can_drop || drag.source == path {
        return content;
    }
    let highlight = drag.target == Some(path);
    let outline = container(Space::new()).width(Length::Fill).height(Length::Fill).style(
        move |theme: &iced::Theme| container::Style {
            border: if highlight {
                Border { color: theme.palette().primary, width: 1.0, radius: 6.0.into() }
            } else {
                Border::default()
            },
            ..Default::default()
        },
    );
    let content = iced::widget::stack![content, outline];
    mouse_area(content)
        .on_enter(message(DragEvent::Hover(path.to_owned())))
        .on_exit(message(DragEvent::Leave(path.to_owned())))
        .into()
}

pub fn subscription(main: Option<window::Id>) -> Subscription<DragEvent> {
    iced::event::listen_with(|event, _, id| {
        use iced::{Event, keyboard, touch};
        let event = match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => DragEvent::Drop,
            Event::Mouse(mouse::Event::CursorLeft)
            | Event::Window(window::Event::Unfocused)
            | Event::Touch(touch::Event::FingerLost { .. })
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => DragEvent::Cancel,
            _ => return None,
        };
        Some((id, event))
    })
    .with(main)
    .map(
        |(main, (id, event))| {
            if main.is_none_or(|main| main == id) { event } else { DragEvent::Cancel }
        },
    )
}

pub fn row_drag_source<'a, Message: 'a>(
    content: Element<'a, Message>,
    on_start: Option<Box<dyn Fn() -> Message + 'a>>,
    is_drag_source: bool,
    any_drag_active: bool,
) -> Element<'a, Message> {
    if on_start.is_none() && !is_drag_source && !any_drag_active {
        return content;
    }
    Element::new(RowDragSource { content, on_start, is_drag_source, any_drag_active })
}

pub struct SectionDropZoneSpec<'a, Message> {
    pub can_drop: bool,
    pub highlighted: bool,
    pub radius: f32,
    pub fill_bg: bool,
    pub on_hover: Option<Box<dyn Fn() -> Message + 'a>>,
    pub on_leave: Option<Box<dyn Fn() -> Message + 'a>>,
}

pub fn section_drop_zone<'a, Message: 'a>(
    content: Element<'a, Message>,
    drag_active: bool,
    spec: SectionDropZoneSpec<'a, Message>,
) -> Element<'a, Message> {
    if !drag_active {
        return content;
    }
    Element::new(SectionDropZone { content, spec })
}

struct RowDragSource<'a, Message> {
    content: Element<'a, Message>,
    on_start: Option<Box<dyn Fn() -> Message + 'a>>,
    is_drag_source: bool,
    any_drag_active: bool,
}

#[derive(Default)]
struct RowDragSourceState {
    press_origin: Option<Point>,
    started: bool,
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for RowDragSource<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<RowDragSourceState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(RowDragSourceState::default())
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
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
        let state = tree.state.downcast_mut::<RowDragSourceState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if !self.any_drag_active
                    && self.on_start.is_some()
                    && cursor
                        .position_over(*viewport)
                        .is_some_and(|pos| layout.bounds().contains(pos))
                {
                    state.press_origin = cursor.position();
                    state.started = false;
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if self.any_drag_active {
                    state.press_origin = None;
                    state.started = false;
                    self.content.as_widget_mut().update(
                        &mut tree.children[0],
                        event,
                        layout,
                        mouse::Cursor::Unavailable,
                        renderer,
                        clipboard,
                        shell,
                        viewport,
                    );
                    return;
                }
                if !state.started
                    && let (Some(origin), Some(current), Some(on_start)) =
                        (state.press_origin, cursor.position(), self.on_start.as_ref())
                {
                    let dx = current.x - origin.x;
                    let dy = current.y - origin.y;
                    if dx * dx + dy * dy >= ROW_DRAG_THRESHOLD * ROW_DRAG_THRESHOLD {
                        state.started = true;
                        let cancel_press = Event::Touch(touch::Event::FingerLost {
                            id: touch::Finger(0),
                            position: Point::ORIGIN,
                        });
                        self.content.as_widget_mut().update(
                            &mut tree.children[0],
                            &cancel_press,
                            layout,
                            mouse::Cursor::Unavailable,
                            renderer,
                            clipboard,
                            shell,
                            viewport,
                        );
                        shell.publish(on_start());
                        shell.request_redraw();
                        return;
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.press_origin = None;
                let was_started = std::mem::replace(&mut state.started, false);
                if was_started || self.any_drag_active {
                    return;
                }
            }
            Event::Mouse(mouse::Event::CursorLeft)
            | Event::Window(window::Event::Unfocused)
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => {
                state.press_origin = None;
                state.started = false;
            }
            _ => {}
        }

        let inner_cursor = if self.any_drag_active || state.started {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            inner_cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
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
        let state = tree.state.downcast_ref::<RowDragSourceState>();
        let inner_cursor = if self.any_drag_active || state.started {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            inner_cursor,
            viewport,
        );
        if self.is_drag_source {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        color: theme.palette().primary.scale_alpha(0.55),
                        width: 1.0,
                        radius: 8.0.into(),
                    },
                    ..Default::default()
                },
                Color::TRANSPARENT,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<RowDragSourceState>();
        if (self.any_drag_active || state.started)
            && cursor.position_over(*viewport).is_some_and(|pos| layout.bounds().contains(pos))
        {
            return mouse::Interaction::Grabbing;
        }
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut widget::Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        let state = tree.state.downcast_ref::<RowDragSourceState>();
        if self.any_drag_active || state.started {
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

struct SectionDropZone<'a, Message> {
    content: Element<'a, Message>,
    spec: SectionDropZoneSpec<'a, Message>,
}

#[derive(Default)]
struct SectionDropZoneState {
    is_hovered: bool,
}

impl<'a, Message> Widget<Message, Theme, iced::Renderer> for SectionDropZone<'a, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<SectionDropZoneState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(SectionDropZoneState::default())
    }

    fn children(&self) -> Vec<widget::Tree> {
        vec![widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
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
        let state = tree.state.downcast_mut::<SectionDropZoneState>();
        let now_hovered = self.spec.can_drop
            && cursor.position_over(*viewport).is_some_and(|pos| layout.bounds().contains(pos));

        if now_hovered && !state.is_hovered {
            state.is_hovered = true;
            if let Some(on_hover) = &self.spec.on_hover {
                shell.publish(on_hover());
            }
        } else if !now_hovered && state.is_hovered {
            state.is_hovered = false;
            if let Some(on_leave) = &self.spec.on_leave {
                shell.publish(on_leave());
            }
        } else if now_hovered
            && !self.spec.highlighted
            && matches!(event, Event::Mouse(mouse::Event::CursorMoved { .. }))
            && let Some(on_hover) = &self.spec.on_hover
        {
            shell.publish(on_hover());
        }

        if matches!(event, Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) {
            return;
        }

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            mouse::Cursor::Unavailable,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            mouse::Cursor::Unavailable,
            viewport,
        );
        if self.spec.can_drop && self.spec.highlighted {
            let primary = theme.palette().primary;
            let bg = if self.spec.fill_bg {
                let dark = theme.extended_palette().is_dark;
                primary.scale_alpha(if dark { 0.16 } else { 0.10 })
            } else {
                Color::TRANSPARENT
            };
            renderer.fill_quad(
                renderer::Quad {
                    bounds: layout.bounds(),
                    border: Border {
                        color: primary.scale_alpha(0.9),
                        width: 1.0,
                        radius: self.spec.radius.into(),
                    },
                    ..Default::default()
                },
                bg,
            );
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.position_over(*viewport).is_some_and(|pos| layout.bounds().contains(pos)) {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        _tree: &'b mut widget::Tree,
        _layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        _translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Message, Theme, iced::Renderer>> {
        None
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
