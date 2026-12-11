//! Display order is independent of the IDs used by live terminal and gateway sessions.
use std::collections::BTreeSet;

pub fn restore(saved: &[u64], live: impl Iterator<Item = u64>) -> Vec<u64> {
    let mut remaining: BTreeSet<_> = live.collect();
    let mut order: Vec<_> = saved.iter().copied().filter(|id| remaining.remove(id)).collect();
    // Older layouts have no explicit order and used ascending IDs.
    order.extend(remaining);
    order
}

/// Move to the target's slot, leaving slots belonging to other surfaces untouched.
pub fn move_to(order: &mut [u64], source: u64, target: u64, visible: impl Fn(u64) -> bool) -> bool {
    if source == target || !visible(source) || !visible(target) {
        return false;
    }
    let index = |id| order.iter().position(|&group| group == id);
    let (Some(mut from), Some(to)) = (index(source), index(target)) else {
        return false;
    };
    let mut next = from;
    while next != to {
        if next < to {
            next += 1;
        } else {
            next -= 1;
        }
        if visible(order[next]) {
            order.swap(from, next);
            from = next;
        }
    }
    true
}

pub fn after_close(mut ids: impl Iterator<Item = u64>, active: u64) -> Option<u64> {
    let mut previous = None;
    while let Some(id) = ids.next() {
        if id == active {
            return ids.next().or(previous);
        }
        previous = Some(id);
    }
    None
}
