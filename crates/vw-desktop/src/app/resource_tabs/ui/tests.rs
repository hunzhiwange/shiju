use super::{TAB_MAX_WIDTH, tab_width, visible_tab_widths};

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn project_card_routes_left_and_right_clicks_and_blocks_clicks_behind_the_menu() {
    use super::super::{Event, active_promoted, update};
    use crate::app::message::ViewMessage;
    use crate::app::{App, Message};
    use desktop_apps_ui::apps_tiles::Event as Action;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Font, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut app = App::new().0;
    app.workspace_state.recent_projects = vec!["/repo".to_owned()];
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let mut click = |app: &App, button, point| {
        let mut ui = UserInterface::build(
            super::main_launcher(app, id, "项目管理"),
            Size::new(534.0, 480.0),
            Cache::new(),
            &mut renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            &[
                iced::Event::Mouse(mouse::Event::ButtonPressed(button)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(button)),
            ],
            mouse::Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    };
    let point = Point::new(90.0, 96.0);
    let left = click(&app, mouse::Button::Left, point);
    assert!(matches!(left.as_slice(), [Message::View(ViewMessage::ResourceTab(
        Event::Launch(owner, Action::OpenMostRecent)
    ))] if *owner == id));
    let right = click(&app, mouse::Button::Right, point);
    assert!(matches!(right.as_slice(), [Message::View(ViewMessage::ResourceTab(
        Event::AppMenu(owner, 0, anchor)
    ))] if *owner == id && *anchor == point));
    let _ = update(&mut app, Event::AppMenu(id, 0, point));
    let outside = click(&app, mouse::Button::Left, Point::new(60.0, 88.0));
    assert!(matches!(
        outside.as_slice(),
        [Message::View(ViewMessage::ResourceTab(Event::DismissMenu))]
    ));
}

#[test]
fn resource_tabs_fit_short_titles_and_cap_long_titles() {
    let short = tab_width("终端");
    assert_eq!(short, tab_width("用量"));
    assert!(short < TAB_MAX_WIDTH);
    assert_eq!(tab_width("这是一个很长的网页标题"), TAB_MAX_WIDTH);

    let widths = [short, short];
    assert_eq!(visible_tab_widths(&widths, None, 206.0, true, false), [Some(short); 2]);
}

#[test]
fn resource_tab_overflow_reserves_space_for_the_selected_tab() {
    let short = tab_width("用量");
    let widths = [short, short, TAB_MAX_WIDTH];
    assert_eq!(
        visible_tab_widths(&widths, Some(2), 270.0, true, false),
        [Some(short), None, Some(TAB_MAX_WIDTH)],
    );
    assert_eq!(visible_tab_widths(&widths, Some(2), 156.0, true, false), [None, None, Some(92.0)],);
}
