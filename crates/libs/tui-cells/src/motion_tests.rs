use pretty_assertions::assert_eq;

use super::*;

#[test]
fn reduced_motion_activity_indicator_uses_explicit_fallback() {
    assert_eq!(
        activity_indicator(
            None,
            MotionMode::Reduced,
            ReducedMotionIndicator::Hidden,
        ),
        None
    );
    assert_eq!(
        activity_indicator(
            None,
            MotionMode::Reduced,
            ReducedMotionIndicator::StaticBullet,
        ),
        Some("•".dim())
    );
}

#[test]
fn reduced_motion_shimmer_text_is_plain_text() {
    assert_eq!(shimmer_text("Loading", MotionMode::Reduced), vec!["Loading".into()]);
    assert_eq!(shimmer_text("", MotionMode::Reduced), Vec::<Span<'static>>::new());
}
