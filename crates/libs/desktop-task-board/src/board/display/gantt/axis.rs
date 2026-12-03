use super::{AXIS_HEIGHT, ROW_HEIGHT};
use crate::message::TaskBoardMessage;
use crate::work_gantt::{Timeline, date_for_day, day_number};
use crate::work_views::GanttZoom;
use chrono::{Datelike, Months, Weekday};
use config_ui::DesktopLocale;
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::{Clipboard, Layout, Renderer as _, Shell, Widget, layout, renderer, widget};
use iced::widget::scrollable::Scrollable;
use iced::{
    Color, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse, window,
};

pub(super) struct TimelineLayer {
    timeline: Timeline,
    zoom: GanttZoom,
    height: f32,
    header_locale: Option<DesktopLocale>,
    project_path: Option<String>,
}

impl TimelineLayer {
    pub(super) fn header(timeline: Timeline, zoom: GanttZoom, locale: DesktopLocale, project_path: Option<String>) -> Self {
        Self { timeline, zoom, height: AXIS_HEIGHT, header_locale: Some(locale), project_path }
    }

    pub(super) fn tracks(timeline: Timeline, zoom: GanttZoom, height: f32) -> Self {
        Self { timeline, zoom, height, header_locale: None, project_path: None }
    }
}

#[derive(Default)]
struct AxisState {
    centered: Option<(i32, i32, GanttZoom)>,
}

impl<M: From<TaskBoardMessage>> Widget<M, Theme, Renderer> for TimelineLayer {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<AxisState>()
    }

    fn state(&self) -> widget::tree::State {
        widget::tree::State::new(AxisState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.timeline.width()), Length::Fixed(self.height))
    }

    fn layout(
        &mut self,
        _: &mut widget::Tree,
        _: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.resolve(self.timeline.width(), self.height, Size::ZERO))
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if self.header_locale.is_none()
            || !matches!(event, Event::Window(window::Event::RedrawRequested(_)))
            || viewport.width <= 0.0
        {
            return;
        }
        let state = tree.state.downcast_mut::<AxisState>();
        let key = (self.timeline.first_day, self.timeline.today_day, self.zoom);
        if state.centered != Some(key) {
            state.centered = Some(key);
            shell.publish(M::from(TaskBoardMessage::GanttSyncScroll {
                x: self.timeline.centered_x(self.timeline.today_day, viewport.width),
                project_path: self.project_path.clone(),
            }));
        }
    }

    fn draw(
        &self,
        _: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let palette = theme.extended_palette();
        let foreground = palette.background.base.text;
        let major_line = foreground.scale_alpha(0.14);
        let minor_line = foreground.scale_alpha(0.06);
        let primary = palette.primary.base.color;
        let days = self.timeline.visible_days(visible.x - bounds.x, visible.width);
        let first_visible = days.start;
        if self.header_locale.is_some() {
            fill(renderer, visible, palette.background.weak.color.scale_alpha(0.44));
        }
        for day in days {
            let Some(date) = date_for_day(day) else {
                continue;
            };
            let x = bounds.x + self.timeline.x_for_day(day);
            let week = date.weekday() == Weekday::Mon;
            let month = date.day() == 1;
            if matches!(date.weekday(), Weekday::Sat | Weekday::Sun) {
                fill(
                    renderer,
                    Rectangle { x, width: self.timeline.day_width, ..visible },
                    minor_line,
                );
            }
            if month || week || self.zoom == GanttZoom::Day {
                fill(
                    renderer,
                    Rectangle { x, width: 1.0, ..visible },
                    if month { major_line } else { minor_line },
                );
            }
            if let Some(locale) = self.header_locale {
                if month || day == first_visible {
                    let left = x.max(visible.x);
                    let right = date
                        .with_day(1)
                        .and_then(|first| first.checked_add_months(Months::new(1)))
                        .map_or(bounds.x + bounds.width, |next| {
                            bounds.x + self.timeline.x_for_day(day_number(next))
                        });
                    if right - left >= 72.0 {
                        let label = match locale {
                            DesktopLocale::English => date.format("%b %Y").to_string(),
                            _ => format!("{}年{}月", date.year(), date.month()),
                        };
                        draw_text(
                            renderer,
                            &visible,
                            label,
                            Point::new(left + 6.0, bounds.y + 5.0),
                            foreground,
                            12.0,
                        );
                    }
                }
                let muted = foreground.scale_alpha(0.68);
                let label = match self.zoom {
                    GanttZoom::Day => {
                        let weekday = match locale {
                            DesktopLocale::English => date.format("%a").to_string(),
                            _ => ["日", "一", "二", "三", "四", "五", "六"]
                                [date.weekday().num_days_from_sunday() as usize]
                                .to_owned(),
                        };
                        draw_text(
                            renderer,
                            &visible,
                            weekday,
                            Point::new(x + 5.0, bounds.y + 43.0),
                            muted,
                            9.0,
                        );
                        Some(date.day().to_string())
                    }
                    GanttZoom::Week if week => Some(date.day().to_string()),
                    GanttZoom::Month if month => Some(match locale {
                        DesktopLocale::English => date.format("%b %-d").to_string(),
                        _ => format!("{}月{}日", date.month(), date.day()),
                    }),
                    _ => None,
                };
                if let Some(label) = label {
                    draw_text(
                        renderer,
                        &visible,
                        label,
                        Point::new(x + 5.0, bounds.y + 28.0),
                        if day == self.timeline.today_day { primary } else { muted },
                        11.0,
                    );
                }
            }
        }

        if self.header_locale.is_some() {
            for offset in [25.0, AXIS_HEIGHT - 1.0] {
                fill(
                    renderer,
                    Rectangle { y: bounds.y + offset, height: 1.0, ..visible },
                    major_line,
                );
            }
        } else {
            let start = ((visible.y - bounds.y) / ROW_HEIGHT).floor() as usize;
            let end = ((visible.y + visible.height - bounds.y) / ROW_HEIGHT).ceil() as usize;
            for row in start..end {
                let y = bounds.y + (row + 1) as f32 * ROW_HEIGHT - 1.0;
                fill(renderer, Rectangle { y, height: 1.0, ..visible }, minor_line);
            }
        }

        let today_x = bounds.x
            + self.timeline.x_for_day(self.timeline.today_day)
            + self.timeline.day_width / 2.0;
        if today_x >= visible.x && today_x <= visible.x + visible.width {
            fill(
                renderer,
                Rectangle { x: today_x, width: 1.5, ..visible },
                primary.scale_alpha(0.82),
            );
        }
    }
}

fn fill(renderer: &mut Renderer, bounds: Rectangle, color: Color) {
    renderer.fill_quad(renderer::Quad { bounds, ..renderer::Quad::default() }, color);
}

fn draw_text(
    renderer: &mut Renderer,
    visible: &Rectangle,
    label: String,
    position: Point,
    color: Color,
    size: f32,
) {
    renderer.fill_text(
        text::Text {
            content: label,
            bounds: Size::new(92.0, 19.0),
            size: Pixels(size),
            line_height: text::LineHeight::default(),
            font: renderer.default_font(),
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        },
        position,
        color,
        *visible,
    );
}

// The body owns horizontal gestures. The header uses the same scroll operation
// and ignores gesture input so a programmatic scroll cannot echo into the body.
pub(super) struct PassiveHeader<'a, M>(pub Scrollable<'a, M>);

impl<M> Widget<M, Theme, Renderer> for PassiveHeader<'_, M> {
    fn tag(&self) -> widget::tree::Tag {
        self.0.tag()
    }

    fn state(&self) -> widget::tree::State {
        self.0.state()
    }

    fn children(&self) -> Vec<widget::Tree> {
        self.0.children()
    }

    fn diff(&self, tree: &mut widget::Tree) {
        self.0.diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.0.size()
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.layout(tree, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.0.operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if matches!(event, Event::Window(window::Event::RedrawRequested(_))) {
            self.0.update(
                tree,
                event,
                layout,
                mouse::Cursor::Unavailable,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0.draw(tree, renderer, theme, style, layout, mouse::Cursor::Unavailable, viewport);
    }
}
