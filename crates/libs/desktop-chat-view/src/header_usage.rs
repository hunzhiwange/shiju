use desktop_i18n::I18n;
use iced::widget::canvas::path::Arc;
use iced::widget::canvas::{Frame, Geometry, Path as CanvasPath, Program, Stroke};
use iced::{Color, Radians, Theme};
use std::f32::consts::{FRAC_PI_2, TAU};
#[derive(Debug, Clone, Copy)]
pub struct UsageRing {
    pub percent: Option<f32>,
}

pub fn context_usage_labels(
    i18n: I18n,
    input_tokens: i64,
    input_limit: u64,
    context_limit: i64,
    percent: Option<f32>,
) -> [String; 3] {
    let input = if input_limit > 0 { input_limit.to_string() } else { "—".to_owned() };
    let context = if context_limit > 0 { context_limit.to_string() } else { "—".to_owned() };
    let usage = percent.map_or_else(|| "—".to_owned(), |value| format!("{value:.1}%"));
    [
        i18n.format("输入窗口: %d / %s", &[input_tokens.into(), input.into()])
            .expect("valid input usage template"),
        i18n.format("上下文上限: %s", &[context.into()]).expect("valid context limit template"),
        i18n.format("使用率: %s", &[usage.into()]).expect("valid usage rate template"),
    ]
}

impl<Message> Program<Message> for UsageRing {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return vec![frame.into_geometry()];
        }

        let size = bounds.size();
        let center = iced::Point::new(size.width / 2.0, size.height / 2.0);
        let radius = (size.width.min(size.height) / 2.0) - 2.0;
        let stroke_width = 2.4;

        let percent_val = self.percent.map(|value| value.clamp(0.0, 100.0));
        let text_color = theme.extended_palette().secondary.base.text;
        let content = percent_val.map_or_else(|| "—".to_owned(), |value| format!("{value:.0}"));
        let estimated_width = content.chars().count() as f32 * 8.0 * 0.6;
        let estimated_height = 8.0;
        let offset = iced::Vector::new(estimated_width / 2.0, estimated_height / 1.6);

        frame.fill_text(iced::widget::canvas::Text {
            content,
            position: center - offset,
            color: text_color,
            size: 8.0.into(),
            ..Default::default()
        });

        let bg_color = theme.extended_palette().background.strong.color;
        let bg_path = CanvasPath::circle(center, radius);
        frame.stroke(
            &bg_path,
            Stroke { width: stroke_width, style: bg_color.into(), ..Stroke::default() },
        );

        let percent = percent_val.unwrap_or(0.0) / 100.0;
        let progress_color = if percent < 0.7 {
            Color::from_rgb8(0x2E, 0xC2, 0x7E)
        } else if percent < 0.9 {
            Color::from_rgb8(0xF5, 0xA6, 0x23)
        } else {
            Color::from_rgb8(0xE5, 0x3E, 0x3E)
        };

        if percent > 0.0 {
            let progress_path = if percent == 1.0 {
                bg_path
            } else {
                CanvasPath::new(|path| {
                    path.arc(Arc {
                        center,
                        radius,
                        start_angle: Radians(-FRAC_PI_2),
                        end_angle: Radians(-FRAC_PI_2 + TAU * percent),
                    });
                })
            };

            frame.stroke(
                &progress_path,
                Stroke { width: stroke_width, style: progress_color.into(), ..Stroke::default() },
            );
        }

        vec![frame.into_geometry()]
    }
}
