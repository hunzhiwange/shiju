use super::{Action, Entry, Status, roster};
use config_ui::DesktopLocale;
use desktop_i18n::I18n;
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Event, Font, Pixels, Point, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Navigate(Action),
    Stop,
}

#[tokio::test]
async fn workflow_roster_row_dispatches_open_and_stop_separately() {
    let entry = Entry {
        session_id: "child".into(),
        agent: "reviewer".into(),
        title: "检查中文状态".into(),
        task: "工作流执行".into(),
        status: Status::Running,
        elapsed: Some(4),
        finished_ms: None,
        updated_ms: 0,
    };
    let i18n = I18n::new(DesktopLocale::SimplifiedChinese);
    let mut renderer =
        iced::Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let viewport = Size::new(340.0, 140.0);

    for theme in [Theme::Light, Theme::Dark] {
        let mut ui = UserInterface::build(
            roster(
                i18n,
                vec![entry.clone()],
                0,
                |_| (0, 0),
                |_| Some(Message::Stop),
                Message::Navigate,
            ),
            viewport,
            Cache::new(),
            &mut renderer,
        );
        ui.draw(&mut renderer, &theme, &Default::default(), mouse::Cursor::Unavailable);
        let mut click = |position| {
            let mut messages = Vec::new();
            ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
                mouse::Cursor::Available(position),
                &mut renderer,
                &mut clipboard::Null,
                &mut messages,
            );
            messages
        };
        assert_eq!(
            click(Point::new(50.0, 55.0)),
            [Message::Navigate(Action::Open("child".into()))]
        );
        assert_eq!(click(Point::new(310.0, 55.0)), [Message::Stop]);
    }
}
