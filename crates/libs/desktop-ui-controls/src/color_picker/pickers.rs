//! 颜色选择器属性模块，负责颜色解析、格式转换和拾色控件渲染。

use iced::widget::canvas::{Action, Event, Geometry, Program};
use iced::{Color, Point, Rectangle, Theme, mouse, touch, window};

use crate::color_picker::Message;

use super::hsv::Hsv;

fn cursor_position_inclusive(cursor: mouse::Cursor, bounds: Rectangle) -> Option<Point> {
    let position = cursor.position()?;
    if position.x < bounds.x
        || position.y < bounds.y
        || position.x > bounds.x + bounds.width
        || position.y > bounds.y + bounds.height
    {
        return None;
    }

    Some(Point::new(
        (position.x - bounds.x).clamp(0.0, bounds.width),
        (position.y - bounds.y).clamp(0.0, bounds.height),
    ))
}

fn saturation_value_at(hsv: Hsv, position: Point, bounds: Rectangle) -> Hsv {
    let s = (position.x / bounds.width.max(f32::EPSILON)).clamp(0.0, 1.0);
    let v = 1.0 - (position.y / bounds.height.max(f32::EPSILON)).clamp(0.0, 1.0);
    Hsv { s, v, ..hsv }
}

/// SaturationValuePicker 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct SaturationValuePicker {
    pub hsv: Hsv,
    pub on_change: Box<dyn Fn(Hsv) -> Message>,
}

#[derive(Default)]
/// SaturationValueState 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct SaturationValueState {
    pub is_dragging: bool,
}

impl Program<Message> for SaturationValuePicker {
    type State = SaturationValueState;

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let _ = (renderer, bounds);
        vec![]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let cursor_position = cursor_position_inclusive(cursor, bounds)?;

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.is_dragging = true;
                let new_hsv = saturation_value_at(self.hsv, cursor_position, bounds);
                return Some(Action::publish((self.on_change)(new_hsv)));
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.is_dragging {
                    state.is_dragging = false;
                    return Some(Action::publish((self.on_change)(self.hsv)));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
                if state.is_dragging => {
                    let new_hsv = saturation_value_at(self.hsv, cursor_position, bounds);
                    return Some(Action::publish((self.on_change)(new_hsv)));
                }
            _ => {}
        }

        None
    }
}

pub(super) struct SaturationValueCommitPicker {
    pub hsv: Hsv,
}

#[derive(Default)]
pub(super) struct SaturationValueCommitState {
    drag: Option<SaturationValueDrag>,
}

struct SaturationValueDrag {
    finger: Option<touch::Finger>,
    initial: Hsv,
    color: Color,
}

enum DragPhase {
    Press,
    Move,
    Release,
    Cancel,
}

impl Program<Message> for SaturationValueCommitPicker {
    type State = SaturationValueCommitState;

    fn draw(
        &self,
        _state: &Self::State,
        _renderer: &iced::Renderer,
        _theme: &Theme,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        Vec::new()
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        use DragPhase::{Cancel, Move, Press, Release};

        let (phase, finger, position) = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                (Press, None, cursor.position())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => (Move, None, cursor.position()),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                (Release, None, cursor.position())
            }
            Event::Touch(touch::Event::FingerPressed { id, position }) => {
                (Press, Some(*id), Some(*position))
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) => {
                (Move, Some(*id), Some(*position))
            }
            Event::Touch(touch::Event::FingerLifted { id, position }) => {
                (Release, Some(*id), Some(*position))
            }
            Event::Touch(touch::Event::FingerLost { id, .. }) => (Cancel, Some(*id), None),
            Event::Window(window::Event::Unfocused) => {
                let drag = state.drag.take()?;
                return Some(Action::publish(Message::ColorChanged(drag.initial.to_color())));
            }
            _ => return None,
        };

        if matches!(phase, Press) {
            if state.drag.is_some() {
                return None;
            }
            let point = cursor_position_inclusive(mouse::Cursor::Available(position?), bounds)?;
            let color = saturation_value_at(self.hsv, point, bounds).to_color();
            state.drag = Some(SaturationValueDrag { finger, initial: self.hsv, color });
            return Some(Action::publish(Message::ColorChanged(color)).and_capture());
        }

        let drag = state.drag.as_mut().filter(|drag| drag.finger == finger)?;
        if let Some(position) = position {
            let point = Point::new(position.x - bounds.x, position.y - bounds.y);
            drag.color = saturation_value_at(drag.initial, point, bounds).to_color();
        }
        let message = match phase {
            Move => Message::ColorChanged(drag.color),
            Release => Message::ColorCommitted(state.drag.take()?.color),
            Cancel => Message::ColorChanged(state.drag.take()?.initial.to_color()),
            Press => unreachable!(),
        };
        Some(Action::publish(message).and_capture())
    }
}

/// HuePicker 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct HuePicker {
    pub hsv: Hsv,
    pub on_change: Box<dyn Fn(Hsv) -> Message>,
}

#[derive(Default)]
/// HueState 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct HueState {
    pub is_dragging: bool,
}

impl Program<Message> for HuePicker {
    type State = HueState;

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let _ = (renderer, bounds, self.hsv);
        vec![]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let cursor_position = cursor_position_inclusive(cursor, bounds)?;

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.is_dragging = true;
                let h = (cursor_position.x / bounds.width).clamp(0.0, 1.0) * 360.0;

                let new_hsv = Hsv { h, ..self.hsv };
                return Some(Action::publish((self.on_change)(new_hsv)));
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.is_dragging {
                    state.is_dragging = false;
                    return Some(Action::publish((self.on_change)(self.hsv)));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
                if state.is_dragging => {
                    let h = (cursor_position.x / bounds.width).clamp(0.0, 1.0) * 360.0;

                    let new_hsv = Hsv { h, ..self.hsv };
                    return Some(Action::publish((self.on_change)(new_hsv)));
                }
            _ => {}
        }

        None
    }
}

/// AlphaPicker 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct AlphaPicker {
    pub rgb: iced::Color,
    pub alpha: f32,
    pub on_change: Box<dyn Fn(f32) -> Message>,
}

#[derive(Default)]
/// AlphaState 状态结构，保存当前 UI 或导入流程需要跨消息传递的数据。
pub struct AlphaState {
    pub is_dragging: bool,
}

impl Program<Message> for AlphaPicker {
    type State = AlphaState;

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let _ = (renderer, bounds, self.alpha, self.rgb);
        vec![]
    }

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let cursor_position = cursor_position_inclusive(cursor, bounds)?;

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                state.is_dragging = true;
                let v = (cursor_position.x / bounds.width).clamp(0.0, 1.0);
                Some(Action::publish((self.on_change)(v)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.is_dragging {
                    state.is_dragging = false;
                    Some(Action::publish((self.on_change)(self.alpha)))
                } else {
                    None
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if state.is_dragging {
                    let v = (cursor_position.x / bounds.width).clamp(0.0, 1.0);
                    Some(Action::publish((self.on_change)(v)))
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "pickers_tests.rs"]
mod pickers_tests;
