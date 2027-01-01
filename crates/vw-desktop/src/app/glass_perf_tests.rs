use std::path::PathBuf;
use std::time::Duration;

use config_ui::{VisualQualityMode, WindowBackdropMode};
use desktop_theme::{
    ActiveThemeSkin, AmbientGlowStyle, BALANCED_MAX_BLUR_RADIUS_PX, FrostedCacheKey, GlassStyle,
    ThemeChrome, WindowBackdropPreference,
};
use desktop_ui_controls::glass::{AMBIENT_GLOW_MAX_PARTICLES, ambient_glow_particles};
use iced::widget::image;
use iced::window;

use super::message::{GeneralSettingsMessage, SettingsMessage, ViewMessage};
use super::state::window_state::MainWindowState;
use super::{App, Message};

fn glass_skin(
    id: &str,
    wallpaper_name: &str,
    blur_radius_px: u8,
    ambient_glow: AmbientGlowStyle,
) -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: id.to_string(),
        background_path: Some(PathBuf::from(format!("/virtual/glass-perf/{wallpaper_name}"))),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(blur_radius_px),
            ambient_glow: Some(ambient_glow),
            window_backdrop: Some(WindowBackdropPreference::Vibrancy),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn rgba_pixels(handle: Option<&image::Handle>) -> Option<Vec<u8>> {
    match handle {
        Some(image::Handle::Rgba { pixels, .. }) => Some(pixels.as_ref().to_vec()),
        _ => None,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_idle_polls_preserve_frame(app: &App) {
    assert!(app.can_preserve_idle_frame(&Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::TrayTick,
    )))));
    assert!(app.can_preserve_idle_frame(&Message::Voice(Box::new(super::message::voice::Event::HotkeyTick))));
    assert!(app.can_preserve_idle_frame(&Message::View(Box::new(ViewMessage::WorkBrowserRuntimeTick))));
    assert!(app.can_preserve_idle_frame(&Message::PreviewLspTick));
    #[cfg(any(unix, windows))]
    assert!(app.can_preserve_idle_frame(&Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::InstanceTick,
    )))));
    assert!(!app.can_preserve_idle_frame(&Message::AmbientGlowTick));
}

#[test]
fn glass_perf_ultra_ambient_glow_throttles_when_focused_and_stops_immediately_on_unfocus() {
    // 42ms interval corresponds to ~23.8fps, strictly <= 24fps performance budget.
    let interval = App::ambient_glow_tick_interval();
    assert!(
        interval >= Duration::from_millis(40),
        "ambient glow tick interval must stay <= 24fps (>= 40ms), got {interval:?}"
    );

    let mut app = App::new().0;
    let main = window::Id::unique();
    let secondary = window::Id::unique();
    app.register_window_ids(main, None);
    app.main_window_focused = true;
    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.ambient_glow_enabled = true;
    app.appearance.active_theme_skin =
        Some(glass_skin("obsidian-glass", "obsidian.webp", 26, AmbientGlowStyle::FrostStardust));
    let _ = app.appearance.refresh_appearance_runtime(true);
    let _ = app.main_windows.take_redraw_requests();

    assert!(app.should_animate_ambient_glow());
    let _ = app.subscription();

    let _ = app.update(Message::AmbientGlowTick);
    assert!(app.ambient_glow_phase > 0.0);
    assert!((app.effective_ambient_glow_phase() - app.ambient_glow_phase).abs() < f32::EPSILON);
    assert!(
        !app.main_windows.take_redraw_requests().is_empty(),
        "focused Ultra ambient glow tick should schedule a redraw"
    );

    // Unfocusing the active window must immediately disable subscription and reset phase.
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(main))));
    assert!(!app.main_window_focused);
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.ambient_glow_phase, 0.0);
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);
    let _ = app.subscription();
    let _ = app.main_windows.take_redraw_requests();

    // A late AmbientGlowTick arriving while unfocused must neither advance phase nor request redraw.
    let _ = app.update(Message::AmbientGlowTick);
    assert_eq!(app.ambient_glow_phase, 0.0);
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);
    assert!(
        app.main_windows.take_redraw_requests().is_empty(),
        "unfocused ambient glow tick must not trigger redraws"
    );

    #[cfg(not(target_arch = "wasm32"))]
    assert_idle_polls_preserve_frame(&app);

    // Re-focusing restores animation eligibility; stale unfocus from an inactive window must not disable it.
    app.insert_secondary_window(secondary, MainWindowState::for_new_window(&app));
    let _ = app.update(Message::View(Box::new(ViewMessage::WindowFocused(secondary))));
    assert!(app.main_window_focused);
    assert!(app.should_animate_ambient_glow());

    let _ = app.update(Message::View(Box::new(ViewMessage::WindowUnfocused(main))));
    assert!(
        app.main_window_focused,
        "stale unfocus from background window must not disable active window glow"
    );
    assert!(app.should_animate_ambient_glow());
}

#[test]
fn glass_perf_balanced_and_reduced_transparency_disable_glow_timer_and_preserve_idle_frames() {
    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    app.main_window_focused = true;
    app.appearance.window_backdrop_mode = WindowBackdropMode::FollowTheme;
    app.appearance.ambient_glow_enabled = true;
    app.appearance.active_theme_skin =
        Some(glass_skin("obsidian-glass", "obsidian.webp", 28, AmbientGlowStyle::Aurora));

    // Balanced mode clamps blur radius <= 20, keeps static glow, and disables the animation timer.
    let _ = app.appearance.set_visual_quality_mode(VisualQualityMode::Balanced, true);
    assert_eq!(app.appearance.glass_tokens.quality_mode, VisualQualityMode::Balanced);
    assert!(
        app.appearance.glass_tokens.effective_blur_radius_px <= BALANCED_MAX_BLUR_RADIUS_PX,
        "Balanced mode must cap blur radius at {BALANCED_MAX_BLUR_RADIUS_PX}"
    );
    assert_eq!(app.appearance.glass_tokens.effective_ambient_glow, AmbientGlowStyle::Aurora);
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);

    let _ = app.main_windows.take_redraw_requests();
    let _ = app.update(Message::AmbientGlowTick);
    assert_eq!(app.ambient_glow_phase, 0.0);
    assert!(
        app.main_windows.take_redraw_requests().is_empty(),
        "Balanced mode must ignore stray AmbientGlowTick without scheduling redraw"
    );
    #[cfg(not(target_arch = "wasm32"))]
    assert_idle_polls_preserve_frame(&app);

    // ReducedTransparency zeros blur, ambient glow, and native window backdrop transparency.
    let _ = app.appearance.set_visual_quality_mode(VisualQualityMode::ReducedTransparency, true);
    assert_eq!(app.appearance.glass_tokens.quality_mode, VisualQualityMode::ReducedTransparency);
    assert_eq!(app.appearance.glass_tokens.effective_blur_radius_px, 0);
    assert_eq!(app.appearance.glass_tokens.effective_ambient_glow, AmbientGlowStyle::None);
    assert!(!app.appearance.native_backdrop_active);
    assert_eq!(app.appearance.requested_window_backdrop(true), WindowBackdropPreference::None);
    assert!(app.appearance.frosted_wallpaper.is_none());
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.effective_ambient_glow_phase(), 0.0);

    let _ = app.main_windows.take_redraw_requests();
    let _ = app.update(Message::AmbientGlowTick);
    assert_eq!(app.ambient_glow_phase, 0.0);
    assert!(app.main_windows.take_redraw_requests().is_empty());
    #[cfg(not(target_arch = "wasm32"))]
    assert_idle_polls_preserve_frame(&app);

    // Settings update messages must enforce the same downgrade guardrails end-to-end.
    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::VisualQualityModeSelected(VisualQualityMode::Ultra),
    ))));
    assert!(app.should_animate_ambient_glow());

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::VisualQualityModeSelected(VisualQualityMode::Balanced),
    ))));
    assert!(!app.should_animate_ambient_glow());

    let _ = app.update(Message::Settings(Box::new(SettingsMessage::General(
        GeneralSettingsMessage::VisualQualityModeSelected(VisualQualityMode::ReducedTransparency),
    ))));
    assert!(!app.should_animate_ambient_glow());
    assert_eq!(app.appearance.glass_tokens.effective_blur_radius_px, 0);
    assert!(!app.appearance.native_backdrop_active);
}

#[test]
fn glass_perf_rapid_theme_switch_a_to_b_discards_stale_frosted_wallpaper_result() {
    let mut app = App::new().0;
    let main = window::Id::unique();
    app.register_window_ids(main, None);
    app.appearance.visual_quality_mode = VisualQualityMode::Ultra;
    app.appearance.ambient_glow_enabled = true;

    // Select Theme A and capture its pending frosted key.
    app.appearance.active_theme_skin =
        Some(glass_skin("theme-a", "theme-a.webp", 28, AmbientGlowStyle::FrostStardust));
    let key_a = app
        .appearance
        .refresh_appearance_runtime(true)
        .expect("theme A should request frosted wallpaper preparation");
    assert_eq!(key_a.blur_radius, 28);

    // Rapidly switch to Theme B before Theme A's background blur finishes.
    app.appearance.active_theme_skin =
        Some(glass_skin("theme-b", "theme-b.webp", 22, AmbientGlowStyle::Subtle));
    let key_b = app
        .appearance
        .refresh_appearance_runtime(true)
        .expect("theme B should request its own frosted wallpaper preparation");
    assert_eq!(key_b.blur_radius, 22);
    assert_ne!(key_a, key_b);
    assert!(app.appearance.frosted_wallpaper_handle().is_none());
    let _ = app.main_windows.take_redraw_requests();

    // Delayed completion for Theme A must be rejected by both direct API and App::update without redraw.
    let handle_a = image::Handle::from_rgba(1, 1, vec![10, 20, 30, 255]);
    assert!(
        !app.appearance.set_frosted_wallpaper_ready(key_a.clone(), handle_a.clone()),
        "stale theme A result must be rejected directly"
    );
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(key_a.clone()),
        handle: Box::new(handle_a),
    });
    assert!(app.appearance.frosted_wallpaper_handle().is_none());
    assert!(
        app.main_windows.take_redraw_requests().is_empty(),
        "discarded stale frosted wallpaper must not schedule redraws"
    );

    // Matching completion for Theme B is accepted and schedules a redraw.
    let handle_b = image::Handle::from_rgba(1, 1, vec![80, 140, 220, 255]);
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(key_b.clone()),
        handle: Box::new(handle_b),
    });
    assert_eq!(
        rgba_pixels(app.appearance.frosted_wallpaper_handle()),
        Some(vec![80, 140, 220, 255])
    );
    assert!(
        !app.main_windows.take_redraw_requests().is_empty(),
        "accepted current frosted wallpaper must schedule a redraw"
    );

    // Another late arrival from Theme A (or mismatched blur radius for Theme B) must never clobber Theme B.
    let stale_blur_b = FrostedCacheKey { blur_radius: 16, ..key_b };
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(key_a),
        handle: Box::new(image::Handle::from_rgba(1, 1, vec![1, 1, 1, 255])),
    });
    let _ = app.update(Message::FrostedWallpaperReady {
        key: Box::new(stale_blur_b),
        handle: Box::new(image::Handle::from_rgba(1, 1, vec![1, 1, 1, 255])),
    });
    assert_eq!(
        rgba_pixels(app.appearance.frosted_wallpaper_handle()),
        Some(vec![80, 140, 220, 255]),
        "late stale callbacks must never overwrite theme B's active frosted handle"
    );
    assert!(app.main_windows.take_redraw_requests().is_empty());
}

#[test]
fn glass_perf_ambient_glow_particle_budget_never_exceeds_48() {
    assert!(
        AMBIENT_GLOW_MAX_PARTICLES <= 48,
        "ambient glow particle budget exceeded 48: {AMBIENT_GLOW_MAX_PARTICLES}"
    );

    for style in [
        AmbientGlowStyle::None,
        AmbientGlowStyle::Subtle,
        AmbientGlowStyle::FrostStardust,
        AmbientGlowStyle::Aurora,
    ] {
        for is_dark in [true, false] {
            for phase in [0.0_f32, 0.25, 0.5, 0.75, f32::NAN, f32::INFINITY] {
                let particles = ambient_glow_particles(style, is_dark, phase);
                if style == AmbientGlowStyle::None {
                    assert!(particles.is_empty());
                } else {
                    assert!(!particles.is_empty());
                    assert!(
                        particles.len() <= AMBIENT_GLOW_MAX_PARTICLES && particles.len() <= 48,
                        "style {style:?} exceeded 48 particle budget: {}",
                        particles.len()
                    );
                    for p in &particles {
                        assert!((0.0..=1.0).contains(&p.x_norm));
                        assert!((0.0..=1.0).contains(&p.y_norm));
                        assert!(p.radius_px.is_finite() && p.radius_px > 0.0);
                        assert!(p.alpha.is_finite() && p.alpha > 0.0 && p.alpha <= 1.0);
                    }
                }
            }
        }
    }
}
