use super::{Id, Instant, Level, RedrawRequest, RedrawSchedule};
use crate::core::time::Duration;
use crate::redraw::{Batch, preserve_all, preserve_background};

#[test]
fn inactive_windows_paint_content_immediately_without_scheduling_an_animation()
{
    let mut redraw = RedrawSchedule::default();
    assert!(!redraw.animates());
    for _ in 0..5 {
        assert!(!redraw.request(RedrawRequest::Wait));
        assert!(!redraw.request(RedrawRequest::At(Instant::now())));
        assert_eq!(redraw.at, None);
    }
    assert!(redraw.request(RedrawRequest::NextFrame));
    assert_eq!(redraw.at, None);
}

#[test]
fn focus_loss_cancels_pending_animation_and_focus_resumes_it() {
    let mut redraw = RedrawSchedule {
        focused: true,
        ..Default::default()
    };
    let next = Instant::now() + Duration::from_millis(16);
    assert!(!redraw.request(RedrawRequest::At(next)));
    assert_eq!(redraw.at, Some(next));
    redraw.focused = false;
    assert!(redraw.request(RedrawRequest::NextFrame));
    assert_eq!(redraw.at, None);
    assert!(!redraw.animates());
    redraw.focused = true;
    assert!(redraw.animates());
    assert!(redraw.request(RedrawRequest::NextFrame));
}

#[test]
fn occlusion_drops_timers_until_the_window_is_revealed() {
    let mut redraw = RedrawSchedule {
        focused: true,
        ..Default::default()
    };
    assert!(!redraw.request(RedrawRequest::At(Instant::now())));
    assert!(redraw.at.is_some());
    redraw.set_occluded(true);
    assert!(!redraw.request(RedrawRequest::NextFrame));
    assert!(!redraw.request(RedrawRequest::At(Instant::now())));
    assert_eq!(redraw.at, None);
    redraw.set_occluded(false);
    assert!(redraw.request(RedrawRequest::NextFrame));
}

#[test]
fn visible_always_on_top_windows_can_animate_without_focus() {
    let redraw = RedrawSchedule {
        level: Level::AlwaysOnTop,
        ..Default::default()
    };
    assert!(redraw.animates());
}

#[test]
fn one_content_update_wins_over_idle_polls_in_either_order() {
    let first = Id::unique();
    let second = Id::unique();
    let mut batch = Batch::default();
    batch.update(|| preserve_background([first, second]));
    assert!(batch.preserves(first, false) && batch.preserves(second, false));
    assert!(!batch.preserves(first, true));
    batch.update(|| preserve_background([second]));
    batch.update(|| preserve_background([first, second]));
    assert!(!batch.preserves(first, false));
    assert!(batch.preserves(second, false));
    // Unannotated programs keep the normal Iced fallback.
    batch.update(|| ());
    assert!(!batch.preserves(second, false));
}

#[test]
fn empty_polls_preserve_focus_but_never_cancel_a_real_update() {
    let id = Id::unique();
    let mut batch = Batch::default();
    batch.update(preserve_all);
    assert!(batch.preserves(id, true));
    assert!(batch.preserves(id, false));
    batch.update(|| ());
    batch.update(preserve_all);
    assert!(!batch.preserves(id, true));
    assert!(!batch.preserves(id, false));
}

#[test]
fn redraw_hints_are_local_to_each_update() {
    let id = Id::unique();
    preserve_background([id]);
    let mut outer = Batch::default();
    outer.update(|| {
        let mut inner = Batch::default();
        inner.update(|| preserve_background([id]));
        assert!(inner.preserves(id, false));
    });
    assert!(!outer.preserves(id, false));
}

#[test]
fn rebuilt_interface_requests_redraw_on_interaction_until_status_synced() {
    let mut redraw = RedrawSchedule::default();
    let later = Instant::now() + Duration::from_millis(16);
    assert_eq!(
        redraw.interaction_redraw(RedrawRequest::Wait),
        RedrawRequest::Wait
    );

    redraw.mark_interface_rebuilt();
    assert_eq!(
        redraw.interaction_redraw(RedrawRequest::Wait),
        RedrawRequest::NextFrame
    );
    assert_eq!(
        redraw.interaction_redraw(RedrawRequest::At(later)),
        RedrawRequest::NextFrame
    );

    redraw.mark_status_synced();
    assert_eq!(
        redraw.interaction_redraw(RedrawRequest::Wait),
        RedrawRequest::Wait
    );
    assert_eq!(
        redraw.interaction_redraw(RedrawRequest::At(later)),
        RedrawRequest::At(later)
    );
}
