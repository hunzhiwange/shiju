#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatScrollUpdateOutcome {
    pub visible_range: (usize, usize),
    pub pending_chunk_starts: Vec<usize>,
    pub measure_visible_messages: bool,
    pub viewport_or_offset_changed: bool,
}

pub fn follows_tail(
    scroll_top_px: f32,
    next_offset_y: f32,
    absolute_offset_y: f32,
    viewport_changed: bool,
    matches_turn_focus: bool,
    within_hold_window: bool,
    auto_scroll: bool,
) -> bool {
    let scrolled_up = !viewport_changed
        && absolute_offset_y.max(0.0) + 1.0 < scroll_top_px
        && next_offset_y < 0.999;
    let scrolled_down =
        !viewport_changed && absolute_offset_y > scroll_top_px + 1.0;
    let remaining_px = if next_offset_y > 0.0 {
        absolute_offset_y.max(0.0) * (1.0 - next_offset_y) / next_offset_y
    } else {
        f32::INFINITY
    };
    let near_tail = next_offset_y >= 0.975 || remaining_px <= 48.0;
    if matches_turn_focus || scrolled_up {
        false
    } else if within_hold_window && auto_scroll {
        next_offset_y >= 0.82
    } else if auto_scroll {
        next_offset_y >= 0.90
    } else {
        next_offset_y >= 0.999 || (scrolled_down && near_tail)
    }

}

pub fn changed_measured_height(current: f32, measured: f32) -> Option<f32> {
    if !measured.is_finite() {
        return None;
    }
    let height = measured.max(0.0);
    if (current - height).abs() <= 1.0 {
        None
    } else {
        Some(height)
    }
}
