use iced::{Color, Theme};

pub const LEFT_TO_RIGHT_HIGHLIGHT_CYCLE_MS: u64 = 2_000;

pub fn animated_gradient_text_color(theme: &Theme, now_ms: u64, is_active: bool) -> Option<Color> {
    let base = theme.extended_palette().secondary.base.text;
    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;

    if !is_active {
        return Some(if is_dark { theme.palette().text } else { base });
    }

    let a = if is_dark { Color::WHITE.scale_alpha(0.35) } else { base.scale_alpha(0.45) };
    let b = theme.palette().primary.scale_alpha(if is_dark { 0.98 } else { 1.0 });

    let blink = (now_ms / 240).is_multiple_of(2);

    let primary = if blink { b } else { a };

    let lift = if is_dark { 0.14 } else { 0.16 };

    Some(mix_color(primary, Color::WHITE, lift))
}

pub fn left_to_right_sweep_mix(
    now_ms: u64,
    char_idx: usize,
    char_count: usize,
    is_active: bool,
) -> f32 {
    if !is_active || char_count == 0 {
        return 0.0;
    }

    let position =
        if char_count <= 1 { 0.5 } else { char_idx as f32 / char_count.saturating_sub(1) as f32 };
    let sweep_half_width = (0.78 / char_count as f32).clamp(0.16, 0.28);
    let cycle = (now_ms % LEFT_TO_RIGHT_HIGHLIGHT_CYCLE_MS) as f32
        / LEFT_TO_RIGHT_HIGHLIGHT_CYCLE_MS as f32;
    let center = cycle * (1.0 + sweep_half_width * 2.0) - sweep_half_width;
    let distance = (position - center).abs();
    let mix = (1.0 - distance / sweep_half_width).clamp(0.0, 1.0);
    let focused_mix = mix * mix;

    focused_mix * (3.0 - 2.0 * focused_mix)
}

pub fn neutral_sweep_text_color(
    theme: &Theme,
    base: Color,
    now_ms: u64,
    char_idx: usize,
    char_count: usize,
    is_active: bool,
) -> Color {
    if !is_active {
        return base;
    }

    let is_dark =
        theme.palette().background.r + theme.palette().background.g + theme.palette().background.b
            < 1.5;
    let highlight = if is_dark {
        mix_color(base, Color::WHITE, 0.42)
    } else {
        mix_color(base, Color::BLACK, 0.18)
    };

    mix_color(base, highlight, left_to_right_sweep_mix(now_ms, char_idx, char_count, true))
}

pub fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);

    Color::from_rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}
#[cfg(test)]
#[path = "animated_text_tests.rs"]
mod animated_text_tests;
