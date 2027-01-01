//! Per-window redraw hints for synchronous program updates.

use crate::core::window::Id;
use std::cell::RefCell;

thread_local! {
    static UNCHANGED: RefCell<Option<Vec<Id>>> = const { RefCell::new(None) };
}

/// Keep the last frame of the given unfocused windows for this update.
/// Call from `Program::update` only. Input and system redraws are independent.
pub fn preserve_background(windows: impl IntoIterator<Item = Id>) {
    UNCHANGED.with_borrow_mut(|slot| {
        if let Some(ids) = slot {
            ids.extend(windows);
        }
    });
}

/// An update processed a poll without changing any visible state. Keep all
/// frames, including the focused window. Other updates in the batch still win.
pub fn preserve_all() {
    UNCHANGED.set(None);
}

#[derive(Default)]
pub(crate) struct Batch {
    unchanged: Option<Vec<Id>>,
}

impl Batch {
    pub(crate) fn update<T>(&mut self, update: impl FnOnce() -> T) -> T {
        let previous = UNCHANGED.replace(Some(Vec::new()));
        let result = update();
        let Some(unchanged) = UNCHANGED.replace(previous) else {
            return result;
        };

        // One changed message wins over any number of unchanged ones.
        if let Some(ids) = &mut self.unchanged {
            ids.retain(|id| unchanged.contains(id));
        } else {
            self.unchanged = Some(unchanged);
        }
        result
    }

    pub(crate) fn preserves(&self, id: Id, focused: bool) -> bool {
        self.unchanged.as_ref().is_none_or(|ids| !focused && ids.contains(&id))
    }
}
