//! Overlay 定位组件。
//!
//! 本模块封装 Iced overlay 的定位、尺寸裁剪和外部点击关闭行为。

use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::{Element, Length};
use iced::{Event, Point, Rectangle, Size, Theme, Vector};

fn compute_left_position(
    position: Point,
    target_bounds: Rectangle,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
) -> Point {
    let mut x = position.x - gap - overlay_size.width;
    let mut y = position.y + (target_bounds.height / 2.0) - (overlay_size.height / 2.0);

    if snap_within_viewport {
        x = x.clamp(0.0, (viewport.width - overlay_size.width).max(0.0));
        y = y.clamp(0.0, (viewport.height - overlay_size.height).max(0.0));
    }

    Point::new(x, y)
}

fn compute_point_left_position(
    anchor: Point,
    viewport: Rectangle,
    overlay_size: Size,
    gap: f32,
    snap_within_viewport: bool,
) -> Point {
    let mut x = anchor.x - gap - overlay_size.width;
    let mut y = anchor.y - (overlay_size.height / 2.0);

    if snap_within_viewport {
        x = x.clamp(0.0, (viewport.width - overlay_size.width).max(0.0));
        y = y.clamp(0.0, (viewport.height - overlay_size.height).max(0.0));
    }

    Point::new(x, y)
}

pub struct LeftOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    gap: f32,
    // snap 开关让浮层在靠近窗口边缘时仍保持可见。
    snap_within_viewport: bool,
    on_close: Option<Message>,
}

pub struct PointLeftOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    anchor: Point,
    gap: f32,
    // snap 开关让浮层在靠近窗口边缘时仍保持可见。
    snap_within_viewport: bool,
    on_close: Option<Message>,
    // 被动提示浮层不应拦截底层控件的鼠标移动或滚轮事件。
    capture_events: bool,
}

impl<'a, Message, ThemeT, RendererT> LeftOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            gap: 0.0,
            // snap 开关让浮层在靠近窗口边缘时仍保持可见。
            snap_within_viewport: true,
            on_close: None,
        }
    }

    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn on_close(mut self, msg: Message) -> Self {
        self.on_close = Some(msg);
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }
}

impl<'a, Message, ThemeT, RendererT> PointLeftOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            anchor: Point::ORIGIN,
            gap: 0.0,
            // snap 开关让浮层在靠近窗口边缘时仍保持可见。
            snap_within_viewport: true,
            on_close: None,
            capture_events: true,
        }
    }

    pub fn show(mut self, show: bool) -> Self {
        self.show = show;
        self
    }

    pub fn anchor(mut self, anchor: Point) -> Self {
        self.anchor = anchor;
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn on_close(mut self, msg: Message) -> Self {
        self.on_close = Some(msg);
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }

    /// 设置浮层是否拦截鼠标事件。
    pub fn capture_events(mut self, capture: bool) -> Self {
        self.capture_events = capture;
        self
    }
}

impl<'a, Message, ThemeT, RendererT> From<LeftOverlay<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a + Clone,
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: LeftOverlay<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(widget)
    }
}

impl<'a, Message, ThemeT, RendererT> From<PointLeftOverlay<'a, Message, ThemeT, RendererT>>
    for Element<'a, Message, ThemeT, RendererT>
where
    Message: 'a + Clone,
    RendererT: iced::advanced::Renderer + 'a,
    ThemeT: 'a,
{
    fn from(widget: PointLeftOverlay<'a, Message, ThemeT, RendererT>) -> Self {
        Element::new(widget)
    }
}

#[path = "widget.rs"]
mod widget_impl;
mod point_widget;
mod overlay_element;
use overlay_element::{LeftOverlayElement, PointLeftOverlayElement};

#[cfg(test)]
mod tests;
