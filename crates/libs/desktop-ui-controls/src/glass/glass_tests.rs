use config_ui::VisualQualityMode;
use desktop_theme::{ActiveThemeSkin, AmbientGlowStyle, GlassStyle, ThemeChrome};
use iced::widget::{image, text};
use iced::{
    Background, Color, Degrees, Element, Gradient, Length, Padding, Radians, Shadow, Theme,
};

use super::{
    AMBIENT_GLOW_MAX_PARTICLES, AmbientGlowProgram, FadeEdge, GlassElevation, GlassSurfaceConfig,
    ambient_glow_layer, ambient_glow_layer_from_tokens, ambient_glow_particles, edge_fade_strip,
    edge_fade_style, glass_container_style, glass_surface, resolve_glass_tokens,
    resolve_specular_rim_style, specular_rim_overlay, with_vertical_edge_fade,
};
use crate::tooltip::{tooltip_glass_style, tooltip_style};

fn obsidian_skin() -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "obsidian-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            blur_radius_px: Some(24),
            specular_intensity: Some(76),
            hairline_alpha: Some(9),
            ambient_glow: Some(AmbientGlowStyle::FrostStardust),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn porcelain_skin() -> ActiveThemeSkin {
    ActiveThemeSkin {
        theme_id: "porcelain-glass".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Frosted),
            blur_radius_px: Some(22),
            specular_intensity: Some(70),
            hairline_alpha: Some(8),
            ambient_glow: Some(AmbientGlowStyle::Subtle),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    }
}

fn linear_gradient_stops(background: Option<Background>) -> (Radians, Vec<(f32, Color)>) {
    match background {
        Some(Background::Gradient(Gradient::Linear(linear))) => {
            let stops =
                linear.stops.into_iter().flatten().map(|stop| (stop.offset, stop.color)).collect();
            (linear.angle, stops)
        }
        other => panic!("expected linear gradient background, got {other:?}"),
    }
}

#[test]
fn glass_container_style_produces_gradients_hairlines_and_shadows_across_elevations() {
    let obsidian = obsidian_skin();
    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);

    let porcelain = porcelain_skin();
    let light_tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain),
        VisualQualityMode::Ultra,
        false,
        true,
    );

    let reduced_tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian),
        VisualQualityMode::ReducedTransparency,
        true,
        true,
    );

    let elevations = [
        GlassElevation::Chrome,
        GlassElevation::Sidebar,
        GlassElevation::Card,
        GlassElevation::Composer,
        GlassElevation::Elevated,
    ];

    for elevation in elevations {
        let dark = glass_container_style(&dark_tokens, elevation, 16.0);
        let light = glass_container_style(&light_tokens, elevation, 16.0);
        let reduced = glass_container_style(&reduced_tokens, elevation, 16.0);

        let (dark_angle, dark_stops) = linear_gradient_stops(dark.background);
        let (light_angle, light_stops) = linear_gradient_stops(light.background);
        let (_reduced_angle, reduced_stops) = linear_gradient_stops(reduced.background);

        let expected_top_to_bottom: Radians = Degrees(180.0).into();
        assert!((dark_angle.0 - expected_top_to_bottom.0).abs() < 1e-4);
        assert!((light_angle.0 - expected_top_to_bottom.0).abs() < 1e-4);
        assert_eq!(dark_stops.len(), 2);
        assert_eq!(light_stops.len(), 2);
        assert_eq!(reduced_stops.len(), 2);

        // Obsidian top stop should be at least as bright as bottom stop; reduced stays opaque.
        assert!(dark_stops[0].1.r >= dark_stops[1].1.r);
        assert!(reduced_stops[0].1.a >= 0.96);
        assert!(reduced_stops[1].1.a >= 0.96);

        // Borders stay crisp 1px hairlines; dark uses white, light uses deep slate.
        assert_eq!(dark.border.width, 1.0);
        assert_eq!(light.border.width, 1.0);
        assert_eq!(dark.border.radius, 16.0.into());
        assert!(dark.border.color.a <= 0.30);
        assert!(
            light.border.color.r < 0.25
                || elevation == GlassElevation::Composer
                || elevation == GlassElevation::Elevated
        );
        assert!(reduced.border.color.a >= 0.16);

        match elevation {
            GlassElevation::Chrome | GlassElevation::Sidebar => {
                assert_eq!(dark.shadow, Shadow::default());
                assert_eq!(light.shadow, Shadow::default());
            }
            GlassElevation::Card => {
                assert_eq!(dark.shadow, dark_tokens.shadow_card);
                assert_eq!(light.shadow, light_tokens.shadow_card);
            }
            GlassElevation::Composer => {
                assert!(dark.shadow.blur_radius > dark_tokens.shadow_card.blur_radius);
                assert!(dark.shadow.offset.y > dark_tokens.shadow_card.offset.y);
            }
            GlassElevation::Elevated => {
                assert_eq!(dark.shadow, dark_tokens.shadow_elevated);
                assert_eq!(light.shadow, light_tokens.shadow_elevated);
            }
        }
    }
}

#[test]
fn specular_rim_disables_completely_when_specular_intensity_is_zero() {
    let skin = ActiveThemeSkin {
        theme_id: "no-specular".to_string(),
        chrome: ThemeChrome {
            glass_style: Some(GlassStyle::Obsidian),
            specular_intensity: Some(0),
            ..ThemeChrome::default()
        },
        ..ActiveThemeSkin::default()
    };
    let tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&skin), VisualQualityMode::Ultra, false, true);

    let rim = resolve_specular_rim_style(&tokens, GlassElevation::Composer, 18.0);
    assert!(!rim.enabled);
    assert_eq!(rim.thickness_px, 0.0);
    assert_eq!(rim.peak_color, Color::TRANSPARENT);
    assert_eq!(rim.shoulder_color, Color::TRANSPARENT);
    assert_eq!(rim.edge_color, Color::TRANSPARENT);
    assert_eq!(rim.catchlight_color, Color::TRANSPARENT);

    let overlay: Element<'_, ()> = specular_rim_overlay(&tokens, GlassElevation::Composer, 18.0);
    let size = overlay.as_widget().size();
    assert_eq!(size.width, Length::Fixed(0.0));
    assert_eq!(size.height, Length::Fixed(0.0));
}

#[test]
fn specular_rim_adapts_across_themes_and_converges_under_reduced_transparency() {
    let obsidian = obsidian_skin();
    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);
    let porcelain = porcelain_skin();
    let light_tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain),
        VisualQualityMode::Ultra,
        false,
        true,
    );
    let reduced_tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian),
        VisualQualityMode::ReducedTransparency,
        false,
        true,
    );

    let dark_rim = resolve_specular_rim_style(&dark_tokens, GlassElevation::Composer, 18.0);
    assert!(dark_rim.enabled);
    assert_eq!(dark_rim.thickness_px, 1.0);
    assert!(dark_rim.peak_color.a > dark_rim.shoulder_color.a);
    assert_eq!(dark_rim.edge_color.a, 0.0);
    assert!(dark_rim.catchlight_color.a > 0.0);

    let light_rim = resolve_specular_rim_style(&light_tokens, GlassElevation::Card, 14.0);
    assert!(light_rim.enabled);
    assert_eq!(light_rim.thickness_px, 1.0);
    assert!(light_rim.peak_color.a > light_rim.shoulder_color.a);

    let reduced_rim = resolve_specular_rim_style(&reduced_tokens, GlassElevation::Composer, 18.0);
    assert!(reduced_rim.enabled);
    assert!(reduced_rim.peak_color.a <= 0.10);
    assert!(reduced_rim.peak_color.a < dark_rim.peak_color.a);
    assert_eq!(reduced_rim.catchlight_color, Color::TRANSPARENT);
}

#[test]
fn glass_surface_builds_with_and_without_textures_and_specular() {
    let obsidian = obsidian_skin();
    let tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);

    let plain: Element<'_, ()> = glass_surface(
        text("Glass card").into(),
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Card,
            radius: tokens.radius_lg,
            show_top_specular: false,
            frosted_bg: None,
            rim_texture: None,
            padding: Padding::from([12, 16]),
        },
    );
    std::hint::black_box(plain);

    let dummy_handle = image::Handle::from_rgba(1, 1, vec![255u8, 255, 255, 255]);
    let textured: Element<'_, ()> = glass_surface(
        text("Composer").into(),
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Composer,
            radius: tokens.radius_composer,
            show_top_specular: true,
            frosted_bg: Some(dummy_handle.clone()),
            rim_texture: Some(dummy_handle.clone()),
            padding: Padding::from([10, 14]),
        },
    );
    // Frosted bg + glass quad + rim texture + content + specular overlay = 5 stack children.
    assert_eq!(textured.as_widget().children().len(), 5);

    let reduced = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian),
        VisualQualityMode::ReducedTransparency,
        false,
        true,
    );
    let reduced_surface: Element<'_, ()> = glass_surface(
        text("Reduced").into(),
        &reduced,
        GlassSurfaceConfig {
            elevation: GlassElevation::Composer,
            radius: reduced.radius_composer,
            show_top_specular: true,
            frosted_bg: Some(dummy_handle.clone()),
            rim_texture: Some(dummy_handle),
            padding: Padding::ZERO,
        },
    );
    // Reduced transparency skips frosted/rim textures: base + thin specular line = 2 children.
    assert_eq!(reduced_surface.as_widget().children().len(), 2);
}

#[test]
fn edge_fade_strip_degrades_to_empty_space_when_extent_is_zero_or_invalid() {
    let base = Color::from_rgb8(9, 9, 11);
    for extent in [0.0, -8.0, f32::NAN, f32::INFINITY] {
        let strip: Element<'_, ()> = edge_fade_strip(FadeEdge::Bottom, base, extent);
        let size = strip.as_widget().size();
        assert_eq!(size.width, Length::Fixed(0.0));
        assert_eq!(size.height, Length::Fixed(0.0));
    }

    let transparent_strip: Element<'_, ()> =
        edge_fade_strip(FadeEdge::Top, Color::TRANSPARENT, 36.0);
    assert_eq!(transparent_strip.as_widget().size().height, Length::Fixed(0.0));
}

#[test]
fn edge_fade_strip_and_vertical_wrapper_use_correct_angles_and_dimensions() {
    let base = Color::from_rgb8(12, 13, 18);

    for (edge, expected_deg, expected_w, expected_h) in [
        (FadeEdge::Top, 180.0_f32, Length::Fill, Length::Fixed(36.0)),
        (FadeEdge::Bottom, 0.0_f32, Length::Fill, Length::Fixed(36.0)),
        (FadeEdge::Left, 90.0_f32, Length::Fixed(36.0), Length::Fill),
        (FadeEdge::Right, 270.0_f32, Length::Fixed(36.0), Length::Fill),
    ] {
        let style = edge_fade_style(edge, base);
        let (angle, stops) = linear_gradient_stops(style.background);
        let expected_rad: Radians = Degrees(expected_deg).into();
        assert!((angle.0 - expected_rad.0).abs() < 1e-4, "edge {edge:?}");
        assert_eq!(stops.len(), 4);
        assert_eq!(stops.first().unwrap().1.a, base.a);
        assert_eq!(stops.last().unwrap().1.a, 0.0);

        let strip: Element<'_, ()> = edge_fade_strip(edge, base, 36.0);
        let size = strip.as_widget().size();
        assert_eq!(size.width, expected_w);
        assert_eq!(size.height, expected_h);
    }

    let passthrough: Element<'_, ()> = with_vertical_edge_fade(text("list").into(), base, 0.0, 0.0);
    assert_eq!(passthrough.as_widget().children().len(), 0);

    let wrapped: Element<'_, ()> = with_vertical_edge_fade(text("list").into(), base, 12.0, 36.0);
    assert_eq!(wrapped.as_widget().children().len(), 2);
}

#[test]
fn ambient_glow_respects_particle_budget_and_none_zero_draw() {
    assert!(ambient_glow_particles(AmbientGlowStyle::None, true, 0.0).is_empty());
    assert!(ambient_glow_particles(AmbientGlowStyle::None, false, 0.5).is_empty());

    for style in
        [AmbientGlowStyle::Subtle, AmbientGlowStyle::FrostStardust, AmbientGlowStyle::Aurora]
    {
        for is_dark in [true, false] {
            let static_particles = ambient_glow_particles(style, is_dark, 0.0);
            assert!(!static_particles.is_empty());
            assert!(
                static_particles.len() <= AMBIENT_GLOW_MAX_PARTICLES,
                "style {style:?} exceeded 48 particle budget: {}",
                static_particles.len()
            );
            for p in &static_particles {
                assert!((0.0..=1.0).contains(&p.x_norm));
                assert!((0.0..=1.0).contains(&p.y_norm));
                assert!(p.radius_px > 0.0 && p.radius_px <= 2.5);
                assert!(p.alpha > 0.0 && p.alpha <= 0.5);
            }

            let animated_particles = ambient_glow_particles(style, is_dark, 0.25);
            assert_eq!(static_particles.len(), animated_particles.len());
        }
    }

    let none_layer: Element<'_, ()> =
        ambient_glow_layer(AmbientGlowStyle::None, true, Color::from_rgb8(96, 165, 250), 0.0);
    assert_eq!(none_layer.as_widget().size().width, Length::Fixed(0.0));
    assert_eq!(none_layer.as_widget().size().height, Length::Fixed(0.0));

    let obsidian = obsidian_skin();
    let reduced_tokens = resolve_glass_tokens(
        &Theme::Dark,
        Some(&obsidian),
        VisualQualityMode::ReducedTransparency,
        false,
        true,
    );
    let reduced_layer: Element<'_, ()> =
        ambient_glow_layer_from_tokens(&reduced_tokens, Color::from_rgb8(96, 165, 250), 0.0);
    assert_eq!(reduced_layer.as_widget().size().width, Length::Fixed(0.0));
    assert_eq!(reduced_layer.as_widget().size().height, Length::Fixed(0.0));
}

#[test]
fn ambient_glow_cache_key_detects_every_field_change_and_quantizes_phase() {
    use iced::Size;

    let accent = Color::from_rgb8(96, 165, 250);
    let size = Size::new(640.0, 120.0);
    let base = AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.0);
    let base_key = base.cache_key(size);

    // Static / non-finite / tiny sub-1/24 phase deltas stay in the same quantized bucket.
    for phase in [-0.0_f32, 0.0, 0.005, 1.0, f32::NAN, f32::INFINITY] {
        let candidate =
            AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, phase);
        assert_eq!(candidate.cache_key(size), base_key, "phase {phase} should match static bucket");
    }

    // Crossing a 1/24 phase step, changing style, theme polarity, accent, or size invalidates key.
    let next_phase =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 1.0 / 24.0);
    assert_ne!(next_phase.cache_key(size), base_key);

    let other_style = AmbientGlowProgram::new(AmbientGlowStyle::Aurora, true, accent, 0.0);
    assert_ne!(other_style.cache_key(size), base_key);

    let light_theme = AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, false, accent, 0.0);
    assert_ne!(light_theme.cache_key(size), base_key);

    let other_accent = AmbientGlowProgram::new(
        AmbientGlowStyle::FrostStardust,
        true,
        Color::from_rgb8(244, 114, 182),
        0.0,
    );
    assert_ne!(other_accent.cache_key(size), base_key);

    assert_ne!(base.cache_key(Size::new(641.0, 120.0)), base_key);
    assert_ne!(base.cache_key(Size::new(640.0, 121.0)), base_key);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn ambient_glow_program_draws_zero_geometry_when_none_and_renders_when_enabled() {
    use super::ambient_glow::AmbientGlowState;
    use iced::advanced::renderer::Headless;
    use iced::widget::canvas::Program;
    use iced::{Font, Pixels, Rectangle, Renderer, Size, mouse};

    let renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Rectangle::with_size(Size::new(640.0, 120.0));
    let state = AmbientGlowState::default();

    let none_program =
        AmbientGlowProgram::new(AmbientGlowStyle::None, true, Color::from_rgb8(96, 165, 250), 0.0);
    let none_geo: Vec<_> = <AmbientGlowProgram as Program<()>>::draw(
        &none_program,
        &state,
        &renderer,
        &Theme::Dark,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert!(none_geo.is_empty(), "AmbientGlowStyle::None must emit zero geometry");
    assert_eq!(state.render_count(), 0);

    let frost_program = AmbientGlowProgram::new(
        AmbientGlowStyle::FrostStardust,
        true,
        Color::from_rgb8(96, 165, 250),
        0.0,
    );
    let frost_geo: Vec<_> = <AmbientGlowProgram as Program<()>>::draw(
        &frost_program,
        &state,
        &renderer,
        &Theme::Dark,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(frost_geo.len(), 1);
    assert_eq!(state.render_count(), 1);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn ambient_glow_program_reuses_cache_and_invalidates_only_on_key_change() {
    use super::ambient_glow::AmbientGlowState;
    use iced::advanced::renderer::Headless;
    use iced::widget::canvas::Program;
    use iced::{Font, Pixels, Rectangle, Renderer, Size, mouse};

    let renderer = <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
        .await
        .expect("tiny-skia renderer");
    let bounds = Rectangle::with_size(Size::new(640.0, 120.0));
    let accent = Color::from_rgb8(96, 165, 250);
    let state = AmbientGlowState::default();

    let static_program =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.0);
    for _ in 0..5 {
        let geo: Vec<_> = <AmbientGlowProgram as Program<()>>::draw(
            &static_program,
            &state,
            &renderer,
            &Theme::Dark,
            bounds,
            mouse::Cursor::Unavailable,
        );
        assert_eq!(geo.len(), 1);
    }
    assert_eq!(state.render_count(), 1, "static phase 0.0 must permanently hit canvas cache");

    // Tiny sub-1/24s jitter remains in the same quantized phase bucket -> cache hit.
    let sub_step = AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.005);
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &sub_step,
        &state,
        &renderer,
        &Theme::Dark,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 1);

    // Phase crossing 1/24 step invalidates cache.
    let next_phase = AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, true, accent, 0.25);
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &next_phase,
        &state,
        &renderer,
        &Theme::Dark,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 2);

    // Light/dark polarity switch invalidates cache.
    let light_program =
        AmbientGlowProgram::new(AmbientGlowStyle::FrostStardust, false, accent, 0.25);
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &light_program,
        &state,
        &renderer,
        &Theme::Light,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 3);

    // Style switch invalidates cache.
    let aurora = AmbientGlowProgram::new(AmbientGlowStyle::Aurora, false, accent, 0.25);
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &aurora,
        &state,
        &renderer,
        &Theme::Light,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 4);

    // Accent color change invalidates cache.
    let warm_accent = AmbientGlowProgram::new(
        AmbientGlowStyle::Aurora,
        false,
        Color::from_rgb8(244, 114, 182),
        0.25,
    );
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &warm_accent,
        &state,
        &renderer,
        &Theme::Light,
        bounds,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 5);

    // Bounds resize invalidates cache.
    let wider = Rectangle::with_size(Size::new(720.0, 120.0));
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &warm_accent,
        &state,
        &renderer,
        &Theme::Light,
        wider,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 6);

    // Switching to None clears cached key and emits zero geometry.
    let none = AmbientGlowProgram::new(AmbientGlowStyle::None, false, accent, 0.0);
    let none_geo: Vec<_> = <AmbientGlowProgram as Program<()>>::draw(
        &none,
        &state,
        &renderer,
        &Theme::Light,
        wider,
        mouse::Cursor::Unavailable,
    );
    assert!(none_geo.is_empty());
    assert!(state.last_key().is_none());
    assert_eq!(state.render_count(), 6);

    // Re-enabling re-renders cleanly after cache clear.
    let _ = <AmbientGlowProgram as Program<()>>::draw(
        &warm_accent,
        &state,
        &renderer,
        &Theme::Light,
        wider,
        mouse::Cursor::Unavailable,
    );
    assert_eq!(state.render_count(), 7);
}

#[test]
fn tooltip_glass_and_adaptive_styles_follow_theme_tokens() {
    let obsidian = obsidian_skin();
    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, Some(&obsidian), VisualQualityMode::Ultra, false, true);
    let light_tokens = resolve_glass_tokens(
        &Theme::Light,
        Some(&porcelain_skin()),
        VisualQualityMode::Ultra,
        false,
        true,
    );

    let dark_tip = tooltip_glass_style(&dark_tokens);
    let light_tip = tooltip_glass_style(&light_tokens);
    assert_eq!(dark_tip.text_color, Some(dark_tokens.text_primary));
    assert_eq!(light_tip.text_color, Some(light_tokens.text_primary));
    assert_eq!(dark_tip.border.width, 1.0);
    assert_ne!(dark_tip.background, light_tip.background);

    let adaptive_dark = tooltip_style(&Theme::Dark);
    let adaptive_light = tooltip_style(&Theme::Light);
    assert_ne!(adaptive_dark.background, adaptive_light.background);
    assert_ne!(adaptive_dark.border.color, adaptive_light.border.color);
}
