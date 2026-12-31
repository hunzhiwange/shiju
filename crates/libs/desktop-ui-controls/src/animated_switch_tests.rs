use super::orb::{ActivityOrb, Motion as OrbMotion};
use super::{
    BUTTON_RADIUS, BorderBeam, Motion as BeamMotion, PULSE_DURATION, animated_switch,
    with_border_beam,
};
use desktop_assets::assets::Icon;
use iced::time::{Duration, Instant};
use iced::widget::canvas::Program;
use iced::{Element, Event, Point, Rectangle, Size, Theme, mouse, window};

#[test]
fn border_beam_hover_only_idle_never_requests_redraw() {
    let bounds = Rectangle::with_size(Size::new(120.0, 32.0));
    let outside = mouse::Cursor::Available(Point::new(240.0, 100.0));
    let beam = BorderBeam {
        enabled: true,
        radius: BUTTON_RADIUS,
        hover_only: true,
        pulse_token: Some(false),
    };
    let mut state = BeamMotion::default();
    let t0 = Instant::now();

    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            bounds,
            mouse::Cursor::Unavailable,
        )
        .is_none(),
        "initial idle redraw must not schedule a follow-up frame"
    );
    assert!(state.lap_starts_at.is_none());

    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(240.0, 100.0) }),
            bounds,
            outside,
        )
        .is_none(),
        "moving cursor outside bounds must not trigger redraw"
    );

    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(50))),
            bounds,
            outside,
        )
        .is_none(),
        "subsequent idle redraws must not request redraws"
    );
    assert!(state.lap_starts_at.is_none());
}

#[test]
fn border_beam_animates_only_while_hovered_and_stops_on_exit() {
    let bounds = Rectangle::with_size(Size::new(120.0, 32.0));
    let inside = mouse::Cursor::Available(Point::new(40.0, 16.0));
    let outside = mouse::Cursor::Available(Point::new(200.0, 16.0));
    let beam = BorderBeam {
        enabled: true,
        radius: BUTTON_RADIUS,
        hover_only: true,
        pulse_token: Some(false),
    };
    let mut state = BeamMotion::default();
    let t0 = Instant::now();

    // Entering hover requests one redraw to start animation.
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(40.0, 16.0) }),
            bounds,
            inside,
        )
        .is_some()
    );
    // Further cursor motion inside bounds does not spam redraws beyond RedrawRequested cadence.
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(50.0, 16.0) }),
            bounds,
            inside,
        )
        .is_none()
    );

    // While hovered, RedrawRequested schedules the next animation frame.
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            bounds,
            inside,
        )
        .is_some()
    );
    assert_eq!(state.lap_starts_at, Some(t0));

    // Leaving hover clears animation state and triggers one cleanup redraw.
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved { position: Point::new(200.0, 16.0) }),
            bounds,
            outside,
        )
        .is_some()
    );
    assert!(state.lap_starts_at.is_none());

    // After hover exit, idle redraws stop completely.
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(32))),
            bounds,
            outside,
        )
        .is_none()
    );
    assert!(state.lap_starts_at.is_none());
}

#[test]
fn border_beam_state_toggle_plays_brief_pulse_then_stops_when_idle() {
    let bounds = Rectangle::with_size(Size::new(120.0, 32.0));
    let outside = mouse::Cursor::Unavailable;
    let initial = BorderBeam {
        enabled: true,
        radius: BUTTON_RADIUS,
        hover_only: true,
        pulse_token: Some(false),
    };
    let toggled = BorderBeam {
        enabled: true,
        radius: BUTTON_RADIUS,
        hover_only: true,
        pulse_token: Some(true),
    };
    let mut state = BeamMotion::default();
    let t0 = Instant::now();

    // First mount records initial token without starting a pulse.
    assert!(
        <BorderBeam as Program<()>>::update(
            &initial,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            bounds,
            outside,
        )
        .is_none()
    );

    // Flipping active state triggers a bounded transition pulse.
    let t1 = t0 + Duration::from_millis(50);
    assert!(
        <BorderBeam as Program<()>>::update(
            &toggled,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t1)),
            bounds,
            outside,
        )
        .is_some()
    );
    assert!(state.lap_starts_at.is_some());

    // Mid-pulse continues advancing progress.
    let t2 = t1 + Duration::from_millis(120);
    assert!(
        <BorderBeam as Program<()>>::update(
            &toggled,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t2)),
            bounds,
            outside,
        )
        .is_some()
    );
    assert!(state.progress > 0.0 && state.progress < 1.0);

    // Once PULSE_DURATION elapses, the pulse ends cleanly and idle redraws stop.
    let t3 = t1 + PULSE_DURATION;
    assert!(
        <BorderBeam as Program<()>>::update(
            &toggled,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t3)),
            bounds,
            outside,
        )
        .is_none()
    );
    assert!(state.lap_starts_at.is_none());
    assert_eq!(state.progress, 0.0);
}

#[test]
fn activity_orb_schedules_redraw_only_when_running() {
    let bounds = Rectangle::with_size(Size::new(28.0, 28.0));
    let cursor = mouse::Cursor::Unavailable;
    let t0 = Instant::now();
    let mut state = OrbMotion::default();

    let idle_orb = ActivityOrb { running: false };
    assert!(
        <ActivityOrb as Program<()>>::update(
            &idle_orb,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            bounds,
            cursor,
        )
        .is_none()
    );
    assert!(state.started_at.is_none());

    let running_orb = ActivityOrb { running: true };
    assert!(
        <ActivityOrb as Program<()>>::update(
            &running_orb,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            bounds,
            cursor,
        )
        .is_some()
    );
    assert_eq!(state.started_at, Some(t0));

    assert!(
        <ActivityOrb as Program<()>>::update(
            &idle_orb,
            &mut state,
            &Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(40))),
            bounds,
            cursor,
        )
        .is_none()
    );
    assert!(state.started_at.is_none());
    assert_eq!(state.progress, 0.0);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn activity_orb_and_border_beam_reuse_cached_geometry_when_unchanged() {
    use iced::advanced::renderer::Headless;
    use iced::{Font, Pixels, Renderer};

    let renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");

    // Static ActivityOrb reuses canvas::Cache across identical draws and invalidates on theme/size.
    let orb = ActivityOrb { running: false };
    let mut orb_state = OrbMotion::default();
    let orb_bounds = Rectangle::with_size(Size::new(28.0, 28.0));
    for _ in 0..4 {
        let geo: Vec<_> = <ActivityOrb as Program<()>>::draw(
            &orb,
            &orb_state,
            &renderer,
            &Theme::Dark,
            orb_bounds,
            mouse::Cursor::Unavailable,
        );
        assert_eq!(geo.len(), 1);
    }
    assert_eq!(orb_state.static_render_count.get(), 1);

    // Idle RedrawRequested must not discard the cached static orb geometry.
    assert!(
        <ActivityOrb as Program<()>>::update(
            &orb,
            &mut orb_state,
            &Event::Window(window::Event::RedrawRequested(Instant::now())),
            orb_bounds,
            mouse::Cursor::Unavailable,
        )
        .is_none()
    );
    let _ = <ActivityOrb as Program<()>>::draw(
        &orb,
        &orb_state,
        &renderer,
        &Theme::Dark,
        orb_bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(orb_state.static_render_count.get(), 1);

    // Theme change and bounds resize each invalidate the static orb cache.
    let _ = <ActivityOrb as Program<()>>::draw(
        &orb,
        &orb_state,
        &renderer,
        &Theme::Light,
        orb_bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(orb_state.static_render_count.get(), 2);

    let larger_bounds = Rectangle::with_size(Size::new(36.0, 36.0));
    let _ = <ActivityOrb as Program<()>>::draw(
        &orb,
        &orb_state,
        &renderer,
        &Theme::Light,
        larger_bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(orb_state.static_render_count.get(), 3);

    // BorderBeam emits zero geometry when idle hover-only, and caches geometry at identical progress.
    let beam = BorderBeam {
        enabled: true,
        radius: BUTTON_RADIUS,
        hover_only: true,
        pulse_token: Some(false),
    };
    let mut beam_state = BeamMotion::default();
    let beam_bounds = Rectangle::with_size(Size::new(120.0, 32.0));
    let idle_geo: Vec<_> = <BorderBeam as Program<()>>::draw(
        &beam,
        &beam_state,
        &renderer,
        &Theme::Dark,
        beam_bounds,
        mouse::Cursor::Unavailable,
    );
    assert!(idle_geo.is_empty());
    assert_eq!(beam_state.render_count.get(), 0);

    let inside = mouse::Cursor::Available(Point::new(30.0, 12.0));
    let t0 = Instant::now();
    assert!(
        <BorderBeam as Program<()>>::update(
            &beam,
            &mut beam_state,
            &Event::Window(window::Event::RedrawRequested(t0)),
            beam_bounds,
            inside,
        )
        .is_some()
    );
    for _ in 0..3 {
        let active_geo: Vec<_> = <BorderBeam as Program<()>>::draw(
            &beam,
            &beam_state,
            &renderer,
            &Theme::Dark,
            beam_bounds,
            inside,
        );
        assert_eq!(active_geo.len(), 1);
    }
    assert_eq!(beam_state.render_count.get(), 1);

    // Theme primary change invalidates the cached beam geometry.
    let _ = <BorderBeam as Program<()>>::draw(
        &beam,
        &beam_state,
        &renderer,
        &Theme::Light,
        beam_bounds,
        inside,
    );
    assert_eq!(beam_state.render_count.get(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn animated_switch_builds_and_stays_idle_without_hover() {
    use iced::advanced::clipboard;
    use iced::advanced::renderer::Headless;
    use iced::{Font, Pixels, Renderer};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");

    let view: Element<'_, ()> = animated_switch("Switch", Icon::Robot, false, Some(()));
    let mut ui = UserInterface::build(view, Size::new(160.0, 48.0), Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    let (state, _statuses) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(Instant::now()))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(messages.is_empty());
    assert!(
        matches!(state, iced_runtime::user_interface::State::Outdated)
            || matches!(
                state,
                iced_runtime::user_interface::State::Updated {
                    redraw_request: window::RedrawRequest::Wait,
                    ..
                }
            ),
        "idle animated_switch must not schedule continuous redraws, got {state:?}"
    );

    // Explicit hover_only=false on with_border_beam remains supported when requested.
    let explicit: Element<'_, ()> =
        with_border_beam(iced::widget::Space::new().width(80).height(24).into(), 8.0, true, false);
    std::hint::black_box(explicit);
}
