use std::f32::consts::TAU;
use std::sync::Arc;

use iced::advanced::graphics::text::{cosmic_text, font_system};
use iced::{Color, Point, Rectangle, Size, Vector};
use tiny_skia::{
    ColorU8, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap,
    PixmapPaint, Stroke, Transform,
};

use super::Shape;

#[derive(Debug, Clone)]
pub(super) struct Layer {
    pub(super) origin: Point,
    pub(super) color: Color,
    content: Content,
}

#[derive(Debug, Clone)]
enum Content {
    Line { points: Arc<[Point]>, path: Option<Arc<Path>>, closed: bool, width: f32 },
    Text(TextLayer),
}

#[derive(Debug, Clone)]
pub(super) struct TextLayer {
    pub(super) value: Arc<str>,
    pub(super) size: f32,
    pub(super) wrap_width: f32,
    bitmap: Arc<Pixmap>,
    offset: i32,
}

impl Layer {
    pub(super) fn pen(points: &[Point], width: f32, color: Color) -> Option<Self> {
        let origin = *points.first()?;
        let points = points.iter().map(|point| Point::ORIGIN + (*point - origin)).collect();
        Some(Self::line(origin, points, false, width, color))
    }

    pub(super) fn shape(shape: Shape, origin: Point, end: Point, width: f32, color: Color) -> Self {
        let delta = end - origin;
        if shape == Shape::Line {
            return Self::line(
                origin,
                vec![Point::ORIGIN, Point::ORIGIN + delta],
                false,
                width,
                color,
            );
        }
        if shape == Shape::Arrow {
            let length = delta.x.hypot(delta.y).max(f32::EPSILON);
            let unit = delta / length;
            let size = (width * 5.0).max(length * 0.18).min(length * 0.5);
            let normal = Vector::new(-unit.y, unit.x) * (size * 0.45);
            let base = end - unit * size;
            let points = [origin, end, base + normal, end, base - normal]
                .map(|point| Point::ORIGIN + (point - origin));
            return Self::line(origin, points.into(), false, width, color);
        }

        let left_top = Point::new(origin.x.min(end.x), origin.y.min(end.y));
        let width_px = delta.x.abs();
        let height_px = delta.y.abs();
        let points = shape_points(shape)
            .into_iter()
            .map(|point| Point::new(point.x * width_px, point.y * height_px))
            .collect();
        Self::line(left_top, points, true, width, color)
    }

    pub(super) fn text(
        origin: Point,
        value: &str,
        size: f32,
        wrap_width: f32,
        color: Color,
    ) -> Option<Self> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        let (bitmap, offset) = raster_text(value, size, wrap_width, color)?;
        Some(Self {
            origin,
            color,
            content: Content::Text(TextLayer {
                value: Arc::from(value),
                size,
                wrap_width,
                bitmap: Arc::new(bitmap),
                offset,
            }),
        })
    }

    fn line(origin: Point, points: Vec<Point>, closed: bool, width: f32, color: Color) -> Self {
        let mut builder = PathBuilder::new();
        if points.len() == 1 {
            builder.push_circle(points[0].x, points[0].y, width / 2.0);
        } else if let Some((first, rest)) = points.split_first() {
            builder.move_to(first.x, first.y);
            for point in rest {
                builder.line_to(point.x, point.y);
            }
            if closed {
                builder.close();
            }
        }
        Self {
            origin,
            color,
            content: Content::Line {
                points: points.into(),
                path: builder.finish().map(Arc::new),
                closed,
                width,
            },
        }
    }

    pub(super) fn text_content(&self) -> Option<&TextLayer> {
        match &self.content {
            Content::Text(text) => Some(text),
            Content::Line { .. } => None,
        }
    }

    pub(super) fn recolor(&self, color: Color) -> Option<Self> {
        match &self.content {
            Content::Text(text) => {
                Self::text(self.origin, &text.value, text.size, text.wrap_width, color)
            }
            Content::Line { .. } => Some(Self { color, ..self.clone() }),
        }
    }

    pub(super) fn hit(&self, point: Point, tolerance: f32, allow_interior: bool) -> bool {
        let point = Point::ORIGIN + (point - self.origin);
        match &self.content {
            Content::Text(text) => expand(text.bounds(Point::ORIGIN), tolerance).contains(point),
            Content::Line { points, closed, width, .. } => {
                let tolerance = tolerance + width / 2.0;
                if !expand(self.bounds(Point::ORIGIN), tolerance).contains(point) {
                    return false;
                }
                if points.len() == 1 {
                    return point.distance(points[0]) <= tolerance;
                }
                let edges = points.windows(2).map(|edge| (edge[0], edge[1])).chain(
                    (*closed).then(|| (*points.last().unwrap_or(&Point::ORIGIN), points[0])),
                );
                let mut interior = false;
                for (start, end) in edges {
                    if close_to_segment(point, start, end, tolerance) {
                        return true;
                    }
                    if allow_interior
                        && *closed
                        && (start.y > point.y) != (end.y > point.y)
                        && point.x
                            < (end.x - start.x) * (point.y - start.y) / (end.y - start.y) + start.x
                    {
                        interior = !interior;
                    }
                }
                interior
            }
        }
    }

    pub(super) fn selection_bounds(&self, offset: Vector) -> Rectangle {
        self.bounds(self.origin + offset)
    }

    fn bounds(&self, origin: Point) -> Rectangle {
        match &self.content {
            Content::Line { path: Some(path), width, points, .. } => {
                let bounds = path.bounds();
                let rect = Rectangle::new(
                    origin + Vector::new(bounds.left(), bounds.top()),
                    Size::new(bounds.width(), bounds.height()),
                );
                if points.len() == 1 { rect } else { expand(rect, width / 2.0) }
            }
            Content::Line { path: None, .. } => Rectangle::new(origin, Size::ZERO),
            Content::Text(text) => text.bounds(origin),
        }
    }

    pub(super) fn draw(&self, dest: &mut Pixmap, view: Transform) {
        self.draw_with_offset(dest, view, Vector::ZERO);
    }

    pub(super) fn draw_with_offset(&self, dest: &mut Pixmap, view: Transform, offset: Vector) {
        let origin = self.origin + offset;
        let view = view.pre_translate(origin.x, origin.y);
        match &self.content {
            Content::Line { path: Some(path), points, width, .. } => {
                let mut paint = Paint::default();
                let [r, g, b, a] = self.color.into_rgba8();
                paint.set_color_rgba8(r, g, b, a);
                paint.anti_alias = true;
                if points.len() == 1 {
                    dest.fill_path(path, &paint, FillRule::Winding, view, None);
                } else {
                    let stroke = Stroke {
                        width: *width,
                        line_cap: LineCap::Round,
                        line_join: LineJoin::Round,
                        ..Stroke::default()
                    };
                    dest.stroke_path(path, &paint, &stroke, view, None);
                }
            }
            Content::Line { path: None, .. } => {}
            Content::Text(text) => {
                let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
                dest.draw_pixmap(
                    -text.offset,
                    0,
                    text.bitmap.as_ref().as_ref(),
                    &paint,
                    view,
                    None,
                );
            }
        }
    }
}

impl TextLayer {
    fn bounds(&self, origin: Point) -> Rectangle {
        Rectangle::new(
            origin - Vector::new(self.offset as f32, 0.0),
            Size::new(self.bitmap.width() as f32, self.bitmap.height() as f32),
        )
    }
}

pub(super) fn expand(rect: Rectangle, by: f32) -> Rectangle {
    Rectangle {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + by * 2.0,
        height: rect.height + by * 2.0,
    }
}

fn close_to_segment(point: Point, start: Point, end: Point, tolerance: f32) -> bool {
    let segment = end - start;
    let from_start = point - start;
    let length_squared = segment.x * segment.x + segment.y * segment.y;
    let fraction = if length_squared > 0.0 {
        ((segment.x * from_start.x + segment.y * from_start.y) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    point.distance(start + segment * fraction) <= tolerance
}

fn shape_points(shape: Shape) -> Vec<Point> {
    let points: &[(f32, f32)] = match shape {
        Shape::Rectangle => &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        Shape::Triangle => &[(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)],
        Shape::Diamond => &[(0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (0.0, 0.5)],
        Shape::Ellipse => {
            return (0..96)
                .map(|step| {
                    let (sin, cos) = (step as f32 * TAU / 96.0).sin_cos();
                    Point::new(0.5 + cos / 2.0, 0.5 + sin / 2.0)
                })
                .collect();
        }
        Shape::Star => {
            return (0..10)
                .map(|step| {
                    let (sin, cos) = (step as f32 * TAU / 10.0).sin_cos();
                    let radius = if step % 2 == 0 { 0.5 } else { 0.21 };
                    Point::new(0.5 + sin * radius, 0.5 - cos * radius)
                })
                .collect();
        }
        Shape::Heart => {
            return (0..96)
                .map(|step| {
                    let angle = step as f32 * TAU / 96.0;
                    let x = angle.sin().powi(3);
                    let y = 13.0 * angle.cos()
                        - 5.0 * (2.0 * angle).cos()
                        - 2.0 * (3.0 * angle).cos()
                        - (4.0 * angle).cos();
                    Point::new((x + 1.0) / 2.0, (12.0 - y) / 29.0)
                })
                .collect();
        }
        Shape::Line | Shape::Arrow => unreachable!("open shapes are constructed separately"),
    };
    points.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

fn raster_text(value: &str, size: f32, wrap_width: f32, color: Color) -> Option<(Pixmap, i32)> {
    let mut shared_fonts = font_system().write().ok()?;
    let fonts = shared_fonts.raw();
    let line_height = (size * 1.35).ceil();
    let margin = (size * 0.2).ceil() as i32;

    let mut buffer = cosmic_text::Buffer::new(fonts, cosmic_text::Metrics::new(size, line_height));
    buffer.set_size(fonts, Some(wrap_width), None);
    buffer.set_wrap(fonts, cosmic_text::Wrap::WordOrGlyph);
    buffer.set_text(
        fonts,
        value,
        &cosmic_text::Attrs::new().family(cosmic_text::Family::Name("Noto Sans CJK SC")),
        cosmic_text::Shaping::Advanced,
        Some(cosmic_text::Align::Left),
    );
    let mut width: f32 = 0.0;
    let mut height: f32 = 0.0;
    for line in buffer.layout_runs() {
        width = width.max(line.line_w);
        height = height.max(line.line_top + line.line_height);
    }
    let width = width.ceil() as u32 + 2 * margin as u32;
    let height = height.ceil() as u32 + margin as u32;
    let mut bitmap = Pixmap::new(width, height)?;

    let [r, g, b, a] = color.into_rgba8();
    let mut cache = cosmic_text::SwashCache::new();
    buffer.draw(fonts, &mut cache, cosmic_text::Color::rgb(r, g, b), |x, y, _, _, glyph| {
        let x = x + margin;
        if x < 0 || y < 0 || x as u32 >= width || y as u32 >= height || glyph.a() == 0 {
            return;
        }
        let pixel = &mut bitmap.pixels_mut()[y as usize * width as usize + x as usize];
        let existing = pixel.demultiply();
        let mut blended =
            image::Rgba([existing.red(), existing.green(), existing.blue(), existing.alpha()]);
        let opacity = ((u16::from(glyph.a()) * u16::from(a) + 127) / 255) as u8;
        image::Pixel::blend(&mut blended, &image::Rgba([glyph.r(), glyph.g(), glyph.b(), opacity]));
        *pixel = ColorU8::from_rgba(blended[0], blended[1], blended[2], blended[3]).premultiply();
    });
    Some((bitmap, margin))
}
