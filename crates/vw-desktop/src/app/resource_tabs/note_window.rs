use super::Message;
use iced::{Size, Task, window};

const FOLDED_HEIGHT: f32 = 36.0;
const FOLDED_MIN_SIZE: Size = Size::new(180.0, FOLDED_HEIGHT);
// The native API takes a maximum for both axes. Use a finite width that
// leaves room for horizontal resizing while keeping the height fixed.
const FOLDED_MAX_SIZE: Size = Size::new(16_384.0, FOLDED_HEIGHT);

pub(super) fn level(pinned: bool) -> window::Level {
    if pinned { window::Level::AlwaysOnTop } else { window::Level::Normal }
}

// Change the constraints in order so the OS can actually shrink the native
// content area, then restore the size chosen by the user.
pub(super) fn fold(
    id: window::Id,
    expanded: &mut Option<Size>,
    size: Option<Size>,
    minimum: Size,
) -> Task<Message> {
    match (*expanded, size) {
        (None, Some(size)) => {
            let width = size.width.max(minimum.width);
            *expanded = Some(Size::new(width, size.height.max(minimum.height)));
            let folded = Size::new(width, FOLDED_HEIGHT);
            window::set_min_size(id, Some(FOLDED_MIN_SIZE))
                .chain(window::resize(id, folded))
                .chain(window::set_max_size(id, Some(FOLDED_MAX_SIZE)))
        }
        (Some(previous), None) => {
            *expanded = None;
            window::set_max_size(id, None)
                .chain(window::set_min_size(id, Some(minimum)))
                .chain(window::resize(id, previous))
        }
        _ => Task::none(),
    }
}
