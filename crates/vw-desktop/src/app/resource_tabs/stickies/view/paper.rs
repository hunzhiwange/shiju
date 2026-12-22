use super::*;
use Shape::*;
use canvas::{Frame, Path, Stroke};
use iced::Size;

pub(super) const STYLES: [(Shape, &str); 16] = [
    (Soft, "柔纸"),
    (Ruffled, "波纹纸"),
    (Creased, "折痕纸"),
    (Peeled, "卷角纸"),
    (Taped, "胶带纸"),
    (Clipped, "回形针"),
    (Round, "圆形纸"),
    (Torn, "撕页"),
    (Bookmark, "书签"),
    (Grid, "方格纸"),
    (Pad, "长便笺"),
    (Ruled, "横线纸"),
    (Double, "双层纸"),
    (Adhesive, "背胶纸"),
    (Crumpled, "揉皱纸"),
    (Glass, "磨砂玻璃"),
];

pub(super) fn ink(ink: Ink) -> Color {
    match ink {
        Ink::Graphite => INK,
        Ink::Black => Color::BLACK,
        Ink::Blue => Color::from_rgb8(18, 53, 121),
        Ink::Red => Color::from_rgb8(132, 24, 27),
        Ink::Green => Color::from_rgb8(17, 78, 49),
        Ink::Sepia => Color::from_rgb8(94, 55, 23),
    }
}

pub(super) struct Sheet(pub Shape, pub Paper, pub bool);

impl canvas::Program<Message> for Sheet {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if bounds.width < 12.0 || bounds.height < 16.0 {
            return vec![];
        }
        let shape = self.0;
        let base = paper_color(self.1);
        let w = bounds.width - 8.0;
        let h = bounds.height - 12.0;
        frame.translate(Vector::new(4.0, 5.0));
        let p = |x: f32, y: f32| Point::new(w * x, h * y);
        let white = |a| Color::WHITE.scale_alpha(a);
        let black = |a| Color::BLACK.scale_alpha(a);
        let light =
            Color::from_rgb(base.r * 0.72 + 0.28, base.g * 0.72 + 0.28, base.b * 0.72 + 0.28);
        let fill = canvas::gradient::Linear::new(Point::ORIGIN, p(0.87, 1.0))
            .add_stop(0.0, light)
            .add_stop(1.0, base);
        let outline = match shape {
            Round => Path::new(|b| {
                b.move_to(p(0.5, 0.0));
                b.bezier_curve_to(p(1.17, 0.0), p(1.17, 1.0), p(0.5, 1.0));
                b.bezier_curve_to(p(-0.17, 1.0), p(-0.17, 0.0), p(0.5, 0.0));
                b.close();
            }),
            Ruffled | Creased | Grid | Crumpled => Path::new(|b| {
                b.move_to(Point::ORIGIN);
                b.line_to(p(1.0, 0.0));
                b.line_to(p(1.0, 0.93));
                b.bezier_curve_to(p(0.83, 1.04), p(0.74, 0.90), p(0.53, 0.96));
                b.bezier_curve_to(p(0.30, 1.02), p(0.29, 0.9), p(0.0, 1.0));
                b.close();
            }),
            Peeled => {
                polygon(&[Point::ORIGIN, p(1.0, 0.0), p(1.0, 0.84), p(0.88, 1.0), p(0.0, 1.0)])
            }
            Torn => Path::new(|b| {
                b.move_to(Point::ORIGIN);
                for i in 0..=12 {
                    b.line_to(p(if i % 2 == 0 { 0.96 } else { 1.0 }, i as f32 / 12.0));
                }
                b.line_to(p(0.66, 0.98));
                b.line_to(p(0.5, 1.0));
                b.line_to(p(0.3, 0.98));
                b.line_to(p(0.0, 1.0));
                b.close();
            }),
            _ => Path::rounded_rectangle(
                Point::ORIGIN,
                Size::new(w, h),
                if shape == Glass { 16.0.into() } else { 4.0.into() },
            ),
        };
        frame.with_save(|frame| {
            for _ in 0..4 {
                frame.translate(Vector::new(0.35, 1.1));
                frame.fill(&outline, black(0.05));
            }
        });
        if shape == Double {
            frame.with_save(|frame| {
                frame.translate(Vector::new(-3.0, 4.0));
                frame.fill(&outline, Color::from_rgb8(235, 228, 204));
            });
        }
        frame.fill(&outline, fill);
        match shape {
            Grid | Pad | Torn | Ruled => {
                let step = if shape == Grid { 12 } else { 19 };
                let lines = Path::new(|b| {
                    for y in (12..(h * 0.92) as usize).step_by(step) {
                        b.move_to(Point::new(w * 0.06, y as f32));
                        b.line_to(Point::new(w * 0.94, y as f32));
                    }
                    if shape == Grid {
                        for x in (10..(w * 0.96) as usize).step_by(step) {
                            b.move_to(Point::new(x as f32, 4.0));
                            b.line_to(Point::new(x as f32, h * 0.93));
                        }
                    }
                });
                frame.stroke(
                    &lines,
                    Stroke::default()
                        .with_width(0.7)
                        .with_color(Color::from_rgba8(62, 96, 145, 0.23)),
                );
                if shape == Ruled {
                    frame.stroke(
                        &Path::line(p(0.09, 0.0), p(0.09, 1.0)),
                        Stroke::default().with_color(Color::from_rgba8(185, 48, 36, 0.42)),
                    );
                } else if matches!(shape, Pad | Torn) {
                    for y in (9..h as usize).step_by(14) {
                        frame.fill(&Path::circle(Point::new(6.0, y as f32), 1.7), black(0.32));
                    }
                }
            }
            Adhesive | Crumpled => {
                frame.fill_rectangle(Point::ORIGIN, Size::new(w, h * 0.17), black(0.065));
                if shape == Crumpled {
                    for i in 0..10 {
                        let x = i as f32 / 10.0;
                        let y = 0.74 + (i as f32 * 2.3).sin() * 0.1;
                        let edge = polygon(&[p(x, 0.91), p(x + 0.06, y), p(x + 0.1, 0.92)]);
                        frame.fill(&edge, if i % 2 == 0 { white(0.17) } else { black(0.065) });
                    }
                }
            }
            Peeled => {
                frame.fill(&polygon(&[p(0.85, 1.0), p(1.0, 0.80), p(0.88, 0.85)]), black(0.14));
                frame.fill(&polygon(&[p(0.88, 1.0), p(1.0, 0.84), p(0.89, 0.86)]), white(0.55));
            }
            Creased => {
                for (a, b, c) in [
                    (p(0.0, 0.32), p(0.28, 0.0), p(0.32, 0.0)),
                    (p(0.62, 0.1), p(0.94, 0.37), p(0.92, 0.39)),
                    (p(0.33, 0.74), p(0.67, 0.87), p(0.65, 0.89)),
                ] {
                    frame.fill(&polygon(&[a, b, c]), white(0.29));
                }
            }
            Ruffled => frame.fill(
                &polygon(&[p(0.0, 0.72), p(1.0, 0.66), p(1.0, 0.93), p(0.0, 0.94)]),
                white(0.19),
            ),
            Bookmark => frame.fill(
                &polygon(&[
                    p(0.80, 0.0),
                    p(0.90, 0.0),
                    p(0.90, 0.24),
                    p(0.85, 0.18),
                    p(0.80, 0.24),
                ]),
                Color::from_rgba8(187, 53, 39, 0.76),
            ),
            Glass => frame.fill(&outline, white(0.35)),
            _ => {}
        }
        let edge = if self.2 {
            Color::from_rgb8(17, 124, 247)
        } else if shape == Glass {
            white(0.83)
        } else {
            black(0.07)
        };
        frame.stroke(
            &outline,
            Stroke::default().with_width(if self.2 { 2.3 } else { 1.0 }).with_color(edge),
        );
        if matches!(shape, Taped | Grid | Ruled) {
            let tape = polygon(&[
                Point::new(w * 0.32, -3.0),
                Point::new(w * 0.68, -5.0),
                Point::new(w * 0.69, 8.0),
                Point::new(w * 0.33, 10.0),
            ]);
            frame.fill(
                &tape,
                if shape == Grid { Color::from_rgba8(186, 148, 106, 0.75) } else { white(0.58) },
            );
            frame.stroke(&tape, Stroke::default().with_color(black(0.08)));
        }
        if matches!(shape, Clipped | Double) {
            let x = w * 0.78;
            let clip = Path::new(|b| {
                b.move_to(Point::new(x, 18.0));
                b.line_to(Point::new(x, 1.0));
                b.bezier_curve_to(
                    Point::new(x, -6.0),
                    Point::new(x + 10.0, -6.0),
                    Point::new(x + 10.0, 1.0),
                );
                b.line_to(Point::new(x + 10.0, 22.0));
                b.bezier_curve_to(
                    Point::new(x + 10.0, 27.0),
                    Point::new(x + 3.0, 27.0),
                    Point::new(x + 3.0, 22.0),
                );
                b.line_to(Point::new(x + 3.0, 5.0));
            });
            frame.stroke(&clip, Stroke::default().with_width(3.0).with_color(black(0.38)));
            frame.stroke(&clip, Stroke::default().with_width(1.6).with_color(white(0.83)));
        }
        vec![frame.into_geometry()]
    }
}

fn polygon(points: &[Point]) -> Path {
    Path::new(|b| {
        b.move_to(points[0]);
        for point in &points[1..] {
            b.line_to(*point);
        }
        b.close();
    })
}

pub(super) fn sheet<'a>(note: &Note, selected: bool, content: impl Into<View<'a>>) -> View<'a> {
    let pad: [u16; 2] = match note.shape {
        Round => [30, 32],
        Torn | Pad | Ruled => [18, 22],
        Clipped | Double | Bookmark => [25, 17],
        _ => [19, 17],
    };
    surface(note, selected, content.into(), pad.map(f32::from))
}

pub(super) fn surface<'a>(
    note: &Note,
    selected: bool,
    content: View<'a>,
    pad: [f32; 2],
) -> View<'a> {
    let paper =
        canvas(Sheet(note.shape, note.paper, selected)).width(Length::Fill).height(Length::Fill);
    let content =
        container(content).padding(pad).width(Length::Fill).height(Length::Fill).clip(true);
    stack![paper, content].into()
}
