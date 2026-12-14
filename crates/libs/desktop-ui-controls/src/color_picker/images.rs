use iced::Color;
use iced::widget::image;

use super::hsv::Hsv;

pub fn sv_image_handle(h: f32) -> image::Handle {
    let w = 256u32;
    let hpx = 256u32;

    let mut pixels = vec![0u8; (w * hpx * 4) as usize];

    for y in 0..hpx {
        let v = 1.0 - (y as f32 / (hpx.saturating_sub(1)).max(1) as f32);

        for x in 0..w {
            let s = x as f32 / (w.saturating_sub(1)).max(1) as f32;

            let c = Hsv { h, s, v }.to_color();

            let idx = ((y * w + x) * 4) as usize;

            pixels[idx] = (c.r * 255.0).round() as u8;
            pixels[idx + 1] = (c.g * 255.0).round() as u8;
            pixels[idx + 2] = (c.b * 255.0).round() as u8;
            pixels[idx + 3] = 255;
        }
    }

    image::Handle::from_rgba(w, hpx, pixels)
}

pub fn hue_image_handle() -> image::Handle {
    let w = 256u32;
    let hpx = 16u32;

    let mut pixels = vec![0u8; (w * hpx * 4) as usize];

    for y in 0..hpx {
        for x in 0..w {
            let hue = (x as f32 / (w.saturating_sub(1)).max(1) as f32) * 360.0;

            let c = Hsv { h: hue, s: 1.0, v: 1.0 }.to_color();

            let idx = ((y * w + x) * 4) as usize;

            pixels[idx] = (c.r * 255.0).round() as u8;
            pixels[idx + 1] = (c.g * 255.0).round() as u8;
            pixels[idx + 2] = (c.b * 255.0).round() as u8;
            pixels[idx + 3] = 255;
        }
    }

    image::Handle::from_rgba(w, hpx, pixels)
}

pub fn alpha_image_handle(rgb: Color) -> image::Handle {
    let w = 256u32;
    let hpx = 16u32;

    let mut pixels = vec![0u8; (w * hpx * 4) as usize];

    for y in 0..hpx {
        for x in 0..w {
            let a = x as f32 / (w.saturating_sub(1)).max(1) as f32;

            let c = Color { a, ..rgb };

            let idx = ((y * w + x) * 4) as usize;

            pixels[idx] = (c.r * 255.0).round() as u8;
            pixels[idx + 1] = (c.g * 255.0).round() as u8;
            pixels[idx + 2] = (c.b * 255.0).round() as u8;
            pixels[idx + 3] = (c.a * 255.0).round() as u8;
        }
    }

    image::Handle::from_rgba(w, hpx, pixels)
}

#[cfg(test)]
#[path = "images_tests.rs"]
mod images_tests;
