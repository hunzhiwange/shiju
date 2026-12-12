use super::*;
use pretty_assertions::assert_eq;
use ratatui::text::Line;
use std::path::PathBuf;

fn test_cwd() -> PathBuf {
    std::env::temp_dir()
}

#[test]
fn drain_n_clamps_to_available_lines() {
    let mut state = StreamState::new(None, &test_cwd());
    state.enqueue(vec![HyperlinkLine::new(Line::from("one"))]);

    let drained = state.drain_n(8);
    assert_eq!(drained, vec![HyperlinkLine::new(Line::from("one"))]);
    assert!(state.is_idle());
}
