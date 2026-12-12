use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget};
use iced::widget::{container, mouse_area, row, text_input};
use iced::{Background, Border, Element, Length, Rectangle, Size, Theme};

use crate::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_text_input_style,
};

const PROP_INPUT_RADIUS: f32 = 8.0;

fn prop_text_input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let palette = theme.palette();
    let extended = theme.extended_palette();
    let focused = matches!(status, text_input::Status::Focused { .. });
    let border_color = if focused { palette.primary } else { extended.background.strong.color };
    let bg = if focused { extended.background.weak.color } else { extended.background.base.color };
    text_input::Style {
        background: Background::Color(bg),
        border: iced::Border { width: 1.0, color: border_color, radius: PROP_INPUT_RADIUS.into() },
        icon: palette.text.scale_alpha(0.5),
        placeholder: palette.text.scale_alpha(0.55),
        value: palette.text,
        selection: palette.primary.scale_alpha(0.30),
    }
}

pub struct NumberInput<'a, Message> {
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    precision: u8,
    sensitivity: f32,
    on_idle: Message,
    on_change: Box<dyn Fn(f32) -> Message + 'a>,
    style_variant: NumberInputStyleVariant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumberInputStyleVariant {
    PropertyPanel,
    Settings,
}

impl NumberInputStyleVariant {
    fn height(self) -> f32 {
        match self {
            Self::PropertyPanel => 26.0,
            Self::Settings => 40.0,
        }
    }
}

impl<'a, Message> NumberInput<'a, Message> {
    pub fn new(
        value: f32,
        min: f32,
        max: f32,
        step: f32,
        precision: u8,
        sensitivity: f32,
        on_idle: Message,
        on_change: impl Fn(f32) -> Message + 'a,
    ) -> Self {
        Self {
            value,
            min,
            max,
            step,
            precision: precision.min(4),
            sensitivity,
            on_idle,
            on_change: Box::new(on_change),
            style_variant: NumberInputStyleVariant::PropertyPanel,
        }
    }

    pub fn settings_style(mut self) -> Self {
        self.style_variant = NumberInputStyleVariant::Settings;
        self
    }
}

#[derive(Default, Clone)]
struct State {
    is_dragging: bool,
    is_focused: bool,
    has_dragged: bool,
    drag_anchor_x: f32,
    drag_start_value: f32,
    edit_buffer: Option<String>,
    caret: usize,
}

#[inline]
fn clamp(v: f32, min: f32, max: f32) -> f32 {
    v.max(min).min(max)
}

#[inline]
fn round_precision(v: f32, p: u8) -> f32 {
    let factor = 10f32.powi(p as i32);
    (v * factor).round() / factor
}

fn fmt_value(v: f32, p: u8) -> String {
    let r = round_precision(v, p);
    if p == 0 {
        format!("{}", r as i32)
    } else {
        let s = format!("{:.4}", r);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
}

impl<'a, Message, ThemeT, RendererT> Widget<Message, ThemeT, RendererT> for NumberInput<'a, Message>
where
    RendererT: iced::advanced::Renderer + iced::advanced::text::Renderer,
    ThemeT: iced::widget::text_input::Catalog,
{
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<State>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size { width: Length::Fill, height: Length::Fixed(self.style_variant.height()) }
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &RendererT,
        limits: &layout::Limits,
    ) -> layout::Node {
        let height = self.style_variant.height();
        let size = limits.resolve(Length::Fill, Length::Fixed(height), Size::new(0.0, height));
        layout::Node::new(size)
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        _renderer: &mut RendererT,
        _theme: &ThemeT,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &RendererT,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();

        match event {
            iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left)) => {
                if let Some(pos) = cursor.position() {
                    if bounds.contains(pos) {
                        state.is_focused = true;
                        if state.edit_buffer.is_none() {
                            state.is_dragging = true;
                            state.has_dragged = false;
                            state.drag_anchor_x = pos.x;
                            state.drag_start_value = self.value;
                        }
                    } else {
                        state.is_focused = false;
                        state.is_dragging = false;
                        if let Some(buffer) = state.edit_buffer.take()
                            && let Ok(v) = buffer.parse::<f32>()
                        {
                            let nv = clamp(v, self.min, self.max);
                            shell.publish((self.on_change)(nv));
                        }
                    }
                } else {
                    state.is_focused = false;
                    state.edit_buffer = None;
                }
            }

            iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => {
                let was_dragging = state.is_dragging;
                state.is_dragging = false;

                if was_dragging && !state.has_dragged {
                    let s = fmt_value(self.value, self.precision);
                    state.caret = s.len();
                    state.edit_buffer = Some(s);
                }
            }

            iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
                if state.is_dragging {
                    let dx = position.x - state.drag_anchor_x;
                    if dx.abs() > 2.0 {
                        state.has_dragged = true;
                        let mut nv = state.drag_start_value + dx * self.sensitivity;
                        nv = clamp(nv, self.min, self.max);
                        nv = round_precision(nv, self.precision);

                        state.edit_buffer = None;

                        if (nv - self.value).abs() > f32::EPSILON {
                            shell.publish((self.on_change)(nv));
                        }
                    }
                }
            }

            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed { key, text, .. })
                if state.is_focused => {
                    match key {
                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter) => {
                            if let Some(buffer) = state.edit_buffer.take()
                                && let Ok(v) = buffer.parse::<f32>()
                            {
                                let nv = clamp(v, self.min, self.max);
                                shell.publish((self.on_change)(nv));
                            }
                            state.is_focused = false;
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape) => {
                            state.edit_buffer = None;
                            state.is_focused = false;
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowUp) => {
                            let mut nv = self.value + self.step;
                            nv = clamp(nv, self.min, self.max);
                            nv = round_precision(nv, self.precision);
                            shell.publish((self.on_change)(nv));
                            state.edit_buffer = None;
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowDown) => {
                            let mut nv = self.value - self.step;
                            nv = clamp(nv, self.min, self.max);
                            nv = round_precision(nv, self.precision);
                            shell.publish((self.on_change)(nv));
                            state.edit_buffer = None;
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Backspace) => {
                            if let Some(buffer) = &mut state.edit_buffer {
                                if state.caret > 0 && state.caret <= buffer.len() {
                                    buffer.remove(state.caret - 1);
                                    state.caret -= 1;
                                }
                            } else {
                                let mut s = fmt_value(self.value, self.precision);
                                state.caret = s.len();
                                if state.caret > 0 {
                                    s.pop();
                                    state.caret -= 1;
                                }
                                state.edit_buffer = Some(s);
                            }
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Delete) => {
                            if let Some(buffer) = &mut state.edit_buffer {
                                if state.caret < buffer.len() {
                                    buffer.remove(state.caret);
                                }
                            } else {
                                let s = fmt_value(self.value, self.precision);
                                state.caret = 0;
                                state.edit_buffer = Some(s);
                            }
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowLeft) => {
                            if state.caret > 0 {
                                state.caret -= 1;
                            }
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::ArrowRight) => {
                            let len = state
                                .edit_buffer
                                .as_ref()
                                .map(|s| s.len())
                                .unwrap_or_else(|| fmt_value(self.value, self.precision).len());
                            if state.caret < len {
                                state.caret += 1;
                            }
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::Home) => {
                            state.caret = 0;
                        }

                        iced::keyboard::Key::Named(iced::keyboard::key::Named::End) => {
                            state.caret = state
                                .edit_buffer
                                .as_ref()
                                .map(|s| s.len())
                                .unwrap_or_else(|| fmt_value(self.value, self.precision).len());
                        }

                        iced::keyboard::Key::Character(s) => {
                            for c in s.chars() {
                                if c.is_ascii_digit() || c == '.' || c == '-' {
                                    if let Some(buffer) = state.edit_buffer.as_mut() {
                                        let pos = state.caret.min(buffer.len());
                                        buffer.insert(pos, c);
                                        state.caret = pos + 1;
                                    } else {
                                        state.edit_buffer = Some(c.to_string());
                                        state.caret = 1;
                                    }
                                }
                            }
                        }

                        _ => {
                            if let Some(t) = text {
                                for c in t.chars() {
                                    if c.is_ascii_digit() || c == '.' || c == '-' {
                                        if let Some(buffer) = state.edit_buffer.as_mut() {
                                            let pos = state.caret.min(buffer.len());
                                            buffer.insert(pos, c);
                                            state.caret = pos + 1;
                                        } else {
                                            state.edit_buffer = Some(c.to_string());
                                            state.caret = 1;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &widget::Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &RendererT,
    ) -> mouse::Interaction {
        mouse::Interaction::Idle
    }
}

impl<'a, Message: Clone + 'a> From<NumberInput<'a, Message>> for Element<'a, Message> {
    fn from(widget: NumberInput<'a, Message>) -> Self {
        let value = widget.value;
        let precision = widget.precision;
        let min = widget.min;
        let max = widget.max;
        let _step = widget.step;
        let _sensitivity = widget.sensitivity;
        let on_change = widget.on_change;
        let on_idle = widget.on_idle;
        let on_move = on_idle.clone();
        let style_variant = widget.style_variant;

        let display = fmt_value(value, precision);

        let (input_padding, text_size, height) = match style_variant {
            NumberInputStyleVariant::PropertyPanel => {
                (iced::Padding::ZERO, 12.0, Length::Fixed(style_variant.height()))
            }
            NumberInputStyleVariant::Settings => {
                (SETTINGS_CONTROL_PADDING.into(), SETTINGS_CONTROL_TEXT_SIZE, Length::Shrink)
            }
        };

        let input = text_input("", &display)
            .on_input(move |s| {
                let v = s.parse::<f32>().unwrap_or(value);
                let v = clamp(v, min, max);
                (on_change)(round_precision(v, precision))
            })
            .padding(input_padding)
            .size(text_size)
            .width(Length::Fill)
            .style(match style_variant {
                NumberInputStyleVariant::PropertyPanel => prop_text_input_style,
                NumberInputStyleVariant::Settings => settings_text_input_style,
            });

        let overlay = mouse_area(
            container(row![input].spacing(6))
                .width(Length::Fill)
                .height(height)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_move(move |_pos| on_move.clone())
        .on_press(on_idle.clone())
        .on_release(on_idle);

        let wrapper = container(overlay).width(Length::Fill).height(height);

        match style_variant {
            NumberInputStyleVariant::PropertyPanel => wrapper
                .style(|theme: &Theme| {
                    let p = theme.palette();
                    iced::widget::container::Style {
                        background: Some(Background::Color(p.background)),
                        border: Border {
                            width: 1.0,
                            color: p.background,
                            radius: PROP_INPUT_RADIUS.into(),
                        },
                        ..Default::default()
                    }
                })
                .into(),
            NumberInputStyleVariant::Settings => wrapper.into(),
        }
    }
}

#[cfg(test)]
#[path = "number_input_tests.rs"]
mod number_input_tests;

#[cfg(test)]
#[path = "number_input_ui_refresh_02_tests.rs"]
mod ui_refresh_02_tests;
