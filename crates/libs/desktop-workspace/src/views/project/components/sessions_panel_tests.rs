use super::super::session_row::{
    queued_status_color, running_status_color, session_row_button_style,
};
use super::*;
use iced::widget::{button, svg};
use session_info::{Info, Summary, TimeInfo};
fn keep_element(element: Element<'_, Message>) {
    std::hint::black_box(element);
}

fn color_from_background(background: Option<Background>) -> Color {
    match background {
        Some(Background::Color(color)) => color,
        _ => panic!("expected color background"),
    }
}

fn assert_color_near(actual: Color, expected: Color) {
    let epsilon = 0.001;
    assert!((actual.r - expected.r).abs() < epsilon, "red mismatch: {actual:?}");
    assert!((actual.g - expected.g).abs() < epsilon, "green mismatch: {actual:?}");
    assert!((actual.b - expected.b).abs() < epsilon, "blue mismatch: {actual:?}");
    assert!((actual.a - expected.a).abs() < epsilon, "alpha mismatch: {actual:?}");
}

fn session(id: &str, title: &str, directory: &str, archived: bool) -> Info {
    Info {
        id: id.to_string(),
        slug: format!("{id}-slug"),
        project_id: "project".to_string(),
        directory: directory.to_string(),
        parent_id: None,
        summary: Some(Summary { additions: 3, deletions: 1, files: 2, diffs: None }),
        share: None,
        title: title.to_string(),
        version: "1".to_string(),
        time: TimeInfo {
            created: 1,
            updated: 2,
            compacting: None,
            archived: archived.then_some(3),
        },
        permission: None,
        fork_execution_started: None,
        revert: None,
    }
}

fn child_session(id: &str, parent_id: &str, updated: u64) -> Info {
    let mut info = session(id, id, "/tmp/project", false);
    info.parent_id = Some(parent_id.to_string());
    info.time.updated = updated;
    info
}

#[test]
fn pinned_thread_precedes_newer_thread_in_project_panel() {
    let mut older = session("older", "Older", "/tmp/project", false);
    older.time.updated = 10;
    let mut newer = session("newer", "Newer", "/tmp/project", false);
    newer.time.updated = 20;
    let pinned = HashSet::from([(older.project_id.clone(), older.id.clone())]);
    assert!(compare_session_recency(&&older, &&newer, &pinned).is_lt());
    assert!(compare_session_recency(&&older, &&newer, &HashSet::new()).is_gt());
}

#[test]
fn session_tree_shows_visible_task_but_hides_internal_children() {
    let root = session("root", "Root", "/tmp/project", false);
    let mut visible = child_session("visible", "root", 5);
    visible.slug = Info::visible_task_slug("visible");
    let ordinary_child = child_session("ordinary-child", "root", 4);
    let mut plan_run = child_session("plan-run", "root", 3);
    plan_run.slug = Info::plan_run_slug("plan-run");
    let mut archived_visible = visible.clone();
    archived_visible.id = "archived-visible".to_string();
    archived_visible.time.archived = Some(6);

    let sessions = [root, visible, ordinary_child, plan_run, archived_visible];
    let projection = session_tree_projection(&sessions, 10, &HashSet::new());

    assert_eq!(projection.total_roots, 2);
    assert_eq!(
        projection.rows.iter().map(|row| row.session.id.as_str()).collect::<Vec<_>>(),
        vec!["visible", "root"]
    );
}

#[test]
fn test_module_is_wired() {
    let module = std::hint::black_box(module_path!());

    assert!(module.ends_with("sessions_panel_tests"));
}

#[test]
fn button_styles_cover_light_and_dark_states() {
    for theme in [Theme::Light, Theme::Dark] {
        for status in [
            button::Status::Active,
            button::Status::Hovered,
            button::Status::Pressed,
            button::Status::Disabled,
        ] {
            assert!(icon_action_button_style(&theme, status).background.is_some());
            assert!(outline_panel_button_style(&theme, false, status).background.is_some());
            assert!(outline_panel_button_style(&theme, true, status).background.is_some());
            assert!(session_row_button_style(&theme, false, status).background.is_some());
            assert!(session_row_button_style(&theme, true, status).background.is_some());
        }
    }
}

#[test]
fn menu_button_style_tracks_hover_pressed_and_theme_variants() {
    let active = session_menu_button_style(&Theme::Light, button::Status::Active);
    let hovered = session_menu_button_style(&Theme::Light, button::Status::Hovered);
    let pressed_dark = session_menu_button_style(&Theme::Dark, button::Status::Pressed);

    assert_eq!(color_from_background(active.background), Color::TRANSPARENT);
    assert_eq!(hovered.border.width, 1.0);
    assert_ne!(color_from_background(hovered.background), Color::TRANSPARENT);
    assert_ne!(color_from_background(pressed_dark.background), Color::TRANSPARENT);
    assert_eq!(pressed_dark.text_color, Theme::Dark.palette().text);
}

#[test]
fn menu_button_style_covers_dark_hover_and_light_press() {
    let hovered_dark = session_menu_button_style(&Theme::Dark, button::Status::Hovered);
    let pressed_light = session_menu_button_style(&Theme::Light, button::Status::Pressed);

    assert_eq!(hovered_dark.border.width, 1.0);
    assert_ne!(color_from_background(hovered_dark.background), Color::TRANSPARENT);
    assert_eq!(pressed_light.border.width, 0.0);
    assert_ne!(color_from_background(pressed_light.background), Color::TRANSPARENT);
}

#[test]
fn menu_separator_and_panel_styles_use_visible_surfaces() {
    let separator = menu_separator_style(&Theme::Light);
    let panel = floating_menu_panel_style(&Theme::Dark);

    assert!(separator.background.is_some());
    assert!(panel.background.is_some());
    assert_eq!(panel.border.radius.top_left, 16.0);
}

#[test]
fn status_styles_keep_expected_colors_and_alpha() {
    let running = running_status_color(0.0);
    let queued = queued_status_color(1.0);

    assert_color_near(running, Color::from_rgb8(245, 158, 11));
    assert_ne!(queued, Color::from_rgb8(239, 68, 68));
    assert_color_near(running_status_color(1.0), Color::from_rgb8(239, 68, 68));
    assert_color_near(queued_status_color(0.0), Color::from_rgb8(245, 158, 11));
}

#[test]
fn task_pool_and_load_more_styles_adjust_base_styles() {
    let task_pool = task_pool_button_style(&Theme::Light, button::Status::Hovered);
    let load_more = load_more_button_style(&Theme::Dark, button::Status::Pressed);
    let icon = task_pool_icon_style(&Theme::Dark, svg::Status::Idle);

    assert_eq!(task_pool.border.radius.top_left, 14.0);
    assert_eq!(load_more.border.width, 0.0);
    assert_eq!(load_more.border.color, Color::TRANSPARENT);
    assert_eq!(icon.color, Some(Theme::Dark.palette().text));
}

#[test]
fn panel_title_prefers_non_blank_recent_edit_name() {
    let projects = vec!["/tmp/a".to_string(), "/tmp/b".to_string()];
    let edits = vec!["Alpha".to_string(), "   ".to_string()];

    assert_eq!(project_panel_title("/tmp/a", &projects, &edits), "Alpha");
    assert_eq!(project_panel_title("/tmp/b", &projects, &edits), "/tmp/b");
    assert_eq!(
        project_panel_title("/tmp/missing-edit", &["/tmp/missing-edit".to_string()], &[]),
        "/tmp/missing-edit"
    );
    assert_eq!(project_panel_title("/tmp/c", &projects, &edits), "/tmp/c");
}

#[test]
fn menu_builders_return_elements() {
    keep_element(session_menu_button(
        "重命名",
        Message::Project(message::ProjectMessage::SessionRenamePressed("s1".to_string())),
    ));
    keep_element(build_session_menu(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        "s1".to_string(),
    ));
    let sections = vec![
        super::super::custom_sections::CustomSection::new("sec-1", "你好"),
        super::super::custom_sections::CustomSection::new("sec-2", "音频核心"),
    ];
    for locale in [
        config_ui::DesktopLocale::SimplifiedChinese,
        config_ui::DesktopLocale::TraditionalChinese,
        config_ui::DesktopLocale::English,
    ] {
        for (pinned, unread, current_sec) in [(false, false, None), (true, true, Some("sec-1"))] {
            keep_element(build_session_menu_with_spec(
                desktop_i18n::I18n::new(locale),
                SessionMenuSpec {
                    project_id: "proj-1".into(),
                    session_id: "s1".into(),
                    directory: "/tmp/project".into(),
                    pinned,
                    unread,
                    follow_up: Default::default(),
                    presets: Default::default(),
                    compact: None,
                    projects: vec![
                        SessionMenuProjectTarget {
                            path: "/tmp/project".into(),
                            label: "project".into(),
                            is_current: true,
                        },
                        SessionMenuProjectTarget {
                            path: "/tmp/other".into(),
                            label: "other".into(),
                            is_current: false,
                        },
                    ],
                    custom_sections: &sections,
                    current_section_id: current_sec,
                },
            ));
        }
    }
    keep_element(build_project_tools_menu(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        "/tmp/project".to_string(),
    ));
}

#[test]
fn header_builds_clickable_and_static_variants() {
    keep_element(project_sessions_header(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        "项目".to_string(),
        "/tmp/project".to_string(),
        true,
        true,
    ));
    keep_element(project_sessions_header(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        "项目".to_string(),
        "/tmp/project".to_string(),
        false,
        false,
    ));
}

#[tokio::test]
async fn long_project_header_shows_title_above_and_path_on_the_right() {
    use iced::advanced::{
        Layout, Renderer as _, Shell, clipboard, layout, mouse, renderer, text::LineHeight,
        widget::Tree,
    };
    use iced::{Event, Font, Pixels, Rectangle, Renderer, Size, Vector};
    use renderer::Headless;

    let mut renderer = Renderer::new(Font::DEFAULT, Pixels(16.0), Some("tiny-skia")).await.unwrap();
    let i18n = desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese);
    let window = Size::new(640.0, 240.0);
    let viewport = Rectangle::with_size(window);
    let limits = layout::Limits::new(Size::ZERO, Size::new(180.0, window.height));
    let mut header = project_sessions_header(
        i18n,
        "中文长项目名称 create-task-plan-skills".to_owned(),
        "/Users/项目/very-long-directory/with/a/long/project/path".to_owned(),
        false,
        false,
    );
    let mut tree = Tree::new(header.as_widget());
    let node = header.as_widget_mut().layout(&mut tree, &renderer, &limits);
    let layout = Layout::with_offset(Vector::new(0.0, 64.0), &node);
    let mut header_rows = layout.children();
    let title = header_rows.next().unwrap().children().next().unwrap().bounds();
    let path = header_rows.next().unwrap().bounds();

    for (label, size, theme) in [(title, 16.0, Theme::Light), (path, 11.0, Theme::Dark)] {
        let line_height = LineHeight::default().to_absolute(Pixels(size));
        assert_eq!(label.height, f32::from(line_height));

        renderer.reset(viewport);
        let point = label.center();
        let cursor = mouse::Cursor::Available(point);
        header.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(mouse::Event::CursorMoved { position: point }),
            layout,
            cursor,
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut Vec::new()),
            &viewport,
        );
        let style = renderer::Style { text_color: theme.palette().text };
        header.as_widget().draw(&tree, &mut renderer, &theme, &style, layout, cursor, &viewport);
        let mut overlay = header
            .as_widget_mut()
            .overlay(&mut tree, layout, &renderer, &viewport, Vector::ZERO)
            .expect("hover should show the full project label");
        let overlay_node = overlay.as_overlay_mut().layout(&renderer, window);
        overlay.as_overlay().draw(
            &mut renderer,
            &theme,
            &style,
            Layout::new(&overlay_node),
            cursor,
        );
        let pixels = renderer.screenshot(Size::new(640, 240), 1.0, theme.palette().background);
        let sample = if label == title {
            (point.x as usize, title.y as usize - 14)
        } else {
            (220, point.y as usize)
        };
        let tooltip_pixel = (sample.1 * 640 + sample.0) * 4;
        assert_ne!(&pixels[tooltip_pixel..tooltip_pixel + 4], &pixels[..4]);
    }
}

#[test]
fn session_tree_hides_every_child_even_when_parent_is_missing_or_cyclic() {
    let mut ordinary = session("ordinary", "Ordinary", "/tmp/project", false);
    ordinary.time.updated = 50;
    let mut duplicate = ordinary.clone();
    duplicate.title = "Duplicate".to_string();

    let mut plan_run = session("plan-run", "Plan run", "/tmp/project", false);
    plan_run.slug = Info::plan_run_slug(&plan_run.slug);
    plan_run.time.updated = 60;
    let hidden_descendant = child_session("hidden-descendant", "plan-run", 55);

    let orphan = child_session("orphan", "missing-parent", 40);
    let cycle_a = child_session("cycle-a", "cycle-b", 30);
    let cycle_b = child_session("cycle-b", "cycle-a", 20);
    let archived = session("archived", "Archived", "/tmp/project", true);
    let sessions =
        vec![plan_run, hidden_descendant, duplicate, archived, cycle_b, orphan, ordinary, cycle_a];
    let projection = session_tree_projection(&sessions, 10, &HashSet::new());
    assert_eq!(
        projection.rows.iter().map(|row| row.session.id.as_str()).collect::<Vec<_>>(),
        vec!["ordinary"]
    );
    assert_eq!(projection.total_roots, 1);
}

#[test]
fn standalone_panel_fragments_build_inactive_and_pressed_variants() {
    keep_element(session_menu_button("删除", Message::Open));
    keep_element(project_sessions_header(
        desktop_i18n::I18n::new(config_ui::DesktopLocale::SimplifiedChinese),
        "长项目标题".to_string(),
        "/tmp/project/with/a/very/long/path".to_string(),
        true,
        false,
    ));

    for theme in [Theme::Light, Theme::Dark] {
        let inactive = outline_panel_button_style(&theme, false, button::Status::Active);
        let active_pressed = outline_panel_button_style(&theme, true, button::Status::Pressed);
        assert_eq!(inactive.text_color, theme.palette().text);
        assert!(active_pressed.background.is_some());
        assert!(active_pressed.border.width > 0.0);
    }
}
