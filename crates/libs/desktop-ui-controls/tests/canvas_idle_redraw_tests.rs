#![cfg(not(target_arch = "wasm32"))]

use desktop_assets::assets::Icon;
use desktop_theme::AmbientGlowStyle;
use desktop_ui_controls::animated_switch::{activity_orb, animated_switch, with_border_beam};
use desktop_ui_controls::glass::AmbientGlowProgram;
use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::time::{Duration, Instant};
use iced::widget::canvas::Program;
use iced::{
    Color, Element, Event, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, mouse, window,
};
use iced_runtime::user_interface::{Cache, State, UserInterface};

fn redraw_request(state: State) -> window::RedrawRequest {
    match state {
        State::Updated { redraw_request, .. } => redraw_request,
        State::Outdated => panic!("expected updated user interface state, got Outdated"),
    }
}

#[tokio::test]
async fn animated_switch_stays_idle_without_hover_animates_on_hover_and_stops_on_exit() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Size::new(140.0, 36.0);
    let outside = mouse::Cursor::Available(Point::new(300.0, 200.0));
    let inside = mouse::Cursor::Available(Point::new(40.0, 18.0));
    let t0 = Instant::now();

    let view: Element<'_, ()> = animated_switch("Mode", Icon::Robot, false, Some(()));
    let mut ui = UserInterface::build(view, bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();

    // Idle redraw must not schedule a continuous 60FPS redraw loop.
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0))],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);

    // Moving cursor outside the switch must remain idle.
    let (state, _) = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: Point::new(320.0, 200.0) })],
        mouse::Cursor::Available(Point::new(320.0, 200.0)),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);

    // Hovering over the switch wakes animation and schedules timed frames.
    let (state, _) = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: Point::new(40.0, 18.0) })],
        inside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_ne!(redraw_request(state), window::RedrawRequest::Wait);

    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(16)))],
        inside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(redraw_request(state), window::RedrawRequest::At(_)));

    // Moving away stops animation and returns to idle Wait.
    let _ = ui.update(
        &[Event::Mouse(mouse::Event::CursorMoved { position: Point::new(300.0, 200.0) })],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(48)))],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);
}

#[tokio::test]
async fn animated_switch_state_toggle_pulses_briefly_then_stops() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Size::new(140.0, 36.0);
    let outside = mouse::Cursor::Unavailable;
    let t0 = Instant::now();
    let mut messages = Vec::new();

    // Initial mount stays idle.
    let view_off: Element<'_, ()> = animated_switch("Mode", Icon::Robot, false, Some(()));
    let mut ui = UserInterface::build(view_off, bounds, Cache::new(), &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0))],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);

    // Toggling active state starts a short transition pulse even without hover.
    let cache = ui.into_cache();
    let view_on: Element<'_, ()> = animated_switch("Mode", Icon::Robot, true, Some(()));
    let mut ui = UserInterface::build(view_on, bounds, cache, &mut renderer);

    let t1 = t0 + Duration::from_millis(50);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t1))],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(redraw_request(state), window::RedrawRequest::At(_)));

    // After the brief pulse finishes (~650ms), idle redraws stop completely.
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t1 + Duration::from_millis(700)))],
        outside,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);
}

#[tokio::test]
async fn activity_orb_only_schedules_redraw_when_running_and_renders_across_themes() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Size::new(28.0, 28.0);
    let t0 = Instant::now();
    let mut messages = Vec::new();

    // Idle orb stays Wait and draws cleanly in both Dark and Light themes.
    let mut ui =
        UserInterface::build(activity_orb::<()>(false), bounds, Cache::new(), &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);
    for theme in [&Theme::Dark, &Theme::Light] {
        ui.draw(
            &mut renderer,
            theme,
            &iced::advanced::renderer::Style { text_color: theme.palette().text },
            mouse::Cursor::Unavailable,
        );
    }

    // Active orb schedules 30FPS redraws.
    let cache = ui.into_cache();
    let mut ui = UserInterface::build(activity_orb::<()>(true), bounds, cache, &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(50)))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(redraw_request(state), window::RedrawRequest::At(_)));

    // Returning to idle stops scheduling redraws.
    let cache = ui.into_cache();
    let mut ui = UserInterface::build(activity_orb::<()>(false), bounds, cache, &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(100)))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);
}

#[tokio::test]
async fn with_border_beam_explicit_continuous_mode_respects_enabled_flag() {
    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(14.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Size::new(80.0, 28.0);
    let t0 = Instant::now();
    let mut messages = Vec::new();

    let enabled_view: Element<'_, ()> =
        with_border_beam(iced::widget::Space::new().width(80).height(28).into(), 8.0, true, false);
    let mut ui = UserInterface::build(enabled_view, bounds, Cache::new(), &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(redraw_request(state), window::RedrawRequest::At(_)));

    let cache = ui.into_cache();
    let disabled_view: Element<'_, ()> =
        with_border_beam(iced::widget::Space::new().width(80).height(28).into(), 8.0, false, false);
    let mut ui = UserInterface::build(disabled_view, bounds, cache, &mut renderer);
    let (state, _) = ui.update(
        &[Event::Window(window::Event::RedrawRequested(t0 + Duration::from_millis(32)))],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(redraw_request(state), window::RedrawRequest::Wait);
}

#[tokio::test]
async fn ambient_glow_program_caches_quantized_phase_and_invalidates_on_parameter_change() {
    use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;

    let mut renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Rectangle::with_size(Size::new(320.0, 96.0));
    let viewport = Size::new(320, 96);
    let accent = Color::from_rgb8(96, 165, 250);
    let state = <AmbientGlowProgram as Program<()>>::State::default();

    let render_pixels =
        |renderer: &mut Renderer, program: &AmbientGlowProgram, theme: &Theme, rect: Rectangle| {
            iced::advanced::Renderer::reset(renderer, rect);
            let geometries = <AmbientGlowProgram as Program<()>>::draw(
                program,
                &state,
                renderer,
                theme,
                rect,
                mouse::Cursor::Unavailable,
            );
            for geometry in geometries {
                renderer.draw_geometry(geometry);
            }
            renderer.screenshot(viewport, 1.0, theme.palette().background)
        };

    // AmbientGlowStyle::None emits zero geometry.
    let none = AmbientGlowProgram::new(AmbientGlowStyle::None, true, accent, 0.0);
    assert!(
        <AmbientGlowProgram as Program<()>>::draw(
            &none,
            &state,
            &renderer,
            &Theme::Dark,
            bounds,
            mouse::Cursor::Unavailable,
        )
        .is_empty()
    );

    // Static phase 0.0 and tiny sub-1/24s jitter (0.02) share the same cache entry -> identical pixels.
    let static_program =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.0);
    let pixels_static = render_pixels(&mut renderer, &static_program, &Theme::Dark, bounds);

    let jitter_program =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.02);
    let pixels_jitter = render_pixels(&mut renderer, &jitter_program, &Theme::Dark, bounds);
    assert_eq!(pixels_static, pixels_jitter, "sub-1/24s phase jitter must reuse cached geometry");

    // Crossing the 1/24 quantization step invalidates the cache and updates rendered output.
    let shifted_program =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.25);
    let pixels_shifted = render_pixels(&mut renderer, &shifted_program, &Theme::Dark, bounds);
    assert_ne!(pixels_static, pixels_shifted, "quantized phase change must invalidate cache");

    // Theme polarity and style changes also invalidate cache cleanly.
    let aurora_light = AmbientGlowProgram::new(AmbientGlowStyle::Aurora, false, accent, 0.25);
    let pixels_light = render_pixels(&mut renderer, &aurora_light, &Theme::Light, bounds);
    assert_ne!(pixels_shifted, pixels_light);
}
