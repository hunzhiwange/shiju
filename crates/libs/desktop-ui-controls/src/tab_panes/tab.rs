use super::{TAB_HEADER_HEIGHT, tab_header_id, tab_title_id};
use crate::single_line_label::SingleLineLabel;
use crate::tooltip::tooltip_dark_style;
use iced::widget::{Space, button, canvas, column, container, hover, row, text, tooltip};
use iced::{Color, Element, Length, Point, Theme};

pub const TAB_HEIGHT: f32 = 27.0;

struct TabCloseIcon {
    enabled: bool,
    active: bool,
}

impl<M> canvas::Program<M> for TabCloseIcon {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        theme: &Theme,
        bounds: iced::Rectangle,
        cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let palette = theme.palette();
        let extended = theme.extended_palette();
        let hovered = self.enabled && cursor.is_over(bounds);
        let color = if !self.enabled {
            palette.text.scale_alpha(0.28)
        } else if hovered {
            extended.danger.base.color
        } else if self.active {
            extended.primary.base.color
        } else if palette.background.r + palette.background.g + palette.background.b < 1.5 {
            Color::from_rgb8(238, 238, 238)
        } else {
            palette.text
        };
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let half_span = 3.4;
        let cross = canvas::Path::new(|path| {
            path.move_to(Point::new(center.x - half_span, center.y - half_span));
            path.line_to(Point::new(center.x + half_span, center.y + half_span));
            path.move_to(Point::new(center.x - half_span, center.y + half_span));
            path.line_to(Point::new(center.x + half_span, center.y - half_span));
        });
        frame.stroke(
            &cross,
            canvas::Stroke::default()
                .with_color(color)
                .with_width(if hovered { 1.6 } else { 0.7 })
                .with_line_cap(canvas::LineCap::Round),
        );
        vec![frame.into_geometry()]
    }
}

pub fn tab_width(title: &str) -> f32 {
    (title.chars().count() as f32 * 8.4 + 62.0).clamp(92.0, 260.0)
}

pub fn tab<'a, Message: Clone + 'a>(
    tab_id: u64,
    title: String,
    indicator: Option<Element<'a, Message>>,
    tab_width: f32,
    active: bool,
    select: Message,
    close: Option<Message>,
    close_label: Option<&'static str>,
) -> Element<'a, Message> {
    let can_close_tabs = close.is_some();
    let close_btn_size = 18.0;
    let close_slot_width = 26.0;

    let label = container(
        row![SingleLineLabel::new(title, 13.0).centered()]
            .extend(indicator)
            .spacing(6)
            .align_y(iced::Alignment::Center),
    );
    let label = label.id(tab_title_id(tab_id));
    let label = label.padding([0, 10]).center(Length::Fill);

    let close_btn = button(
        canvas::Canvas::new(TabCloseIcon { enabled: can_close_tabs, active })
            .width(close_btn_size)
            .height(close_btn_size),
    )
    .on_press_maybe(close)
    .height(Length::Fixed(close_btn_size))
    .width(Length::Fixed(close_btn_size))
    .padding(0)
    .style(|_, _| button::Style::default());
    let close_btn: Element<'a, Message> =
        if let Some(label) = close_label.filter(|_| can_close_tabs) {
            tooltip(close_btn, text(label).size(12), tooltip::Position::Bottom)
                .gap(6)
                .padding(7)
                .style(tooltip_dark_style)
                .into()
        } else {
            close_btn.into()
        };

    let close_slot = container(close_btn).center_x(close_slot_width).center_y(Length::Fill);
    let (slot, hover_close): (Element<'a, Message>, _) = if active {
        (close_slot.into(), None)
    } else {
        (Space::new().width(close_slot_width).into(), Some(close_slot))
    };
    let tab_body = button(row![label, slot].height(Length::Fill))
        .on_press(select)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(0)
        .style(move |theme: &Theme, status| {
            let palette = theme.extended_palette();
            button::Style {
                background: (status == button::Status::Hovered)
                    .then(|| palette.background.strong.color.scale_alpha(0.14).into()),
                text_color: if active { palette.primary.base.color } else { theme.palette().text },
                ..Default::default()
            }
        });

    let bottom_indicator = |visible| {
        container(Space::new().width(Length::Fill).height(3.0)).style(move |theme: &Theme| {
            let palette = theme.extended_palette();
            let color =
                if visible { palette.primary.base.color } else { palette.background.base.color };
            iced::widget::container::Style { background: Some(color.into()), ..Default::default() }
        })
    };
    let tab_item = column![tab_body, bottom_indicator(active)].width(tab_width).height(TAB_HEIGHT);
    let tab: Element<'a, Message> = if let Some(close) = hover_close {
        let close = container(close).align_right(Length::Fill).height(Length::Fill);
        hover(tab_item, column![close, bottom_indicator(true)])
    } else {
        tab_item.into()
    };
    container(tab).id(tab_header_id(tab_id)).center_y(TAB_HEADER_HEIGHT).into()
}
