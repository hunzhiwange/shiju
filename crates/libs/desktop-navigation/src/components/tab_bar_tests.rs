use super::strip::visible_tab_count;
use super::*;

use crate::components::top_bar::types::AppTab;
use iced::advanced::clipboard;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, layout};
use iced::{Background, Color, Event, Font, Length, Pixels, Rectangle, Size, Theme, mouse, touch};
use iced_runtime::user_interface::{Cache, UserInterface};

fn test_app() -> State<'static> {
    static TABS: std::sync::OnceLock<Vec<AppTab>> = std::sync::OnceLock::new();
    static ACTIVE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    static ALIASES: std::sync::OnceLock<std::collections::HashMap<String, String>> =
        std::sync::OnceLock::new();
    State {
        open_tabs: TABS.get_or_init(|| vec![tab("home", "首页", Screen::Home)]),
        tab_groups: &[],
        aliases: ALIASES.get_or_init(Default::default),
        tab_icons: &[],
        active_tab_id: ACTIVE.get_or_init(|| Some("home".to_string())),
        hovered_tab_id: &None,
        screen: Screen::Home,
        desktop_locale: config_ui::DesktopLocale::SimplifiedChinese,
        projects_open: false,
        overflow_open: false,
        context_menu: None,
        can_duplicate: false,
    }
}

fn element_tree(element: Element<'_, Message>) -> Tree {
    Tree::new(element.as_widget())
}

fn tab(id: &str, title: &str, screen: Screen) -> AppTab {
    AppTab { id: id.to_string(), title: title.to_string(), screen, project_path: None }
}

fn background_color(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        other => panic!("expected color background, got {other:?}"),
    }
}

fn max_child_count(tree: &Tree) -> usize {
    tree.children.iter().map(max_child_count).fold(tree.children.len(), usize::max)
}

#[test]
fn view_uses_public_height_and_full_width() {
    let app = test_app();
    let element = view(&app);

    assert_eq!(element.as_widget().size().width, Length::Fill);
    assert_eq!(element.as_widget().size().height, Length::Fixed(TAB_BAR_HEIGHT));
}

fn row_bounds(app: &State<'_>, renderer: &Renderer, width: f32) -> Vec<Rectangle> {
    let mut bar = view(app);
    let mut tree = Tree::new(bar.as_widget());
    let limits = layout::Limits::new(Size::ZERO, Size::new(width, TAB_BAR_HEIGHT));
    let node = bar.as_widget_mut().layout(&mut tree, renderer, &limits);
    let outer = Layout::new(&node).children().next().unwrap();
    let strip_container =
        if tab_bar_shows_bottom_hairline(app.screen) { outer.children().next().unwrap() } else { outer };
    strip_container.children().next().unwrap().children().map(|item| item.bounds()).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn view_filters_internal_tabs_and_keeps_add_button_when_projects_is_open() {
    let renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    assert_eq!(row_bounds(&test_app(), &renderer, 640.0).len(), 2);
    let mut tabs = vec![
        tab("home", "Home", Screen::Home),
        tab("find:internal", "Find", Screen::Home),
        tab("project", "Project", Screen::Project),
    ];
    let app = State { open_tabs: &tabs, ..test_app() };
    assert_eq!(row_bounds(&app, &renderer, 640.0).len(), 3);

    tabs.retain(|tab| tab.id != "project");
    tabs.push(tab("projects", "Projects", Screen::Projects));
    let app = State { open_tabs: &tabs, ..test_app() };
    assert_eq!(row_bounds(&app, &renderer, 640.0).len(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn project_paths_share_one_tab_with_a_switcher_beside_project_management() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let project = |path: &str| AppTab {
        project_path: Some(path.to_owned()),
        ..tab(&format!("project_{path}"), path, Screen::Project)
    };
    let tabs = [
        tab("home", "Home", Screen::Home),
        project("/a"),
        tab("projects", "Projects", Screen::Projects),
        project("/b"),
    ];
    let active = Some("project_/b".to_owned());
    let app = State { open_tabs: &tabs, active_tab_id: &active, ..test_app() };
    let bounds = Size::new(640.0, 400.0);
    let items = row_bounds(&app, &renderer, bounds.width);
    assert_eq!(items.len(), 4);
    let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    ui.update(
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(Point::new(
            items[1].x + items[1].width - 40.0,
            items[1].center_y(),
        )),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(
        messages.as_slice(),
        [Message::ToggleMenu(Some(super::super::top_bar::Menu::ProjectTabs))]
    ));
}

#[test]
fn overflow_uses_the_longest_fitting_prefix_and_reserves_controls() {
    let tabs = [56.0, 160.0, 60.0];
    assert_eq!(visible_tab_count(tabs, 313.0), 3);
    assert_eq!(visible_tab_count(tabs, 312.0), 2);
    assert_eq!(visible_tab_count(tabs, 283.0), 2);
    assert_eq!(visible_tab_count(tabs, 282.0), 1);
    assert_eq!(visible_tab_count(tabs, 119.0), 0);
    assert_eq!(visible_tab_count(tabs, 120.0), 1);
    assert_eq!(visible_tab_count(tabs, 20.0), 0);
    assert_eq!(visible_tab_count([], 20.0), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn overflow_keeps_the_last_selected_tab_clickable_beside_home() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("a", "New tab", Screen::Project),
        tab("b", "New tab", Screen::Project),
        tab("c", "New tab", Screen::Project),
    ];
    let active = Some("c".to_owned());
    let app = State { open_tabs: &tabs, active_tab_id: &active, ..test_app() };
    let wide = row_bounds(&app, &renderer, 800.0);
    let width = wide[0].width + wide[3].width + 8.0 + 9.0 + 28.0 + 30.0;
    let narrow = row_bounds(&app, &renderer, width);
    assert_eq!(narrow.len(), 4);
    let mut ui =
        UserInterface::build(view(&app), Size::new(width, 400.0), Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    ui.update(
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(narrow[1].center()),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::TabSelected(id)] if id == "c"));
}

#[tokio::test(flavor = "multi_thread")]
async fn overflow_opens_at_the_end_and_selects_or_closes_hidden_tabs() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("find:internal", "Internal", Screen::Home),
        tab("project-a", "Project A", Screen::Project),
        tab("project-b", "Project B", Screen::Project),
    ];
    let active = Some("project-b".to_string());
    let app = State { open_tabs: &tabs, active_tab_id: &active, ..test_app() };
    let bounds = Size::new(170.0, 400.0);
    let narrow = row_bounds(&app, &renderer, bounds.width);
    assert_eq!(narrow.len(), 3);
    assert_eq!(narrow[1].width, 28.0);
    assert_eq!(narrow[2].size(), narrow[1].size());
    assert!(narrow[2].x > narrow[1].x + narrow[1].width);
    assert!(narrow[2].x + narrow[2].width <= bounds.width);
    assert_eq!(row_bounds(&app, &renderer, 640.0).len(), 4);

    let click = |app: State<'_>, renderer: &mut Renderer, point| {
        let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), renderer);
        let mut messages = Vec::new();
        ui.update(
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(point),
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    };
    let messages = click(app, &mut renderer, narrow[1].center());
    assert!(matches!(messages.as_slice(), [Message::NewTab]));
    let messages = click(app, &mut renderer, narrow[2].center());
    assert!(matches!(
        messages.as_slice(),
        [Message::ToggleMenu(Some(super::super::top_bar::Menu::TabOverflow))]
    ));

    let open = State { overflow_open: true, ..app };
    let messages = click(open, &mut renderer, Point::new(50.0, 52.0));
    assert!(matches!(messages.as_slice(), [Message::MenuAction(action)]
        if matches!(action.as_ref(), Message::TabSelected(id) if id == "project-a")));
    let messages = click(open, &mut renderer, Point::new(149.0, 80.0));
    assert!(matches!(messages.as_slice(), [Message::MenuAction(action)]
        if matches!(action.as_ref(), Message::TabClosed(id) if id == "project-b")));

    let mut ui = UserInterface::build(view(&open), bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    let point = Point::new(50.0, 80.0);
    ui.update(
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))],
        mouse::Cursor::Available(point),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::TabContextMenu(Some((id, position)))]
        if id == "project-b" && *position == point));
}

#[tokio::test(flavor = "multi_thread")]
async fn right_click_targets_an_inactive_tab_and_menu_captures_outside_click() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [tab("home", "Home", Screen::Home), tab("project", "Project", Screen::Project)];
    let app = State { open_tabs: &tabs, ..test_app() };
    let bounds = Size::new(640.0, 400.0);
    let row = row_bounds(&app, &renderer, bounds.width);
    let position = row[1].center();
    let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    ui.update(
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))],
        mouse::Cursor::Available(position),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::TabContextMenu(Some((id, point)))]
        if id == "project" && *point == position));

    let menu = ("project".to_owned(), position);
    let open = State { context_menu: Some(&menu), ..app };
    let mut ui = UserInterface::build(view(&open), bounds, Cache::new(), &mut renderer);
    messages.clear();
    let (_, statuses) = ui.update(
        &[Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))],
        mouse::Cursor::Available(row[0].center()),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(statuses, [iced::event::Status::Captured]);
    assert!(matches!(messages.as_slice(), [Message::TabContextMenu(None)]));
}

#[tokio::test(flavor = "multi_thread")]
async fn single_click_after_add_button_opens_one_tab() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let app = test_app();
    let bounds = Size::new(640.0, 400.0);
    let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    let (_, statuses) = ui.update(
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(Point::new(600.0, TAB_BAR_HEIGHT / 2.0)),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert_eq!(statuses[0], iced::event::Status::Captured);
    assert!(matches!(messages.as_slice(), [Message::NewTab]));
}

#[tokio::test(flavor = "multi_thread")]
async fn dragging_across_different_widths_moves_only_on_release_and_keeps_clicks() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("a", "A", Screen::Project),
        tab("find:1", "Hidden", Screen::Project),
        tab("b", "Another Project", Screen::Project),
        tab("c", "Third", Screen::Project),
    ];
    let app = State { open_tabs: &tabs, ..test_app() };
    let bounds = Size::new(640.0, 400.0);
    let row = row_bounds(&app, &renderer, bounds.width);
    let mut cache = Cache::new();
    let mut send = |event, point| {
        let mut ui =
            UserInterface::build(view(&app), bounds, std::mem::take(&mut cache), &mut renderer);
        let cursor = mouse::Cursor::Available(point);
        let mut messages = Vec::new();
        let _ = ui.update(&[event], cursor, &mut renderer, &mut clipboard::Null, &mut messages);
        for theme in [Theme::Light, Theme::Dark] {
            ui.draw(&mut renderer, &theme, &iced::advanced::renderer::Style::default(), cursor);
        }
        cache = ui.into_cache();
        messages.retain(|message| !matches!(message, Message::TabHovered(_)));
        messages
    };
    let press = || Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = || Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let motion = |position| Event::Mouse(mouse::Event::CursorMoved { position });
    let a = row[1].center();
    let c = row[3].center();
    for (from, to, source, target) in [(a, c, "a", "c"), (c, a, "c", "a")] {
        assert!(send(press(), from).is_empty());
        assert!(send(motion(to), to).is_empty());
        assert!(matches!(send(release(), to).as_slice(),
            [Message::MoveTab(id, dest)] if id == source && dest == target));
    }
    let near = Point::new(a.x + 2.0, a.y);
    assert!(send(press(), a).is_empty());
    assert!(send(motion(near), near).is_empty());
    assert!(matches!(send(release(), near).as_slice(), [Message::TabSelected(id)] if id == "a"));
    assert!(send(press(), a).is_empty());
    assert!(send(motion(c), c).is_empty());
    assert!(send(Event::Window(iced::window::Event::Unfocused), c).is_empty());
    assert!(send(release(), c).is_empty());
    let add = row[4].center();
    assert!(send(press(), a).is_empty());
    assert!(send(motion(add), add).is_empty());
    assert!(send(release(), add).is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn context_actions_use_the_clicked_tab_and_skip_home_and_hidden_entries() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("a", "First", Screen::Project),
        tab("find:1", "Hidden", Screen::Project),
        tab("b", "Second", Screen::Project),
    ];
    let mut panes = desktop_ui_controls::tab_panes::TabPanes::default();
    panes.add(panes.focused, 0);
    panes.add(panes.focused, 1);
    let slots = [Some("b".into()), Some("child".into())];
    let groups = [TabGroup::restored(panes, 0, &slots).unwrap()];
    let mut click = |id: &str, y, can_duplicate| {
        let menu = (id.to_owned(), Point::new(90.0, 40.0));
        let app = State {
            open_tabs: &tabs,
            tab_groups: &groups,
            can_duplicate,
            context_menu: Some(&menu),
            ..test_app()
        };
        let mut ui =
            UserInterface::build(view(&app), Size::new(640.0, 520.0), Cache::new(), &mut renderer);
        let mut messages = Vec::new();
        ui.update(
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(Point::new(130.0, y)),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        messages
    };
    assert!(matches!(click("a", 90.0, true).as_slice(), [Message::DuplicateTab(id)] if id == "a"));
    let mut click = |id: &str, y| click(id, y, false);
    assert!(matches!(click("b", 60.0).as_slice(), [Message::RenameTab(id)] if id == "b"));
    assert!(
        matches!(click("b", 90.0).as_slice(), [Message::MoveTab(id, to)] if id == "b" && to == "a")
    );
    assert!(
        matches!(click("a", 120.0).as_slice(), [Message::MoveTab(id, to)] if id == "a" && to == "b")
    );
    assert!(click("a", 90.0).is_empty());
    assert!(click("b", 120.0).is_empty());
    for (y, direction) in [
        (158.0, Direction::Left),
        (188.0, Direction::Right),
        (218.0, Direction::Up),
        (248.0, Direction::Down),
    ] {
        assert!(matches!(click("b", y).as_slice(),
            [Message::SplitTab(id, actual)] if id == "b" && *actual == direction));
    }
    assert!(matches!(click("b", 278.0).as_slice(), [Message::NewSubtab(id)] if id == "b"));
    assert!(matches!(click("b", 312.0).as_slice(), [Message::CloseSubtab(id)] if id == "child"));
    assert!(matches!(click("b", 342.0).as_slice(), [Message::TabClosed(id)] if id == "b"));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn tab_shortcut_hints_match_the_bound_commands() {
    use iced::keyboard::{Key, Modifiers};

    let cmd = Modifiers::COMMAND;
    for (letter, modifiers, mac, other) in [
        ("d", cmd, "⌘D", "Ctrl+D"),
        ("D", cmd | Modifiers::SHIFT, "⌘⇧D", "Ctrl+Shift+D"),
        ("w", cmd, "⌘W", "Ctrl+W"),
    ] {
        let action = TabShortcut::from_key(&Key::Character(letter.into()), modifiers).unwrap();
        assert_eq!(action.hint(), Some(if cfg!(target_os = "macos") { mac } else { other }));
    }
    assert_eq!(TabShortcut::Split(Direction::Left).hint(), None);
    assert_eq!(TabShortcut::Split(Direction::Up).hint(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn open_overflow_captures_an_outside_press_over_a_visible_tab() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("project", "Project", Screen::Project),
        tab("usage", "Usage", Screen::Usage),
    ];
    let app = State { open_tabs: &tabs, overflow_open: true, ..test_app() };
    let bounds = Size::new(170.0, 400.0);
    let home = row_bounds(&app, &renderer, bounds.width)[0].center();
    for event in [
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Touch(touch::Event::FingerPressed { id: touch::Finger(0), position: home }),
    ] {
        let cursor = if matches!(event, Event::Touch(_)) {
            mouse::Cursor::Unavailable
        } else {
            mouse::Cursor::Available(home)
        };
        let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
        let mut messages = Vec::new();
        let (_, statuses) =
            ui.update(&[event], cursor, &mut renderer, &mut clipboard::Null, &mut messages);
        assert_eq!(statuses, [iced::event::Status::Captured]);
        assert!(matches!(messages.as_slice(), [Message::ToggleMenu(None)]));
    }
}

#[test]
fn tab_button_close_layer_requires_hovered_non_home_tab() {
    let home =
        element_tree(tab_btn("home".to_string(), "Home".to_string(), None, None, true, true));
    let idle = element_tree(tab_btn(
        "project".to_string(),
        "Project".to_string(),
        None,
        None,
        false,
        false,
    ));
    let hovered = element_tree(tab_btn(
        "project".to_string(),
        "Project".to_string(),
        None,
        None,
        false,
        true,
    ));

    assert_eq!(max_child_count(&home), 1);
    assert_eq!(max_child_count(&idle), 1);
    assert_eq!(max_child_count(&hovered), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_left_between_tabs_keeps_the_close_button_available() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("project-a", "Project", Screen::Project),
        tab("project-b", "Project", Screen::Project),
    ];
    let app = State { open_tabs: &tabs, ..test_app() };
    let bounds = Size::new(640.0, 400.0);
    let row = row_bounds(&app, &renderer, bounds.width);
    let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
    let mut messages = Vec::new();
    for (index, expected_id) in [(2, "project-b"), (1, "project-a")] {
        let position = row[index].center();
        messages.clear();
        ui.update(
            &[Event::Mouse(mouse::Event::CursorMoved { position })],
            mouse::Cursor::Available(position),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(
            matches!(messages.as_slice(), [Message::TabHovered(Some(id))] if id == expected_id),
            "{messages:?}"
        );
    }

    let Some(Message::TabHovered(hovered)) = messages.pop() else {
        unreachable!();
    };
    let app = State { hovered_tab_id: &hovered, ..app };
    let mut ui = UserInterface::build(view(&app), bounds, ui.into_cache(), &mut renderer);
    let corner = Point::new(row[1].x + row[1].width - 11.0, row[1].y + 9.0);
    ui.update(
        &[
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ],
        mouse::Cursor::Available(corner),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::TabClosed(id)] if id == "project-a"));

    let remaining_tabs = [tabs[0].clone(), tabs[2].clone()];
    let app = State { open_tabs: &remaining_tabs, hovered_tab_id: &None, ..app };
    let mut ui = UserInterface::build(view(&app), bounds, ui.into_cache(), &mut renderer);
    messages.clear();
    ui.update(
        &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
        mouse::Cursor::Available(corner),
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    assert!(matches!(messages.as_slice(), [Message::TabHovered(Some(id))] if id == "project-b"));
}

#[test]
fn tab_button_keeps_shrink_width_and_full_height() {
    let element = tab_btn(
        "editor".to_string(),
        "文件编辑器".to_string(),
        Some(TabIcon::File(Icon::Rust)),
        None,
        false,
        false,
    );

    assert_eq!(element.as_widget().size().width, Length::Shrink);
    assert_eq!(element.as_widget().size().height, Length::Fill);
}

#[test]
fn display_tab_label_fits_seven_wide_characters_including_ellipsis() {
    assert_eq!(display_tab_label("一二三四五六七"), "一二三四五六七");
    assert_eq!(display_tab_label("一二三四五六七八"), "一二三四五六…");
    assert_eq!(display_tab_label("AB一二三四五六"), "AB一二三四五六");
    assert_eq!(display_tab_label("ABC一二三四五六"), "ABC一二三四五…");
    assert_eq!(display_tab_label("abcdefghijklmn"), "abcdefghijklmn");
}

#[test]
fn dark_theme_detection_matches_builtin_themes() {
    assert!(is_dark_theme(&Theme::Dark));
    assert!(!is_dark_theme(&Theme::Light));
}

#[tokio::test(flavor = "multi_thread")]
async fn overflow_button_only_paints_on_hover_even_when_active_tab_is_hidden() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let tabs = [tab("home", "Home", Screen::Home), tab("project", "Project A", Screen::Project)];
    let active = Some("project".to_owned());
    let app = State { open_tabs: &tabs, active_tab_id: &active, ..test_app() };
    let bounds = Size::new(120.0, 100.0);
    let controls = row_bounds(&app, &renderer, bounds.width);
    let trigger = controls.last().unwrap();
    for theme in [Theme::Dark, Theme::Light] {
        let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
        for hovered in [false, true, false] {
            let cursor = if hovered {
                mouse::Cursor::Available(trigger.center())
            } else {
                mouse::Cursor::Unavailable
            };
            ui.update(
                &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
                cursor,
                &mut renderer,
                &mut clipboard::Null,
                &mut Vec::new(),
            );
            ui.draw(&mut renderer, &theme, &Default::default(), cursor);
            let pixels = renderer.screenshot(Size::new(120, 100), 1.0, Color::TRANSPARENT);
            let x = trigger.x as usize + 4;
            let row = trigger.center_y() as usize * 120;
            let pixels = pixels.as_chunks::<4>().0;
            assert_eq!(pixels[row + x] != pixels[2 * 120 + x], hovered);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn add_tab_button_draws_both_strokes_in_both_themes() {
    let mut renderer =
        <Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let app = test_app();
    let size = Size::new(200, 80);
    let bounds = Size::new(size.width as f32, size.height as f32);
    let controls = row_bounds(&app, &renderer, bounds.width);
    let center = controls.last().unwrap().center();
    let (x, y) = (center.x as usize, center.y as usize);

    for theme in [Theme::Dark, Theme::Light] {
        let mut ui = UserInterface::build(view(&app), bounds, Cache::new(), &mut renderer);
        ui.draw(&mut renderer, &theme, &Default::default(), mouse::Cursor::Unavailable);
        let pixels = renderer.screenshot(size, 1.0, Color::TRANSPARENT);
        let pixels = pixels.as_chunks::<4>().0;
        let pixel = |x, y| pixels[y * size.width as usize + x];
        let foreground = pixel(x, y);
        assert_ne!(foreground, pixel(x + 2, y + 2));
        assert_ne!(foreground, pixel(x + 5, y));
        assert_ne!(foreground, pixel(x, y + 5));
        for (x, y) in [(x - 2, y), (x + 2, y), (x, y - 2), (x, y + 2)] {
            assert_eq!(pixel(x, y), foreground, "Missing stroke at ({x}, {y}) in {theme:?}");
        }
    }
}

#[test]
fn tab_bar_style_keeps_seamless_edges_and_bottom_hairline_only_without_workspace_panels() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Balanced, false, false);
    let light_tokens =
        resolve_glass_tokens(&Theme::Light, None, VisualQualityMode::Balanced, false, false);
    let dark = tab_bar_style(&Theme::Dark, Screen::Home);
    let light = tab_bar_style(&Theme::Light, Screen::Home);

    assert_eq!(background_color(dark.background), dark_tokens.topbar_bg);
    assert_eq!(dark.border.width, 0.0);
    assert_eq!(background_color(light.background), light_tokens.topbar_bg);
    assert_eq!(light.border.width, 0.0);

    let dark_hairline = tab_bar_bottom_hairline_style(&dark_tokens);
    let light_hairline = tab_bar_bottom_hairline_style(&light_tokens);
    assert_eq!(background_color(dark_hairline.background), dark_tokens.hairline);
    assert!((0.06..=0.09).contains(&background_color(dark_hairline.background).a));
    assert_eq!(background_color(light_hairline.background), light_tokens.hairline);
    assert!((0.06..=0.09).contains(&background_color(light_hairline.background).a));
    assert!(tab_bar_shows_bottom_hairline(Screen::Home));

    for theme in [Theme::Light, Theme::Dark] {
        for screen in [
            Screen::Project,
            Screen::Projects,
            #[cfg(not(target_arch = "wasm32"))]
            Screen::ShijuApps,
        ] {
            assert!(!tab_bar_shows_bottom_hairline(screen), "{screen:?}");
            assert_eq!(tab_bar_style(&theme, screen).border.width, 0.0, "{screen:?}");
        }
    }
}

#[test]
fn tab_label_style_covers_active_hovered_and_idle_theme_branches() {
    use desktop_ui_controls::glass::{VisualQualityMode, resolve_glass_tokens};

    let dark_tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Balanced, false, false);
    let light_tokens =
        resolve_glass_tokens(&Theme::Light, None, VisualQualityMode::Balanced, false, false);

    let dark_active = tab_label_style(&Theme::Dark, true, false);
    let dark_hovered = tab_label_style(&Theme::Dark, false, true);
    let light_idle = tab_label_style(&Theme::Light, false, false);

    assert!(matches!(dark_active.background, Some(Background::Gradient(_))));
    assert_eq!(dark_active.border.width, 1.0);
    assert!((0.06..=0.14).contains(&dark_active.border.color.a));
    assert_eq!(dark_active.border.radius.top_left, dark_active.border.radius.bottom_left);
    assert_eq!(dark_active.text_color, Some(dark_tokens.text_primary));

    assert_eq!(background_color(dark_hovered.background), dark_tokens.tab_hover_bg);
    assert_eq!(dark_hovered.border.width, 0.0);
    assert_eq!(dark_hovered.text_color, Some(dark_tokens.text_primary));

    assert_eq!(background_color(light_idle.background), Color::TRANSPARENT);
    assert_eq!(light_idle.border.width, 0.0);
    assert_eq!(light_idle.border.color, Color::TRANSPARENT);
    assert_eq!(light_idle.text_color, Some(light_tokens.text_secondary));
    assert!(light_idle.text_color.unwrap().a < light_tokens.text_primary.a);
}

#[test]
fn tab_bar_minimal_density_and_elevated_overflow_card_work_with_glass_tokens() {
    use desktop_ui_controls::glass::{ChromeDensity, VisualQualityMode, resolve_glass_tokens};

    let mut tokens =
        resolve_glass_tokens(&Theme::Dark, None, VisualQualityMode::Ultra, false, false);
    tokens.chrome_density = ChromeDensity::Minimal;
    tokens.specular_top = Color::WHITE.scale_alpha(0.32);

    assert_eq!(tab_bar_height(None), TAB_BAR_HEIGHT);
    assert_eq!(tab_bar_height(Some(&tokens)), TAB_BAR_MINIMAL_HEIGHT);

    let app = test_app();
    let minimal_bar = view_with_glass(&app, Some(&tokens));
    assert_eq!(minimal_bar.as_widget().size().height, Length::Fixed(TAB_BAR_MINIMAL_HEIGHT));

    let overflow_card = strip::overflow_menu_card_glass_style(&tokens);
    assert!(matches!(overflow_card.background, Some(Background::Gradient(_))));
    assert_eq!(overflow_card.border.width, 1.0);
    assert_eq!(overflow_card.shadow, tokens.shadow_elevated);
}

#[tokio::test(flavor = "multi_thread")]
async fn close_corner_triangle_draws_valid_bounds_and_handles_zero_width() {
    let renderer =
        <iced::Renderer as Headless>::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia"))
            .await
            .expect("tiny-skia headless renderer should be available");
    let triangle = CloseCornerTriangle;

    let empty = triangle.draw(
        &(),
        &renderer,
        &Theme::Dark,
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(0.0, 18.0)),
        iced::mouse::Cursor::Unavailable,
    );
    let drawn = triangle.draw(
        &(),
        &renderer,
        &Theme::Dark,
        Rectangle::new(iced::Point::ORIGIN, iced::Size::new(18.0, 18.0)),
        iced::mouse::Cursor::Unavailable,
    );

    assert_eq!(empty.len(), 1);
    assert_eq!(drawn.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn view_draws_unicode_tabs_and_selects_home_in_both_themes() {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    let mut renderer = <iced::Renderer as Headless>::new(
        Font::with_name("Noto Sans CJK SC"),
        Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .unwrap();
    let tabs =
        vec![tab("home", "首页", Screen::Home), tab("project", "项目 Project", Screen::Project)];
    let hovered = Some("project".to_string());
    let app = State { open_tabs: &tabs, hovered_tab_id: &hovered, ..test_app() };
    let size = Size::new(640, TAB_BAR_HEIGHT as u32);
    for theme in [Theme::Dark, Theme::Light] {
        let mut ui = UserInterface::build(
            view(&app),
            Size::new(size.width as f32, size.height as f32),
            Cache::new(),
            &mut renderer,
        );
        let cursor = mouse::Cursor::Available(Point::new(20.0, 18.0));
        let mut messages = Vec::new();
        let _ = ui.update(
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            cursor,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(
            messages
                .iter()
                .any(|message| matches!(message, Message::TabSelected(id) if id == "home")),
            "{messages:?}"
        );
        ui.draw(
            &mut renderer,
            &theme,
            &iced::advanced::renderer::Style { text_color: theme.palette().text },
            cursor,
        );
        let pixels = renderer.screenshot(size, 1.0, Color::TRANSPARENT);
        assert!(pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] > 0));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tab_menu_hover_icon_adapts_only_in_non_dark_themes() {
    {
        let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
        for font in desktop_assets::fonts::load_all() {
            fonts.load_font(font);
        }
    }
    let mut renderer = <iced::Renderer as Headless>::new(
        Font::with_name("Noto Sans CJK SC"),
        Pixels(16.0),
        Some("tiny-skia"),
    )
    .await
    .unwrap();
    let tabs = [
        tab("home", "Home", Screen::Home),
        tab("a", "First", Screen::Project),
        tab("b", "Second", Screen::Project),
    ];
    let app = State { open_tabs: &tabs, ..test_app() };
    let size = Size::new(220, 260);
    let bounds = Size::new(size.width as f32, size.height as f32);
    let rgb_sum = |px: [u8; 4]| px[0] as u16 + px[1] as u16 + px[2] as u16;

    for theme in [Theme::Light, Theme::CatppuccinLatte] {
        let mut render = |cursor| {
            let mut ui =
                UserInterface::build(tab_menu(&app, 1), bounds, Cache::new(), &mut renderer);
            let _ = ui.update(
                &[Event::Window(iced::window::Event::RedrawRequested(iced::time::Instant::now()))],
                cursor,
                &mut renderer,
                &mut clipboard::Null,
                &mut Vec::new(),
            );
            ui.draw(
                &mut renderer,
                &theme,
                &iced::advanced::renderer::Style { text_color: theme.palette().text },
                cursor,
            );
            renderer.screenshot(size, 1.0, theme.palette().background)
        };

        let idle_bytes = render(mouse::Cursor::Unavailable);
        let idle = idle_bytes.as_chunks::<4>().0;
        let idle_bg = idle[79 * size.width as usize + 8];

        let hovered_bytes = render(mouse::Cursor::Available(Point::new(110.0, 79.0)));
        let hovered = hovered_bytes.as_chunks::<4>().0;
        let hover_bg = hovered[79 * size.width as usize + 8];
        assert_ne!(hover_bg, idle_bg, "row 2 should paint hover background in {theme:?}");
        let brightest_icon_pixel = (72..86)
            .flat_map(|y| (16..30).map(move |x| hovered[y * size.width as usize + x]))
            .max_by_key(|&px| rgb_sum(px))
            .unwrap();
        assert!(
            rgb_sum(brightest_icon_pixel) > rgb_sum(hover_bg) + 150,
            "hovered icon should render white over primary fill in {theme:?}, got {brightest_icon_pixel:?} on {hover_bg:?}"
        );
    }

    for theme in [Theme::Dark, Theme::CatppuccinMocha] {
        let icon_bounds = Size::new(14.0, 14.0);
        let icon_shot = Size::new(14, 14);
        let mut draw_icon = |element: Element<'static, Message>| {
            let mut ui = UserInterface::build(element, icon_bounds, Cache::new(), &mut renderer);
            ui.draw(
                &mut renderer,
                &theme,
                &iced::advanced::renderer::Style { text_color: Color::WHITE },
                mouse::Cursor::Unavailable,
            );
            renderer.screenshot(icon_shot, 1.0, Color::BLACK)
        };
        let actual = draw_icon(Element::new(TabMenuIcon::new(Icon::ArrowRight, true)));
        let expected = draw_icon(
            widgets::icon_svg(Icon::ArrowRight)
                .style(|theme, _| widgets::icon_svg_style(theme, true))
                .into(),
        );
        assert_eq!(actual, expected, "dark theme icon must remain unchanged in {theme:?}");
    }
}
