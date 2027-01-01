use super::{TAB_MAX_WIDTH, tab_width, visible_tab_widths};

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn home_search_floats_over_the_page_and_captures_clicks() {
    use super::super::{Event, message, update};
    use crate::app::{App, Message, Screen, message::ViewMessage, views};
    use iced::advanced::{clipboard, layout, renderer::Headless, widget::Tree};
    use iced::widget::{button, column};
    use iced::{Font, Length, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut app = App::new().0;
    app.navigation_tabs.screen = Screen::Home;
    let bounds = |app: &App, renderer: &Renderer| {
        let mut home = views::home::view(app);
        let mut tree = Tree::new(&home);
        let limits = layout::Limits::new(Size::ZERO, Size::new(1100.0, 720.0));
        let node = home.as_widget_mut().layout(&mut tree, renderer, &limits);
        let sections = node.children()[0].children();
        (sections[0].bounds(), sections[1].bounds())
    };
    let initial = bounds(&app, &renderer);
    let click = |app: &App, renderer: &mut Renderer, x, y| {
        let behind = button("Behind")
            .width(Length::Fill)
            .height(Length::Fill)
            .on_press(message(Event::NewMain));
        let mut ui = UserInterface::build(
            column![super::home_search(app), behind],
            Size::new(800.0, 600.0),
            Default::default(),
            renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            &[
                iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(Point::new(x, y)),
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert_eq!(messages.len(), 1);
        let Message::View(view) = messages.pop().unwrap() else {
            panic!("expected a launcher action")
        };
        let ViewMessage::ResourceTab(event) = *view else {
            panic!("expected a launcher action")
        };
        event
    };
    let open = click(&app, &mut renderer, 12.0, 11.0);
    let _ = update(&mut app, open);
    let id = app.main_tabs.home_search.as_ref().unwrap().id;
    assert_eq!(bounds(&app, &renderer), initial);
    assert!(
        matches!(click(&app, &mut renderer, 80.0, 125.0), Event::OpenChat(owner) if owner == id)
    );
    let _ = update(&mut app, Event::AddressChanged(id, "用量".into()));
    assert_eq!(bounds(&app, &renderer), initial);
    assert!(
        matches!(click(&app, &mut renderer, 80.0, 125.0), Event::OpenUsage(owner) if owner == id)
    );
    let clear = click(&app, &mut renderer, 497.0, 60.0);
    assert!(
        matches!(&clear, Event::AddressChanged(owner, value) if *owner == id && value.is_empty())
    );
    let _ = update(&mut app, clear);
    assert_eq!(bounds(&app, &renderer), initial);
    assert!(matches!(click(&app, &mut renderer, 80.0, 125.0), Event::OpenChat(_)));
    assert!(matches!(click(&app, &mut renderer, 720.0, 100.0), Event::HomeSearch(false)));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn project_card_routes_left_and_right_clicks_and_blocks_clicks_behind_the_menu() {
    use super::super::{Event, active_promoted, update};
    use crate::app::message::ViewMessage;
    use crate::app::{App, Message};
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Font, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut app = App::new().0;
    app.workspace_state.recent_projects.clear();
    let _ = update(&mut app, Event::NewMain);
    let id = active_promoted(&app).unwrap();
    let mut click = |app: &App, button, point| {
        let mut ui = UserInterface::build(
            super::new_tab(app, id, "项目管理"),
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
    assert!(matches!(left.as_slice(), [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::ResourceTab(
        Event::ShowProjects(owner)
    ) if *owner == id)));
    app.workspace_state.recent_projects.push("/repo".to_owned());
    let left = click(&app, mouse::Button::Left, point);
    assert!(matches!(left.as_slice(), [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::ResourceTab(
        Event::ShowProjects(owner)
    ) if *owner == id)));
    let _ = update(&mut app, Event::ShowProjects(id));
    let outside = click(&app, mouse::Button::Left, Point::new(75.0, 32.0));
    assert!(matches!(
        outside.as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::ResourceTab(Event::DismissMenu))));
    let _ = update(&mut app, Event::DismissMenu);
    let right = click(&app, mouse::Button::Right, point);
    assert!(matches!(right.as_slice(), [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::ResourceTab(
        Event::AppMenu(owner, 0, anchor)
    ) if *owner == id && *anchor == point)));
    let _ = update(&mut app, Event::AppMenu(id, 0, point));
    let outside = click(&app, mouse::Button::Left, Point::new(60.0, 88.0));
    assert!(matches!(
        outside.as_slice(),
        [Message::View(__inner)]
     if matches!(__inner.as_ref(), ViewMessage::ResourceTab(Event::DismissMenu))));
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

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn open_overflow_hides_trigger_tooltip_and_closes_only_the_hidden_tab() {
    use super::super::{Event, Kind, insert, tests::project, update};
    use crate::app::{Message, message::ViewMessage};
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Color, Font, Pixels, Point, Renderer, Size, Theme, mouse};
    use iced_runtime::UserInterface;

    let mut app = project();
    let hidden = insert(&mut app, Kind::File("hidden-document.rs".into()));
    let selected = insert(&mut app, Kind::File("selected-document.rs".into()));
    let _ = update(&mut app, Event::More);
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut ui = UserInterface::build(
        super::strip(&app, Some(selected)).0,
        Size::new(260.0, 160.0),
        Default::default(),
        &mut renderer,
    );
    let mut messages = Vec::new();
    let mut draw = |cursor| {
        ui.update(
            &[iced::Event::Window(
                iced::window::Event::RedrawRequested(iced::time::Instant::now()),
            )],
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        ui.draw(&mut renderer, &Theme::Dark, &Default::default(), cursor);
        renderer.screenshot(Size::new(260, 160), 1.0, Color::TRANSPARENT)
    };
    let idle = draw(mouse::Cursor::Unavailable);
    for x in [36.0, 102.0, 134.0, 166.0] {
        let hovered = draw(mouse::Cursor::Available(Point::new(x, 14.0)));
        assert!(idle[32 * 260 * 4..] == hovered[32 * 260 * 4..]);
    }
    ui.update(
        &[
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(Point::new(241.0, 49.0)),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::ResourceTab(
        Event::Close(id)
    ) if *id == hidden)));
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

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn tab_keys_split_the_focused_pane_and_close_only_the_selected_child() {
    use super::super::{Event as Action, main_tab_view, update};
    use crate::app::state::LayoutPreference;
    use crate::app::App;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::keyboard::{Key, Location, Modifiers, key};
    use iced::{Font, Pixels, Renderer, Size, mouse};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.), Some("tiny-skia")).await.unwrap();
    let mut press = |app: &mut App, letter: &str, modifiers, repeat| {
        let content = main_tab_view(app);
        let mut ui =
            UserInterface::build(content, Size::new(1000., 600.), Cache::new(), &mut renderer);
        let event = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: Key::Character(letter.into()),
            modified_key: Key::Character(letter.into()),
            physical_key: key::Physical::Code(if letter.eq_ignore_ascii_case("d") {
                key::Code::KeyD
            } else {
                key::Code::KeyW
            }),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat,
        });
        let mut messages = Vec::new();
        let (_, statuses) = ui.update(
            std::slice::from_ref(&event),
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        drop(ui);
        assert_eq!(statuses, [iced::event::Status::Captured]);
        assert!(desktop_navigation::global_events::map_global_event(
            event, statuses[0], iced::window::Id::unique(),
        ).is_none());
        assert_eq!(messages.len(), usize::from(!repeat));
        for message in messages {
            let _ = app.update(message);
        }
    };

    let mut app = App::new().0;
    app.mobile_layout.select(LayoutPreference::Desktop);
    let _ = update(&mut app, Action::NewMain);
    let selected = |app: &App| app.navigation_tabs.active_tab_id.clone().unwrap();
    let left = selected(&app);
    press(&mut app, "d", Modifiers::COMMAND, false);
    let upper = selected(&app);
    press(&mut app, "D", Modifiers::COMMAND | Modifiers::SHIFT, false);
    let lower = selected(&app);
    let group = app.navigation_tabs.active_group().unwrap();
    let regions = group.panes.grid.layout().pane_regions(0., 0., Size::new(1000., 600.));
    let bounds = |id: &str| regions[&group.panes.owner(group.key(id).unwrap()).unwrap()];
    assert_eq!(bounds(&left).height, 600.);
    assert_eq!(bounds(&upper).x, 500.);
    assert_eq!(bounds(&lower).y, 300.);

    let _ = update(&mut app, Action::NewSubtab(lower.clone()));
    let extra = selected(&app);
    press(&mut app, "w", Modifiers::COMMAND, false);
    press(&mut app, "w", Modifiers::COMMAND, true);
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.focused(), lower);
    assert_eq!(group.panes.grid.len(), 3);
    assert!(group.key(&extra).is_none());
    assert!(group.key(&upper).is_some() && group.key(&left).is_some());

    // The first child also supplies the group header. Closing it must promote a sibling.
    let _ = app.update(crate::app::Message::View(Box::new(
        crate::app::message::ViewMessage::TabSelected(left.clone()),
    )));
    press(&mut app, "W", Modifiers::COMMAND, false);
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 2);
    assert!(group.key(&left).is_none());
    assert!(group.key(&upper).is_some() && group.key(&lower).is_some());
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn pane_context_menu_follows_the_pointer_without_switching_tabs() {
    use super::super::PaneMenu::{Blank, Title};
    use super::super::{Event as Action, active_launcher, main_tab_view, tests::project, update};
    use crate::app::App;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::mouse::{Button, Cursor, Event};
    use iced::widget::pane_grid::Direction;
    use iced::{Font, Pixels, Point, Renderer, Size};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut click = |app: &mut App, button, point| {
        let content = main_tab_view(app);
        let mut ui =
            UserInterface::build(content, Size::new(1000., 600.), Cache::new(), &mut renderer);
        let mut messages = Vec::new();
        let _ = ui.update(
            &[
                iced::Event::Mouse(Event::ButtonPressed(button)),
                iced::Event::Mouse(Event::ButtonReleased(button)),
            ],
            Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        drop(ui);
        for message in messages {
            let _ = app.update(message);
        }
    };
    let mut chat = project();
    let _ = chat.navigation_tabs.begin_project("/workspace/one");
    let owner = chat.navigation_tabs.active_tab_id.clone().unwrap();
    let corner = Point::new(2., 2.);
    click(&mut chat, Button::Right, corner);
    assert_eq!(chat.main_tabs.pane_menu, Some((owner, Blank(corner))));

    let mut agents = App::new().0;
    let _ = update(&mut agents, Action::NewMain);
    let id = active_launcher(&agents).unwrap();
    let _ = update(&mut agents, Action::OpenPage(id, gateway_desktop_settings::ResourcePage::Agents));
    assert!(active_launcher(&agents).is_none());
    let owner = agents.navigation_tabs.active_tab_id.clone().unwrap();
    click(&mut agents, Button::Right, corner);
    assert_eq!(agents.main_tabs.pane_menu, Some((owner.clone(), Blank(corner))));
    click(&mut agents, Button::Left, Point::new(corner.x + 60., corner.y + 145.));
    let group = agents.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 2);
    assert!(group.key(&owner).is_some());

    let mut app = App::new().0;
    let _ = update(&mut app, Action::NewMain);
    let first = app.navigation_tabs.active_tab_id.clone().unwrap();
    let body = Point::new(8., 64.);
    click(&mut app, Button::Right, body);
    assert_eq!(app.main_tabs.pane_menu, Some((first.clone(), Blank(body))));
    let _ = update(&mut app, Action::NewSubtab(first.clone()));
    let left = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Action::SplitMain(left.clone(), Direction::Right));
    let right = app.navigation_tabs.active_tab_id.clone().unwrap();
    for (target, owner) in [
        (Title(Point::new(32., 15.)), &first),
        (Title(Point::new(532., 15.)), &right),
        (Blank(Point::new(315., 15.)), &left),
        (Blank(Point::new(990., 550.)), &right),
        (Blank(body), &left),
    ] {
        let (Title(point) | Blank(point)) = target else { unreachable!() };
        click(&mut app, Button::Right, point);
        assert_eq!(app.main_tabs.pane_menu, Some((owner.clone(), target)));
        assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&right));
    }
    // Dismissing the menu over a different pane must not click through to its tab.
    click(&mut app, Button::Left, Point::new(32., 15.));
    assert!(app.main_tabs.pane_menu.is_none());
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&right));

    // The first row on a title renames that tab, even in an unfocused pane.
    click(&mut app, Button::Right, Point::new(32., 15.));
    click(&mut app, Button::Left, Point::new(66., 37.));
    assert!(app.main_tabs.pane_menu.is_none());
    assert!(app.main_tabs.rename.is_some());
    use crate::app::main_tabs::Rename;
    let _ = app.rename_main_tab(Rename::Changed("自定义标题".into()));
    let _ = app.rename_main_tab(Rename::Save);
    assert_eq!(app.main_tabs.aliases[&first], "自定义标题");
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&right));

    click(&mut app, Button::Right, body);
    // Fourth direction in the menu, below the new-tab row and separator.
    click(&mut app, Button::Left, Point::new(body.x + 60., body.y + 145.));
    assert!(app.main_tabs.pane_menu.is_none());
    let group = app.navigation_tabs.active_group().unwrap();
    let regions = group.panes.grid.layout().pane_regions(0., 0., Size::new(1000., 600.));
    let bounds = |id: &str| regions[&group.panes.owner(group.key(id).unwrap()).unwrap()];
    assert_eq!(bounds(&right).height, 600.);
    assert_eq!(bounds(&left).height, 300.);
    assert_eq!(bounds(group.focused()).y, 300.);

    click(&mut app, Button::Right, Point::new(8., 350.));
    click(&mut app, Button::Left, Point::new(68., 350. + 183.));
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.len(), 2);
    assert!(group.key(&left).is_some() && group.key(&right).is_some());

    // Close the entire background pane, including its inactive subtab.
    let _ = app.update(crate::app::Message::View(Box::new(
        crate::app::message::ViewMessage::TabSelected(right.clone()),
    )));
    click(&mut app, Button::Right, body);
    click(&mut app, Button::Left, Point::new(body.x + 60., body.y + 212.));
    assert!(app.navigation_tabs.tab_groups.is_empty());
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&right));
    assert!(!app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == first || tab.id == left));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn grouped_tab_headers_handle_blank_double_click_maximize_and_drag() {
    use super::super::{Event as Action, active_promoted, update};
    use crate::app::App;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::mouse::{Button, Cursor, Event};
    use iced::widget::pane_grid::Direction;
    use iced::{Font, Pixels, Point, Renderer, Size};
    use iced_runtime::user_interface::{Cache, UserInterface};

    let mut app = App::new().0;
    let _ = update(&mut app, Action::NewMain);
    let first = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Action::SplitMain(first.clone(), Direction::Right));
    let second = app.navigation_tabs.active_tab_id.clone().unwrap();
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut cache = Cache::new();
    let mut send = |app: &mut App, event, point| {
        let group = app.navigation_tabs.active_group().unwrap();
        let mut ui = UserInterface::build(
            super::group_view(app, group),
            Size::new(1000.0, 600.0),
            std::mem::take(&mut cache),
            &mut renderer,
        );
        let mut messages = Vec::new();
        let _ = ui.update(
            &[iced::Event::Mouse(event)],
            Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        cache = ui.into_cache();
        for message in messages {
            let _ = app.update(message);
        }
    };
    let press = Event::ButtonPressed(Button::Left);
    let release = Event::ButtonReleased(Button::Left);
    let left = Point::new(34.0, 15.0);
    let right = Point::new(534.0, 15.0);
    let blank = Point::new(315.0, 15.0);
    for (point, maximized) in [(blank, false), (left, true), (left, false)] {
        for _ in 0..2 {
            send(&mut app, press.clone(), point);
            send(&mut app, release.clone(), point);
        }
        let group = app.navigation_tabs.active_group().unwrap();
        assert_eq!(group.panes.tabs_containing(group.key(&first).unwrap()).len(), 2);
        assert!(group.key(&second).is_some());
        assert_eq!(group.panes.grid.maximized().is_some(), maximized);
        if point == blank {
            assert!(active_promoted(&app).is_some());
            assert_eq!(group.panes.grid.maximized(), None);
        } else if group.panes.grid.maximized().is_some() {
            assert_eq!(group.visible_tabs().collect::<Vec<_>>(), [first.as_str()]);
        }
    }
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.panes.grid.maximized(), None);
    let old_pane = group.panes.owner(group.key(&first).unwrap()).unwrap();
    send(&mut app, press, left);
    send(&mut app, Event::CursorMoved { position: right }, right);
    send(&mut app, release, right);
    let group = app.navigation_tabs.active_group().unwrap();
    assert_eq!(group.selected(old_pane), Some(second.as_str()));
    assert_eq!(group.focused(), first);
    assert_eq!(group.panes.grid.len(), 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn inactive_terminal_header_owns_its_right_click_before_the_pane_fallback() {
    use super::super::{Event, PaneMenu};
    use crate::app::message::{TerminalMessage, ViewMessage};
    use crate::app::{App, Message};
    use desktop_terminal::message::Message as Panel;
    use desktop_ui_controls::system_settings_common::inactive_pane;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::{Font, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let app = App::new().0;
    let instance = iced::widget::Id::unique();
    let header = desktop_terminal::terminal_panel::pane_header(
        &instance,
        [(7, "terminal".to_owned(), || None)],
        Some(7),
        true,
        false,
        None,
        None,
        app.general_settings.desktop_locale,
        iced::widget::row![],
        None,
        |message| match message {
            Panel::Terminal(event) => Message::TerminalGroup(3, Box::new(Message::Terminal(Box::new(event)))),
            _ => Message::None,
        },
    );
    let body = inactive_pane(header, None);
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let mut ui = UserInterface::build(
        super::single_tab_view(&app, "owner", body),
        Size::new(500., 200.),
        Default::default(),
        &mut renderer,
    );
    let mut click = |x| {
        let mut messages = Vec::new();
        ui.update(
            &[iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))],
            mouse::Cursor::Available(Point::new(x, 15.)),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    };
    assert!(matches!(click(30.).as_slice(), [Message::TerminalGroup(3, message)]
        if matches!(message.as_ref(), Message::Terminal(__inner) if matches!(__inner.as_ref(), TerminalMessage::TabContextOpen(7, ..)))));
    assert!(matches!(click(350.).as_slice(), [Message::View(__inner)] if matches!(__inner.as_ref(), ViewMessage::ResourceTab(
        Event::PaneMenu(Some((id, PaneMenu::Blank(_))))
    ) if id == "owner")));
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test]
async fn right_click_switches_between_an_inactive_card_menu_and_the_blank_pane_menu() {
    use super::super::{Event, Menu, PaneMenu, active_launcher, main_tab_view, update};
    use crate::app::App;
    use iced::advanced::{clipboard, renderer::Headless};
    use iced::widget::pane_grid::Direction;
    use iced::{Font, Pixels, Point, Renderer, Size, mouse};
    use iced_runtime::UserInterface;

    let mut app = App::new().0;
    let _ = update(&mut app, Event::NewMain);
    let first = active_launcher(&app).unwrap();
    let owner = app.navigation_tabs.active_tab_id.clone().unwrap();
    let _ = update(&mut app, Event::AddressChanged(first, "项目管理".into()));
    let _ = update(&mut app, Event::SplitMain(owner.clone(), Direction::Right));
    let other = app.navigation_tabs.active_tab_id.clone().unwrap();
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.), Some("tiny-skia")).await.unwrap();
    let mut click = |app: &mut App, point| {
        let mut ui = UserInterface::build(
            main_tab_view(app),
            Size::new(1069., 514.),
            Default::default(),
            &mut renderer,
        );
        let mut messages = Vec::new();
        ui.update(
            &[iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))],
            mouse::Cursor::Available(point),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        drop(ui);
        for message in messages {
            let _ = app.update(message);
        }
    };
    let card = Point::new(90., 130.);
    let blank = Point::new(1030., 480.);
    click(&mut app, card);
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&owner));
    assert!(matches!(app.resource_tabs.menu, Some(Menu::App(id, _, _)) if id == first));
    assert!(app.main_tabs.pane_menu.is_none());
    click(&mut app, blank);
    assert!(app.resource_tabs.menu.is_none());
    assert_eq!(app.main_tabs.pane_menu, Some((other, PaneMenu::Blank(blank))));
    assert_eq!(app.navigation_tabs.active_tab_id.as_ref(), Some(&owner));
    click(&mut app, card);
    assert!(app.main_tabs.pane_menu.is_none());
    assert!(matches!(app.resource_tabs.menu, Some(Menu::App(id, _, _)) if id == first));
}
