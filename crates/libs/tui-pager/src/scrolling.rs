pub(super) fn max_scroll_offset(content_height: usize, viewport_height: usize) -> usize {
    content_height.saturating_sub(viewport_height.max(1))
}

pub(super) fn clamp_offset(offset: usize, content_height: usize, viewport_height: usize) -> usize {
    offset.min(max_scroll_offset(content_height, viewport_height))
}

#[cfg(test)]
#[path = "scrolling_tests.rs"]
mod tests;
