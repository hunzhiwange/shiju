mod overlay_element;
mod widget;

#[cfg(test)]
#[path = "overlay_element_tests.rs"]
mod overlay_element_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "widget_tests.rs"]
mod widget_tests;

use self::overlay_element::{AboveOverlayElement, PointAboveOverlayElement};
use iced::{Element, Point, Theme, alignment::Horizontal};

pub struct AboveOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    gap: f32,
    snap_within_viewport: bool,
    on_close: Option<Message>,
    block_background_events: bool,
    align_x: Horizontal,
    flip_if_clipped: bool,
}

pub struct PointAboveOverlay<'a, Message, ThemeT = Theme, RendererT = iced::Renderer> {
    content: Element<'a, Message, ThemeT, RendererT>,
    overlay: Element<'a, Message, ThemeT, RendererT>,
    show: bool,
    anchor: Point,
    gap: f32,
    snap_within_viewport: bool,
    on_close: Option<Message>,
}

impl<'a, Message, ThemeT, RendererT> AboveOverlay<'a, Message, ThemeT, RendererT> {
    pub fn new(
        content: impl Into<Element<'a, Message, ThemeT, RendererT>>,
        overlay: impl Into<Element<'a, Message, ThemeT, RendererT>>,
    ) -> Self {
        Self {
            content: content.into(),
            overlay: overlay.into(),
            show: false,
            gap: 0.0,
            snap_within_viewport: true,
            on_close: None,
            block_background_events: false,
            align_x: Horizontal::Left,
            flip_if_clipped: false,
        }
    }

    pub fn align_x(mut self, align_x: Horizontal) -> Self {
        self.align_x = align_x;
        self
    }

    pub fn flip_if_clipped(mut self) -> Self {
        self.flip_if_clipped = true;
        self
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

    pub fn block_background_events(mut self, block: bool) -> Self {
        self.block_background_events = block;
        self
    }

    pub fn snap_within_viewport(mut self, snap: bool) -> Self {
        self.snap_within_viewport = snap;
        self
    }
}

impl<'a, Message, ThemeT, RendererT> PointAboveOverlay<'a, Message, ThemeT, RendererT> {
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
            snap_within_viewport: true,
            on_close: None,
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
}
