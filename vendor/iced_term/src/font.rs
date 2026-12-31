use crate::settings::FontSettings;
use iced::font::{Style as FontStyle, Weight as FontWeight};
use iced::{Font, Size};
use iced_core::{
    alignment::Vertical,
    text::{Alignment, LineHeight, Paragraph, Shaping as TextShaping},
    Text,
};
use iced_graphics::text::paragraph;

const PRINTABLE_ASCII: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
const ASCII_WIDTH_SAMPLES: [&str; 4] = [" ", "i", "m", "W"];
const SINGLE_GLYPH_TOLERANCE: f32 = 0.01;
const FULL_ASCII_RUN_TOLERANCE: f32 = 0.05;

#[derive(Debug, Clone)]
pub struct TermFont {
    pub(crate) size: f32,
    pub(crate) font_type: Font,
    pub(crate) scale_factor: f32,
    pub(crate) measure: Size<f32>,
    ascii_batchable: [bool; 4],
}

impl TermFont {
    pub fn new(settings: FontSettings) -> Self {
        let measure = font_measure(
            settings.size,
            settings.scale_factor,
            settings.font_type,
        );
        let ascii_batchable = detect_ascii_batchable(
            settings.size,
            settings.scale_factor,
            settings.font_type,
            measure.width,
        );
        Self {
            size: settings.size,
            font_type: settings.font_type,
            scale_factor: settings.scale_factor,
            measure,
            ascii_batchable,
        }
    }

    pub fn sync(&mut self) {
        self.measure =
            font_measure(self.size, self.scale_factor, self.font_type);
        self.ascii_batchable = detect_ascii_batchable(
            self.size,
            self.scale_factor,
            self.font_type,
            self.measure.width,
        );
    }

    pub(crate) fn can_batch_ascii(
        &self,
        bold: bool,
        italic: bool,
        cell_width: f32,
    ) -> bool {
        let index = (usize::from(bold) << 1) | usize::from(italic);
        self.ascii_batchable[index]
            && (self.measure.width - cell_width).abs() <= SINGLE_GLYPH_TOLERANCE
    }
}

fn font_measure(
    font_size: f32,
    scale_factor: f32,
    font_type: Font,
) -> Size<f32> {
    let paragraph = paragraph::Paragraph::with_text(Text {
        content: "m",
        font: font_type,
        size: iced_core::Pixels(font_size),
        align_y: Vertical::Center,
        align_x: Alignment::Center,
        shaping: TextShaping::Advanced,
        line_height: LineHeight::Relative(scale_factor),
        bounds: Size::INFINITE,
        wrapping: iced_core::text::Wrapping::Glyph,
    });

    paragraph.min_bounds()
}

fn detect_ascii_batchable(
    font_size: f32,
    scale_factor: f32,
    base_font: Font,
    expected_cell_width: f32,
) -> [bool; 4] {
    if !expected_cell_width.is_finite() || expected_cell_width <= 0.0 {
        return [false; 4];
    }
    let mut batchable = [false; 4];
    for bold in [false, true] {
        for italic in [false, true] {
            let mut variant = base_font;
            if bold {
                variant.weight = FontWeight::Bold;
            }
            if italic {
                variant.style = FontStyle::Italic;
            }
            let index = (usize::from(bold) << 1) | usize::from(italic);
            batchable[index] = is_variant_ascii_monospace(
                font_size,
                scale_factor,
                variant,
                expected_cell_width,
            );
        }
    }
    batchable
}

fn is_variant_ascii_monospace(
    font_size: f32,
    scale_factor: f32,
    font_type: Font,
    expected_cell_width: f32,
) -> bool {
    let measure_width = |content: &str| {
        let paragraph = paragraph::Paragraph::with_text(Text {
            content,
            font: font_type,
            size: iced_core::Pixels(font_size),
            align_y: Vertical::Center,
            align_x: Alignment::Left,
            shaping: TextShaping::Basic,
            line_height: LineHeight::Relative(scale_factor),
            bounds: Size::INFINITE,
            wrapping: iced_core::text::Wrapping::None,
        });
        paragraph.min_bounds().width
    };

    if !ASCII_WIDTH_SAMPLES.iter().all(|sample| {
        (measure_width(sample) - expected_cell_width).abs()
            <= SINGLE_GLYPH_TOLERANCE
    }) {
        return false;
    }

    let expected_total = expected_cell_width * PRINTABLE_ASCII.len() as f32;
    (measure_width(PRINTABLE_ASCII) - expected_total).abs()
        <= FULL_ASCII_RUN_TOLERANCE
}
