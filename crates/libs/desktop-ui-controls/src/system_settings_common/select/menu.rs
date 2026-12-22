use super::super::icons::icon_svg;
use super::{MenuState, forward_shell, label::Label, option::MenuOption, styles};
use crate::single_line_label::SingleLineLabel;
use crate::tooltip::tooltip_dark_style;
use desktop_assets::assets::Icon;
use iced::advanced::{Clipboard, Layout, Shell, layout, mouse, overlay, renderer, widget};
use iced::widget::{Space, button, column, container, hover, row, scrollable, text, tooltip};
use iced::{
    Alignment, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector,
};

const ROW_SPACING: f32 = 2.0;
const CLOSE_SIZE: f32 = 24.0;
const OPTION_SPACING: f32 = 12.0;
const CHECK_SIZE: f32 = 16.0;
const OPTION_INSET: f32 = 10.0;
const MENU_INSET: f32 = 7.0;
const SCROLLBAR_WIDTH: f32 = 4.0;
const GAP: f32 = 6.0;
const EDGE: f32 = 8.0;
const SCROLL_ID: &str = "settings-select-menu";

#[derive(Clone, Copy)]
pub(super) struct MenuLayout {
    row_height: f32,
    padding: f32,
    max_height: f32,
    pub within_window: bool,
}

impl MenuLayout {
    pub const STANDARD: Self =
        Self { row_height: 36.0, padding: 6.0, max_height: 320.0, within_window: false };
    pub const ROOMY: Self =
        Self { row_height: 42.0, max_height: 400.0, within_window: true, ..Self::STANDARD };
    pub const COMPACT_TAB: Self =
        Self { row_height: 26.0, padding: 4.0, within_window: true, ..Self::STANDARD };
}

pub(super) fn content<'a, Message: Clone + 'a>(
    labels: &[String],
    selected: Option<usize>,
    keyboard: Option<usize>,
    menu_layout: MenuLayout,
    option_tooltips: Option<(&[String], tooltip::Position)>,
    on_selected: &'a dyn Fn(usize) -> Message,
    on_close: Option<&'a dyn Fn(usize) -> Message>,
) -> Element<'a, Message> {
    let close_row_padding = ((menu_layout.row_height - CLOSE_SIZE) / 2.0).min(6.0);
    let close_option_padding = Padding::from([close_row_padding, 10.0]).right(5.0);
    let items = labels.iter().enumerate().map(|(index, label)| {
        let mut line = row![Label::new(label.clone())]
            .spacing(OPTION_SPACING)
            .height(Length::Fill)
            .align_y(Alignment::Center);
        if selected == Some(index) {
            line = line.push(icon_svg(Icon::Check, CHECK_SIZE).style(styles::icon));
        } else if on_close.is_none() {
            line = line.push(Space::new().width(CHECK_SIZE).height(CHECK_SIZE));
        }
        let button = if let Some(close) = on_close {
            let close =
                button(container(icon_svg(Icon::X, 14.0).style(styles::icon)).center(Length::Fill))
                    .on_press_with(move || close(index))
                    .style(button::text)
                    .padding(0)
                    .width(CLOSE_SIZE)
                    .height(CLOSE_SIZE);
            let label = container(line.push(Space::new().width(CLOSE_SIZE)))
                .padding(close_option_padding);
            let close = container(close)
                .padding(close_option_padding)
                .align_right(Length::Fill)
                .center_y(Length::Fill);
            button(hover(label, close)).padding(0)
        } else {
            button(line).padding([6.0, OPTION_INSET])
        };
        let button = button
            .on_press_with(move || on_selected(index))
            .width(Length::Fill)
            .height(menu_layout.row_height)
            .style(|theme: &Theme, _| button::Style {
                text_color: theme.palette().text,
                ..Default::default()
            });
        let option = Element::new(MenuOption {
            button: button.into(),
            keyboard_highlight: keyboard.map(|focused| focused == index),
        });
        if let Some((tooltips, position)) = option_tooltips
            && let Some(details) = tooltips.get(index)
        {
            let label = text(details.clone())
                .size(13)
                .shaping(text::Shaping::Advanced)
                .wrapping(text::Wrapping::WordOrGlyph);
            tooltip(option, container(label).max_width(420), position)
                .gap(8)
                .padding(8)
                .style(tooltip_dark_style)
                .into()
        } else {
            option
        }
    });
    container(
        scrollable(container(column(items).spacing(ROW_SPACING)).padding([0.0, MENU_INSET]))
            .id(SCROLL_ID)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(SCROLLBAR_WIDTH).scroller_width(SCROLLBAR_WIDTH),
            ))
            .height(Length::Shrink),
    )
    .padding([menu_layout.padding, 0.0])
    .style(styles::card)
    .into()
}

pub(super) struct SelectMenu<'a, Message> {
    pub content: Element<'a, Message>,
    pub tree: &'a mut widget::Tree,
    pub state: &'a mut MenuState,
    pub focused: &'a mut bool,
    pub anchor: Rectangle,
    pub min_width: f32,
    pub attached_labels: Option<&'a [String]>,
    pub viewport: Rectangle,
    pub on_selected: &'a dyn Fn(usize) -> Message,
    pub option_count: usize,
    pub menu_layout: MenuLayout,
    pub align_right: bool,
}

impl<Message> SelectMenu<'_, Message> {
    fn close(&mut self, shell: &mut Shell<'_, Message>) {
        self.state.open = false;
        shell.invalidate_layout();
        shell.request_redraw();
    }
}

impl<Message> overlay::Overlay<Message, Theme, Renderer> for SelectMenu<'_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        let window = Rectangle::with_size(bounds);
        let viewport = if self.menu_layout.within_window {
            window
        } else {
            self.viewport.intersection(&window).unwrap_or_default()
        };
        let gap = if self.attached_labels.is_some() { 0.0 } else { GAP };
        let below =
            (viewport.y + viewport.height - EDGE - self.anchor.y - self.anchor.height - gap)
                .max(0.0);
        let above = (self.anchor.y - gap - viewport.y - EDGE).max(0.0);
        let row_height = self.menu_layout.row_height;
        let wanted = (self.option_count as f32 * (row_height + ROW_SPACING) - ROW_SPACING
            + self.menu_layout.padding * 2.0)
            .min(self.menu_layout.max_height);
        let upwards = below < wanted && above > below;
        let height = wanted.min(if upwards { above } else { below });
        let max_width = (viewport.width - EDGE * 2.0).max(0.0);
        let mut width = self.anchor.width.max(self.min_width);
        if let Some(labels) = self.attached_labels {
            let insets =
                2.0 * (MENU_INSET + OPTION_INSET) + OPTION_SPACING + CHECK_SIZE + SCROLLBAR_WIDTH;
            let limits = layout::Limits::new(
                Size::ZERO,
                Size::new((max_width - insets).max(0.0), row_height),
            );
            for label in labels {
                let mut label: Element<'_, Message> =
                    SingleLineLabel::new(label.clone(), super::SETTINGS_CONTROL_TEXT_SIZE)
                        .shrink()
                        .into();
                let mut tree = widget::Tree::new(label.as_widget());
                let node = label.as_widget_mut().layout(&mut tree, renderer, &limits);
                width = width.max(node.size().width.ceil() + insets);
            }
        }
        let width = width.min(max_width);
        let node = self.content.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, height)).width(Length::Fixed(width)),
        );
        let x = if self.align_right {
            self.anchor.x + self.anchor.width - node.size().width
        } else {
            self.anchor.x
        };
        let x = x.clamp(
            viewport.x + EDGE,
            (viewport.x + viewport.width - EDGE - width).max(viewport.x + EDGE),
        );
        let y = if upwards {
            self.anchor.y - gap - node.size().height
        } else {
            self.anchor.y + self.anchor.height + gap
        };
        let node = node.move_to(Point::new(x, y));
        if self.state.scroll_to_option {
            self.state.scroll_to_option = false;
            let index = self.state.keyboard_option.unwrap_or(0);
            let offset =
                (index as f32 * (row_height + ROW_SPACING) - (height - row_height) / 2.0).max(0.0);
            let mut operation = widget::operation::scrollable::scroll_to::<()>(
                widget::Id::from(SCROLL_ID),
                widget::operation::scrollable::AbsoluteOffset { x: None, y: Some(offset) },
            );
            self.content.as_widget_mut().operate(
                self.tree,
                Layout::new(&node),
                renderer,
                &mut operation,
            );
        }
        node
    }
    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        use iced::keyboard::{Event as KeyEvent, Key, key::Named};
        if let Event::Keyboard(KeyEvent::KeyPressed { key, repeat, .. }) = event {
            match key {
                Key::Named(Named::Tab) => {
                    self.close(shell);
                    return;
                }
                Key::Named(Named::Escape) => {
                    self.close(shell);
                }
                Key::Named(Named::Enter | Named::Space) => {
                    if !repeat {
                        if let Some(index) = self.state.keyboard_option {
                            shell.publish((self.on_selected)(index));
                        }
                        self.close(shell);
                    }
                }
                Key::Named(Named::ArrowDown | Named::ArrowUp | Named::Home | Named::End) => {
                    let index = self.state.keyboard_option;
                    self.state.keyboard_option = Some(match key {
                        Key::Named(Named::ArrowDown) => {
                            index.map_or(0, |i| (i + 1).min(self.option_count - 1))
                        }
                        Key::Named(Named::ArrowUp) => {
                            index.map_or(self.option_count - 1, |i| i.saturating_sub(1))
                        }
                        Key::Named(Named::Home) => 0,
                        _ => self.option_count - 1,
                    });
                    self.state.scroll_to_option = true;
                    shell.invalidate_layout();
                    shell.request_redraw();
                }
                _ => {}
            }
            shell.capture_event();
            return;
        }
        let pressed = match event {
            Event::Mouse(mouse::Event::ButtonPressed(_)) => cursor.position(),
            Event::Touch(iced::touch::Event::FingerPressed { position, .. }) => Some(*position),
            _ => None,
        };
        if let Some(point) = pressed.filter(|point| !layout.bounds().contains(*point)) {
            if !self.anchor.contains(point) {
                *self.focused = false;
            }
            self.close(shell);
            shell.capture_event();
            return;
        }
        if matches!(event, Event::Window(iced::window::Event::Unfocused)) {
            *self.focused = false;
            self.close(shell);
            return;
        }
        if matches!(
            event,
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft)
        ) {
            if self.state.keyboard_option.take().is_some() {
                shell.invalidate_layout();
            }
            shell.request_redraw();
        }
        let mut messages = Vec::new();
        let mut local = Shell::new(&mut messages);
        self.content.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            &mut local,
            &layout.bounds(),
        );
        forward_shell(&local, shell);
        if let Some(message) = messages.into_iter().next() {
            shell.publish(message);
            self.close(shell);
        }
        if matches!(event, Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
        }
    }
    fn draw(
        &self,
        renderer: &mut Renderer,
        theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let viewport = if self.menu_layout.within_window { layout.bounds() } else { self.viewport };
        self.content
            .as_widget()
            .draw(self.tree, renderer, theme, defaults, layout, cursor, &viewport);
    }
    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            let viewport =
                if self.menu_layout.within_window { layout.bounds() } else { self.viewport };
            self.content
                .as_widget()
                .mouse_interaction(self.tree, layout, cursor, &viewport, renderer)
                .max(mouse::Interaction::Idle)
        } else {
            mouse::Interaction::Idle
        }
    }
    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.content.as_widget_mut().operate(self.tree, layout, renderer, operation);
    }

    fn overlay<'a>(
        &'a mut self,
        layout: Layout<'a>,
        renderer: &Renderer,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(self.tree, layout, renderer, &layout.bounds(), Vector::ZERO)
    }
}
