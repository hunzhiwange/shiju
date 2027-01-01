use iced::{Color, Element};
use crate::app::Message;
use desktop_ui_controls::color_picker as controls;
pub use controls::{ColorFormat, Hsv, format_rgba_to_css, format_rgba_to_hex,
    hsla_to_rgba, parse_color, parse_css_color, rgba_to_hsla};

pub fn render_color_picker<'a, F, F2>(
    color: Color, format: ColorFormat, picking: bool,
    on_change: F, on_format_change: F2,
    on_eyedropper: impl Fn() -> Message + Clone + 'static,
) -> Element<'a, Message>
where
    F: Fn(Color) -> Message + Clone + 'static,
    F2: Fn(ColorFormat) -> Message + 'static,
{
    controls::render_color_picker(color, format, picking,
        controls::Message::ColorChanged, controls::Message::FormatChanged,
        || controls::Message::Eyedropper,
    ).map(move |message| match message {
        controls::Message::None | controls::Message::ColorCommitted(_) => Message::None,
        controls::Message::ColorChanged(color) => on_change(color),
        controls::Message::FormatChanged(format) => on_format_change(format),
        controls::Message::Eyedropper => on_eyedropper(),
    })
}

pub fn render_mini_color_picker<'a, F, F2>(
    color: Color, format: ColorFormat, picking: bool,
    on_change: F, on_format_change: F2,
    on_eyedropper: impl Fn() -> Message + Clone + 'static,
) -> Element<'a, Message>
where
    F: Fn(Color) -> Message + Clone + 'static,
    F2: Fn(ColorFormat) -> Message + 'static,
{
    controls::render_mini_color_picker(color, format, picking,
        controls::Message::ColorChanged, controls::Message::FormatChanged,
        || controls::Message::Eyedropper,
    ).map(move |message| match message {
        controls::Message::None | controls::Message::ColorCommitted(_) => Message::None,
        controls::Message::ColorChanged(color) => on_change(color),
        controls::Message::FormatChanged(format) => on_format_change(format),
        controls::Message::Eyedropper => on_eyedropper(),
    })
}

#[derive(Clone)]
pub struct ScreenColorAction(std::sync::Arc<dyn Fn(String) -> Message + Send + Sync>);

impl std::fmt::Debug for ScreenColorAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ScreenColorAction")
    }
}

impl ScreenColorAction {
    pub(crate) fn apply(&self, hex: String) -> Message {
        (self.0)(hex.to_ascii_uppercase())
    }
}

pub(crate) fn sample_action(
    selected: impl Fn(String) -> Message + Send + Sync + 'static,
) -> Message {
    Message::SampleScreenColor(ScreenColorAction(std::sync::Arc::new(selected)))
}

pub(crate) fn sample_screen_color(
    selected: impl Fn(String) -> Message + Send + 'static,
) -> iced::Task<Message> {
    #[cfg(target_os = "macos")]
    {
        use block2::RcBlock;
        use objc2_app_kit::{NSColor, NSColorSampler, NSColorSpace};
        use std::cell::Cell;

        let (sender, receiver) = tokio::sync::oneshot::channel();
        dispatch2::DispatchQueue::main().exec_async(move || {
            let sender = Cell::new(Some(sender));
            let handler = RcBlock::new(move |color: *mut NSColor| {
                // AppKit supplies a borrowed color for this callback, or nil on Escape.
                let Some(color) = (unsafe { color.as_ref() }) else { return };
                let Some(rgb) = color.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) else {
                    return;
                };
                let channel = |value: f64| (value * 255.0).round() as u8;
                let hex = format!(
                    "#{:02x}{:02x}{:02x}",
                    channel(rgb.redComponent()),
                    channel(rgb.greenComponent()),
                    channel(rgb.blueComponent()),
                );
                if let Some(sender) = sender.take() {
                    let _ = sender.send(hex);
                }
            });
            // AppKit retains the sampler and copies the block until the session ends.
            unsafe { NSColorSampler::new().showSamplerWithSelectionHandler(&handler) };
        });
        iced::Task::perform(receiver, move |result| result.map_or(Message::None, &selected))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = selected;
        iced::Task::none()
    }
}
