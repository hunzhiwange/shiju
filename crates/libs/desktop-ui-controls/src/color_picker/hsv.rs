use iced::Color;

#[derive(Debug, Clone, Copy)]
pub struct Hsv {
    pub h: f32,

    pub s: f32,

    pub v: f32,
}

impl Hsv {
    pub fn from_color(color: Color) -> Self {
        let r = color.r;
        let g = color.g;
        let b = color.b;

        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let h = if delta == 0.0 {
            0.0
        } else if max == r {
            60.0 * ((g - b) / delta % 6.0)
        } else if max == g {
            60.0 * ((b - r) / delta + 2.0)
        } else {
            60.0 * ((r - g) / delta + 4.0)
        };

        let h = if h < 0.0 { h + 360.0 } else { h };

        let s = if max == 0.0 { 0.0 } else { delta / max };

        let v = max;

        Self { h, s, v }
    }

    pub fn to_color(self) -> Color {
        let c = self.v * self.s;

        let x = c * (1.0 - ((self.h / 60.0) % 2.0 - 1.0).abs());

        let m = self.v - c;

        let (r, g, b) = if self.h < 60.0 {
            (c, x, 0.0)
        } else if self.h < 120.0 {
            (x, c, 0.0)
        } else if self.h < 180.0 {
            (0.0, c, x)
        } else if self.h < 240.0 {
            (0.0, x, c)
        } else if self.h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Color::from_rgb(r + m, g + m, b + m)
    }
}

#[cfg(test)]
#[path = "hsv_tests.rs"]
mod tests;
