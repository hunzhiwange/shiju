use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{icon_svg, icons::icon_btn_svg_style};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use iced::widget::{Space, container, hover, mouse_area, text, tooltip};
use iced::{Border, Element, Length, Subscription, Theme, mouse, window};

#[derive(Debug, Clone)]
pub enum DragEvent {
    Start(String),
    Hover(String),
    Leave(String),
    Drop,
    Cancel,
}

pub struct DragView<'a> {
    pub source: &'a str,
    pub target: Option<&'a str>,
}

pub fn with_handle<'a, Message: Clone + 'a>(
    row: Element<'a, Message>,
    logo_size: f32,
    left_padding: u16,
    i18n: I18n,
    path: &str,
    drag: Option<&DragView<'_>>,
    message: impl Fn(DragEvent) -> Message,
) -> Element<'a, Message> {
    if drag.is_some_and(|drag| drag.source != path) {
        return row;
    }

    let dragging = drag.is_some();
    let grip = container(icon_svg(Icon::ArrowsMove, 14.0).style(icon_btn_svg_style))
        .center(logo_size.min(22.0))
        .style(|theme: &Theme| container::Style {
            background: Some(theme.extended_palette().background.weak.color.into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        });
    let grip = mouse_area(grip).interaction(if dragging {
        mouse::Interaction::Grabbing
    } else {
        mouse::Interaction::Grab
    });
    let grip = if drag.is_none() {
        grip.on_press(message(DragEvent::Start(path.to_owned())))
    } else {
        grip
    };
    let grip = tooltip(grip, text(i18n.__("拖动排序")).size(12), tooltip::Position::Top)
        .gap(4)
        .padding(6)
        .style(tooltip_dark_style);
    let grip = container(grip).center(logo_size);
    hover(
        row,
        container(grip)
            .align_left(Length::Fill)
            .center_y(Length::Fill)
            .padding(iced::padding::left(u32::from(left_padding))),
    )
}

pub fn drop_target<'a, Message: Clone + 'a>(
    content: Element<'a, Message>,
    path: &str,
    drag: Option<&DragView<'_>>,
    can_drop: bool,
    message: impl Fn(DragEvent) -> Message,
) -> Element<'a, Message> {
    let Some(drag) = drag else { return content };
    if !can_drop || drag.source == path {
        return content;
    }
    let highlight = drag.target == Some(path);
    let outline = container(Space::new()).width(Length::Fill).height(Length::Fill).style(
        move |theme: &iced::Theme| container::Style {
            border: if highlight {
                Border { color: theme.palette().primary, width: 1.0, radius: 6.0.into() }
            } else {
                Border::default()
            },
            ..Default::default()
        },
    );
    let content = iced::widget::stack![content, outline];
    mouse_area(content)
        .on_enter(message(DragEvent::Hover(path.to_owned())))
        .on_exit(message(DragEvent::Leave(path.to_owned())))
        .into()
}

pub fn subscription(main: Option<window::Id>) -> Subscription<DragEvent> {
    iced::event::listen_with(|event, _, id| {
        use iced::{Event, keyboard, touch};
        let event = match event {
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => DragEvent::Drop,
            Event::Mouse(mouse::Event::CursorLeft)
            | Event::Window(window::Event::Unfocused)
            | Event::Touch(touch::Event::FingerLost { .. })
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => DragEvent::Cancel,
            _ => return None,
        };
        Some((id, event))
    })
    .with(main)
    .map(
        |(main, (id, event))| {
            if main.is_none_or(|main| main == id) { event } else { DragEvent::Cancel }
        },
    )
}
