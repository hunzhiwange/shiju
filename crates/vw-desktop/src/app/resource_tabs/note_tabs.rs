use std::collections::HashMap;

/// The notebook and its pending edits stay shared. Only the focused editor
/// lives in the main slot used by the existing edit handlers.
#[derive(Default)]
pub(super) struct Tabs<T> {
    pub owner: Option<u64>,
    pub parked: HashMap<u64, T>,
}

impl<T: Default> Tabs<T> {
    // A file picker can finish after its tab has lost focus. Temporarily
    // exchange only the editors, leaving the actual focus owner unchanged.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn swap_for_import(&mut self, main: &mut T, target: Option<u64>) -> bool {
        if target == self.owner {
            return true;
        }
        let Some(editor) = target.and_then(|id| self.parked.get_mut(&id)) else {
            return false;
        };
        std::mem::swap(editor, main);
        true
    }

    pub fn get<'a>(&'a self, main: &'a T, id: u64) -> &'a T {
        self.parked.get(&id).unwrap_or(main)
    }

    pub fn mount(&mut self, main: &mut T, id: u64) -> bool {
        let Some(previous) = self.owner.replace(id) else { return false };
        if previous == id {
            return false;
        }
        let next = self.parked.remove(&id);
        let fresh = next.is_none();
        self.parked.insert(previous, std::mem::replace(main, next.unwrap_or_default()));
        fresh
    }

    pub fn ensure(&mut self, id: u64) -> Option<&mut T> {
        if self.owner == Some(id) {
            return None;
        }
        if self.owner.is_none() {
            self.owner = Some(id);
            return None;
        }
        match self.parked.entry(id) {
            std::collections::hash_map::Entry::Vacant(entry) => Some(entry.insert(T::default())),
            _ => None,
        }
    }

    pub fn close(&mut self, main: &mut T, id: u64) {
        self.parked.remove(&id);
        if self.owner == Some(id) {
            self.owner = self.parked.keys().next().copied();
            if let Some(next) = self.owner {
                *main = self.parked.remove(&next).expect("parked editor");
            }
        }
    }
}
