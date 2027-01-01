use std::cell::Cell;
use std::f32::consts::TAU;

use desktop_theme::{AmbientGlowStyle, ResolvedGlassTokens};
use iced::widget::canvas::{self, Frame, Path};
use iced::widget::{Space, canvas::Canvas};
use iced::{Color, Element, Length, Point, Radians, Rectangle, Renderer, Size, Theme, Vector, mouse};

pub const AMBIENT_GLOW_MAX_PARTICLES: usize = 48;
const AMBIENT_GLOW_PHASE_STEPS: f32 = 24.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StardustParticle {
    pub x_norm: f32,
    pub y_norm: f32,
    pub radius_px: f32,
    pub alpha: f32,
    pub warm_mix: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AmbientGlowProgram {
    pub style: AmbientGlowStyle,
    pub is_dark: bool,
    pub accent: Color,
    pub phase: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AmbientGlowCacheKey {
    pub style: AmbientGlowStyle,
    pub is_dark: bool,
    pub accent_bits: [u32; 4],
    pub quantized_phase: u32,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Default)]
pub struct AmbientGlowState {
    cache: canvas::Cache,
    last_key: Cell<Option<AmbientGlowCacheKey>>,
    #[cfg(test)]
    render_count: Cell<usize>,
}

#[cfg(test)]
impl AmbientGlowState {
    pub(super) fn render_count(&self) -> usize {
        self.render_count.get()
    }

    pub(super) fn last_key(&self) -> Option<AmbientGlowCacheKey> {
        self.last_key.get()
    }
}

fn normalize_f32_bits(value: f32) -> u32 {
    if value == 0.0 || !value.is_finite() { 0.0_f32.to_bits() } else { value.to_bits() }
}

fn color_bits(color: Color) -> [u32; 4] {
    [
        normalize_f32_bits(color.r),
        normalize_f32_bits(color.g),
        normalize_f32_bits(color.b),
        normalize_f32_bits(color.a),
    ]
}

fn quantize_phase(phase: f32) -> u32 {
    if !phase.is_finite() || phase == 0.0 {
        return 0;
    }
    let wrapped = phase.rem_euclid(1.0);
    let step = (wrapped * AMBIENT_GLOW_PHASE_STEPS).round() as u32;
    step % (AMBIENT_GLOW_PHASE_STEPS as u32)
}

fn quantize_extent_px(extent: f32) -> u32 {
    if !extent.is_finite() || extent <= 0.0 { 0 } else { extent.round() as u32 }
}

impl AmbientGlowProgram {
    pub fn new(style: AmbientGlowStyle, is_dark: bool, accent: Color, phase: f32) -> Self {
        Self { style, is_dark, accent, phase: if phase.is_finite() { phase } else { 0.0 } }
    }

    pub fn from_tokens(tokens: &ResolvedGlassTokens, accent: Color, phase: f32) -> Self {
        Self::new(tokens.effective_ambient_glow, tokens.is_dark, accent, phase)
    }

    pub(super) fn cache_key(&self, size: Size) -> AmbientGlowCacheKey {
        AmbientGlowCacheKey {
            style: self.style,
            is_dark: self.is_dark,
            accent_bits: color_bits(self.accent),
            quantized_phase: quantize_phase(self.phase),
            width_px: quantize_extent_px(size.width),
            height_px: quantize_extent_px(size.height),
        }
    }
}

fn halton(mut index: usize, base: usize) -> f32 {
    let mut f = 1.0_f32;
    let mut result = 0.0_f32;
    let base_f = base as f32;
    while index > 0 {
        f /= base_f;
        result += f * (index % base) as f32;
        index /= base;
    }
    result
}

fn mix_rgb(from: Color, to: Color, factor: f32) -> Color {
    let t = factor.clamp(0.0, 1.0);
    Color {
        r: from.r + (to.r - from.r) * t,
        g: from.g + (to.g - from.g) * t,
        b: from.b + (to.b - from.b) * t,
        a: 1.0,
    }
}

pub fn ambient_glow_particles(
    style: AmbientGlowStyle,
    is_dark: bool,
    phase: f32,
) -> Vec<StardustParticle> {
    let count = match style {
        AmbientGlowStyle::None => return Vec::new(),
        AmbientGlowStyle::Subtle => 16,
        AmbientGlowStyle::FrostStardust => 42,
        AmbientGlowStyle::Aurora => 32,
    }
    .min(AMBIENT_GLOW_MAX_PARTICLES);

    let phase = if phase.is_finite() { phase } else { 0.0 };
    let mut particles = Vec::with_capacity(count);

    for i in 1..=count {
        let u = halton(i + 5, 2);
        let v = halton(i + 11, 3);
        let w = halton(i + 17, 5);

        let x_norm = match style {
            AmbientGlowStyle::Subtle => 0.12 + u * 0.76,
            AmbientGlowStyle::FrostStardust => 0.06 + u * 0.88,
            AmbientGlowStyle::Aurora => 0.04 + u * 0.92,
            AmbientGlowStyle::None => unreachable!(),
        };

        // Bias particles gently toward the lower/middle arch above the composer edge.
        let arch = 1.0 - (2.0 * (x_norm - 0.5)).powi(2) * 0.25;
        let y_norm = (0.18 + (v.powf(0.72) * 0.76) * arch).clamp(0.06, 0.96);

        let twinkle_angle = phase * TAU + w * TAU;
        let twinkle = 0.62 + 0.38 * twinkle_angle.sin();

        let (min_r, max_r, base_alpha) = match (style, is_dark) {
            (AmbientGlowStyle::Subtle, true) => (0.7, 1.35, 0.22),
            (AmbientGlowStyle::Subtle, false) => (0.7, 1.3, 0.14),
            (AmbientGlowStyle::FrostStardust, true) => (0.75, 1.8, 0.34),
            (AmbientGlowStyle::FrostStardust, false) => (0.75, 1.6, 0.20),
            (AmbientGlowStyle::Aurora, true) => (0.8, 1.7, 0.28),
            (AmbientGlowStyle::Aurora, false) => (0.75, 1.5, 0.18),
            (AmbientGlowStyle::None, _) => unreachable!(),
        };

        let edge_fade = (1.0 - (2.0 * (x_norm - 0.5)).abs().powf(1.8)).clamp(0.25, 1.0);
        let radius_px = min_r + (max_r - min_r) * w;
        let alpha = (base_alpha * twinkle * edge_fade * (0.55 + 0.45 * y_norm)).clamp(0.02, 0.45);
        let warm_mix = match style {
            AmbientGlowStyle::Subtle => 0.35 + 0.35 * w,
            AmbientGlowStyle::FrostStardust => 0.14 + 0.28 * w,
            AmbientGlowStyle::Aurora => 0.30 + 0.60 * ((u + w) * 0.5),
            AmbientGlowStyle::None => 0.0,
        };

        particles.push(StardustParticle { x_norm, y_norm, radius_px, alpha, warm_mix });
    }

    particles
}

impl<Message> canvas::Program<Message> for AmbientGlowProgram {
    type State = AmbientGlowState;

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if self.style == AmbientGlowStyle::None || bounds.width <= 1.0 || bounds.height <= 1.0 {
            if state.last_key.replace(None).is_some() {
                state.cache.clear();
            }
            return Vec::new();
        }

        let key = self.cache_key(bounds.size());
        if state.last_key.get() != Some(key) {
            state.cache.clear();
            state.last_key.set(Some(key));
        }

        let geometry = state.cache.draw(renderer, bounds.size(), |frame| {
            #[cfg(test)]
            state.render_count.set(state.render_count.get() + 1);
            draw_ambient_glow(frame, self);
        });
        vec![geometry]
    }
}

fn fill_soft_ellipse(
    frame: &mut Frame,
    center: Point,
    rx: f32,
    ry: f32,
    color: Color,
    peak_alpha: f32,
) {
    const STEPS: usize = 6;
    if rx <= 1.0 || ry <= 1.0 || peak_alpha <= 0.001 {
        return;
    }
    let step_alpha = peak_alpha / STEPS as f32;
    for i in 0..STEPS {
        let scale = 1.0 - (i as f32 / STEPS as f32) * 0.72;
        let ellipse = Path::new(|builder| {
            builder.ellipse(canvas::path::arc::Elliptical {
                center,
                radii: Vector::new(rx * scale, ry * scale),
                rotation: Radians(0.0),
                start_angle: Radians(0.0),
                end_angle: Radians(TAU),
            });
            builder.close();
        });
        frame.fill(&ellipse, color.scale_alpha(step_alpha));
    }
}

fn draw_ambient_glow(frame: &mut Frame, program: &AmbientGlowProgram) {
    let size = frame.size();
    let breath = 0.88 + 0.12 * (program.phase * TAU).sin();
    let frost_cool = if program.is_dark {
        Color::from_rgb8(216, 232, 255)
    } else {
        Color::from_rgb8(116, 152, 214)
    };
    let accent = Color { a: 1.0, ..program.accent };

    // Restrained bottom halo wash, kept within bounds so edges never hard-clip.
    let (wash_color, wash_alpha) = match (program.style, program.is_dark) {
        (AmbientGlowStyle::Subtle, true) => (mix_rgb(frost_cool, accent, 0.35), 0.075 * breath),
        (AmbientGlowStyle::Subtle, false) => (mix_rgb(frost_cool, accent, 0.45), 0.048 * breath),
        (AmbientGlowStyle::FrostStardust, true) => {
            (mix_rgb(frost_cool, accent, 0.22), 0.105 * breath)
        }
        (AmbientGlowStyle::FrostStardust, false) => {
            (mix_rgb(frost_cool, accent, 0.35), 0.065 * breath)
        }
        (AmbientGlowStyle::Aurora, true) => (mix_rgb(accent, frost_cool, 0.30), 0.10 * breath),
        (AmbientGlowStyle::Aurora, false) => (mix_rgb(accent, frost_cool, 0.35), 0.065 * breath),
        (AmbientGlowStyle::None, _) => return,
    };

    fill_soft_ellipse(
        frame,
        Point::new(size.width * 0.5, size.height * 0.96),
        size.width * 0.48,
        size.height * 0.92,
        wash_color,
        wash_alpha,
    );

    // Secondary soft feathered bloom for Aurora / FrostStardust without hard clipped arcs.
    match program.style {
        AmbientGlowStyle::Aurora => {
            let secondary = mix_rgb(Color::from_rgb8(118, 212, 232), accent, 0.42);
            let lobe_alpha = if program.is_dark { 0.055 * breath } else { 0.036 * breath };
            fill_soft_ellipse(
                frame,
                Point::new(size.width * 0.32, size.height * 0.96),
                size.width * 0.28,
                size.height * 0.88,
                accent,
                lobe_alpha,
            );
            fill_soft_ellipse(
                frame,
                Point::new(size.width * 0.68, size.height * 0.96),
                size.width * 0.28,
                size.height * 0.88,
                secondary,
                lobe_alpha,
            );
        }
        AmbientGlowStyle::FrostStardust => {
            let bloom_alpha = if program.is_dark { 0.05 * breath } else { 0.032 * breath };
            fill_soft_ellipse(
                frame,
                Point::new(size.width * 0.5, size.height * 0.96),
                size.width * 0.36,
                size.height * 0.88,
                frost_cool,
                bloom_alpha,
            );
        }
        AmbientGlowStyle::Subtle | AmbientGlowStyle::None => {}
    }

    // Deterministic low-density stardust particles (strictly <= 48).
    let star_base = if program.is_dark {
        Color::from_rgb8(236, 245, 255)
    } else {
        mix_rgb(accent, Color::from_rgb8(100, 138, 206), 0.55)
    };

    for particle in ambient_glow_particles(program.style, program.is_dark, program.phase) {
        let center = Point::new(particle.x_norm * size.width, particle.y_norm * size.height);
        let color = mix_rgb(star_base, accent, particle.warm_mix);

        if particle.radius_px > 1.35 {
            let halo = Path::circle(center, particle.radius_px * 2.2);
            frame.fill(&halo, color.scale_alpha(particle.alpha * 0.22));
        }

        let core = Path::circle(center, particle.radius_px);
        frame.fill(&core, color.scale_alpha(particle.alpha));
    }
}

pub fn ambient_glow_layer<'a, M: 'a>(
    style: AmbientGlowStyle,
    is_dark: bool,
    accent: Color,
    phase: f32,
) -> Element<'a, M> {
    if style == AmbientGlowStyle::None {
        return Space::new().width(Length::Fixed(0.0)).height(Length::Fixed(0.0)).into();
    }

    Canvas::new(AmbientGlowProgram::new(style, is_dark, accent, phase))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn ambient_glow_layer_from_tokens<'a, M: 'a>(
    tokens: &ResolvedGlassTokens,
    accent: Color,
    phase: f32,
) -> Element<'a, M> {
    ambient_glow_layer(tokens.effective_ambient_glow, tokens.is_dark, accent, phase)
}
