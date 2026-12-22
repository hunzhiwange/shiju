use super::Message;
use iced::{Size, Task, window};

const FOLDED_HEIGHT: f32 = 36.0;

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
            window::set_min_size(id, Some(folded))
                .chain(window::resize(id, folded))
                .chain(window::set_max_size(id, Some(folded)))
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
