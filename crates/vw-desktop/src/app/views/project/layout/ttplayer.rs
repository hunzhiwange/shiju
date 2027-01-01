use crate::app::{
    App, Message,
    components::{chat_panel, input_panel},
    message::ChatMessage,
    state::{ChatPanelMode, UserQuestionMarker},
};
use config_ui::DesktopLocale;
use desktop_chat_view::panel::PanelPhase;
use iced::{
    Background, Border, Color, Degrees, Element, Gradient, Length, Size, gradient,
    widget::{Space, button, column, container, progress_bar, responsive, row, text},
};

#[derive(Clone, Copy)]
struct Finish {
    highlight: Color,
    face: Color,
    edge: Color,
    paper: Color,
    ink: Color,
}

impl Finish {
    fn new(dark: bool) -> Self {
        let rgb = Color::from_rgb8;
        if dark {
            Self {
                highlight: rgb(65, 96, 123),
                face: rgb(27, 49, 72),
                edge: rgb(87, 129, 161),
                paper: rgb(13, 29, 44),
                ink: rgb(222, 241, 255),
            }
        } else {
            Self {
                highlight: Color::WHITE,
                face: rgb(174, 205, 236),
                edge: rgb(101, 148, 190),
                paper: rgb(242, 249, 255),
                ink: rgb(18, 53, 93),
            }
        }
    }

    fn bevel(self) -> container::Style {
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, self.highlight)
                    .add_stop(0.46, self.highlight)
                    .add_stop(0.52, self.face)
                    .add_stop(1.0, self.face),
            ))),
            text_color: Some(self.ink),
            border: Border { color: self.edge, width: 1.0, radius: 3.0.into() },
            ..Default::default()
        }
    }

    fn inset(self) -> container::Style {
        container::Style {
            background: Some(self.paper.into()),
            text_color: Some(self.ink),
            border: Border { color: self.edge, width: 1.0, radius: 2.0.into() },
            ..Default::default()
        }
    }
}

fn playlist<'a>(
    markers: &'a [UserQuestionMarker],
    current: usize,
    height: f32,
    finish: Finish,
    locale: DesktopLocale,
) -> Element<'a, Message> {
    let (label, first, latest) = match locale {
        DesktopLocale::SimplifiedChinese => ("提问列表", "首条提问", "最新消息"),
        DesktopLocale::TraditionalChinese => ("提問清單", "首條提問", "最新訊息"),
        DesktopLocale::English => ("Questions", "First", "Latest"),
    };
    // Keep the visible tracks bounded even for very long sessions.
    let slots = ((height - 96.0) / 26.0).floor() as usize;
    let start = current.saturating_sub(slots / 2).min(markers.len().saturating_sub(slots));
    let mut list = column![
        container(
            row![
                text(label).size(13),
                Space::new().width(Length::Fill),
                text(format!("{:02} / {:02}", current + 1, markers.len())).size(12)
            ]
            .align_y(iced::Center)
        )
        .padding([6, 9])
        .style(move |_| finish.bevel())
    ];
    for (index, track) in markers.iter().enumerate().skip(start).take(slots) {
        let selected = index == current;
        let preview = track.preview.lines().find(|line| !line.trim().is_empty()).unwrap_or("…");
        let line = row![
            text(format!("{:02}", index + 1)).size(12).width(26),
            container(text(preview).size(13).wrapping(iced::widget::text::Wrapping::None))
                .width(Length::Fill)
                .height(18)
                .clip(true)
        ]
        .align_y(iced::Center);
        list = list.push(
            button(line)
                .width(Length::Fill)
                .height(26)
                .padding([4, 8])
                .style(move |_, status| {
                    let bg = if selected {
                        Color::from_rgb8(22, 96, 171)
                    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        finish.face
                    } else if index % 2 == 0 {
                        finish.highlight.scale_alpha(0.24)
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(bg.into()),
                        text_color: if selected { Color::WHITE } else { finish.ink },
                        ..Default::default()
                    }
                })
                .on_press(Message::Chat(Box::new(ChatMessage::LocateChatMessageIndex(
                    track.message_idx,
                )))),
        );
    }
    list = list.push(Space::new().height(Length::Fill)).push(
        progress_bar(0.0..=markers.len() as f32, (current + 1) as f32).girth(5).style(move |_| {
            progress_bar::Style {
                background: finish.face.into(),
                bar: Color::from_rgb8(18, 176, 141).into(),
                border: iced::border::rounded(1),
            }
        }),
    );
    let jump = |label: &'static str, action| {
        button(container(text(label).size(12)).center_x(Length::Fill))
            .padding([5, 2])
            .width(Length::Fill)
            .style(move |_, status| button::Style {
                background: Some(
                    match status {
                        button::Status::Pressed => finish.edge,
                        button::Status::Hovered => finish.highlight,
                        _ => finish.face,
                    }
                    .into(),
                ),
                text_color: finish.ink,
                border: Border { color: finish.edge, width: 1.0, radius: 2.0.into() },
                ..Default::default()
            })
            .on_press(Message::Chat(Box::new(action)))
    };
    let list = list.push(
        row![
            jump(first, ChatMessage::LocateChatMessageIndex(markers[0].message_idx)),
            jump(latest, ChatMessage::ScrollToBottom)
        ]
        .spacing(2),
    );
    container(list).width(208).height(Length::Fill).padding(2).style(move |_| finish.inset()).into()
}

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let finish = Finish::new(app.appearance.app_theme.extended_palette().is_dark);
    let (lyrics, queue) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => ("歌词秀 · 对话", "排队"),
        DesktopLocale::TraditionalChinese => ("歌詞秀 · 對話", "排隊"),
        DesktopLocale::English => ("Lyrics · Chat", "Queued"),
    };
    let started = pane.focused && pane.phase == PanelPhase::Started;
    let markers = &app.chat_view.active_session_view_state.user_question_markers;
    let mut panes = row![].spacing(5).height(Length::Fill);
    if started
        && matches!(app.chat_view.chat_panel_mode, ChatPanelMode::Conversation)
        && size.width >= 840.0
        && size.height >= 390.0
        && !markers.is_empty()
    {
        let visible = chat_panel::chat_panel_virtual_window(app).visible_start_idx;
        let current = markers.partition_point(|m| m.message_idx <= visible).saturating_sub(1);
        panes = panes.push(playlist(
            markers,
            current,
            size.height,
            finish,
            app.general_settings.desktop_locale,
        ));
    }
    let mut chat = column![].spacing(3).width(Length::Fill).height(Length::Fill);
    if size.height >= 360.0 && size.width >= 340.0 {
        let lifecycle = pane.runtime.map(|r| &r.request_lifecycle);
        let count = lifecycle.map_or(0, |r| r.queue.len());
        let lamp = if lifecycle.is_some_and(|r| r.is_requesting) {
            Color::from_rgb8(0, 201, 114)
        } else {
            finish.edge
        };
        let strip = row![
            container(Space::new().width(8).height(8)).style(move |_| container::Style {
                background: Some(lamp.into()),
                border: iced::border::rounded(4),
                ..Default::default()
            }),
            text(lyrics).size(13),
            Space::new().width(Length::Fill),
            text(format!("{queue}  {count:02}")).size(12)
        ]
        .spacing(8)
        .align_y(iced::Center);
        chat = chat.push(container(strip).padding([5, 10]).style(move |_| finish.bevel()));
    }
    if started {
        chat = chat.push(
            container(chat_panel::header::chat_header_view(app))
                .width(Length::Fill)
                .padding([2, 6])
                .style(move |_| finish.inset()),
        );
    }
    let transcript = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([3, 7])
        .style(move |_| finish.inset());
    let input = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    let dock = container(input).width(Length::Fill).padding(5).style(move |_| finish.bevel());
    container(panes.push(chat.push(transcript).push(dock)))
        .padding(4)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| finish.bevel())
        .into()
}
