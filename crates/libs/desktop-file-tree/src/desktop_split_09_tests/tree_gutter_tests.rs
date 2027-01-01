use super::tree_list::{build_changes_list, build_file_tree_list};
use super::tree_list_tests::{RowScene, alignment_app};
use iced::{Background, Theme};

#[tokio::test]
async fn tree_gutter_draws_ancestor_lines_with_subtree_bounds() {
    let mut renderer = super::renderer().await;
    for theme in [Theme::Light, Theme::Dark] {
        for changes in [false, true] {
            let app = alignment_app();
            let build = if changes { build_changes_list } else { build_file_tree_list };
            let scene = RowScene::new(build(app.inputs()), &mut renderer, &theme);
            let lines =
                scene.quads.iter().filter(|(quad, _)| quad.bounds.width == 1.0).collect::<Vec<_>>();
            assert_eq!(lines.len(), if changes { 4 } else { 11 });
            let project_icon = (!changes).then(|| scene.icon("tree-fixture").1);
            if let Some(icon) = project_icon {
                let root_file = scene.label("root.md");
                assert!(lines.iter().any(|(quad, _)| {
                    (quad.bounds.center_x() - icon.center_x()).abs() < 0.01
                        && quad.bounds.y <= root_file.y
                        && quad.bounds.y + quad.bounds.height >= root_file.y + root_file.height
                }));
            }
            let sp6 = scene.icon("sp6").1;
            let video = scene.label("原始视频.mov");
            let line = lines
                .iter()
                .find(|(quad, _)| {
                    (quad.bounds.center_x() - sp6.center_x()).abs() < 0.01
                        && quad.bounds.y <= video.y
                        && (quad.bounds.y + quad.bounds.height) >= (video.y + video.height)
                })
                .expect("sp6 child guide");
            assert!(line.0.bounds.y > sp6.center_y());
            assert!((line.0.bounds.y + line.0.bounds.height) < scene.label("sp7").center_y());
            for (quad, color) in &lines {
                assert_eq!(
                    *color,
                    Background::Color(theme.extended_palette().background.strong.color)
                );
                assert_ne!(*color, Background::Color(theme.palette().background));
                if project_icon
                    .is_some_and(|icon| (quad.bounds.center_x() - icon.center_x()).abs() < 0.01)
                {
                    continue;
                }
                assert!(quad.bounds.y > scene.label("closed").center_y());
                assert!((quad.bounds.y + quad.bounds.height) < scene.label("root.md").center_y());
            }
            let nested = scene.icon(".shiju").1;
            let config = scene.label("配置.json");
            let nested_lines = lines
                .iter()
                .filter(|(quad, _)| {
                    quad.bounds.y <= config.y
                        && (quad.bounds.y + quad.bounds.height) >= (config.y + config.height)
                })
                .collect::<Vec<_>>();
            assert_eq!(nested_lines.len(), if changes { 2 } else { 3 });
            assert!(
                nested_lines
                    .iter()
                    .any(|(quad, _)| (quad.bounds.center_x() - nested.center_x()).abs() < 0.01)
            );
            let mut parent_lines = lines
                .iter()
                .filter(|(quad, _)| {
                    (quad.bounds.center_x() - sp6.center_x()).abs() < 0.01
                        && quad.bounds.y > scene.label("sp7").center_y()
                })
                .map(|(quad, _)| quad.bounds)
                .collect::<Vec<_>>();
            parent_lines.sort_by(|a, b| a.y.total_cmp(&b.y));
            assert_eq!(parent_lines.len(), 2);
            assert!(
                ((parent_lines[0].y + parent_lines[0].height) - parent_lines[1].y).abs() < 0.01
            );
            if let Some(directory) = std::env::var_os("SHIJU_TREE_GUTTER_EVIDENCE") {
                use iced::advanced::renderer::Headless as _;
                let directory = std::path::PathBuf::from(directory);
                std::fs::create_dir_all(&directory).unwrap();
                let pixels =
                    renderer.screenshot(iced::Size::new(640, 700), 1.0, theme.palette().background);
                image::save_buffer(
                    directory.join(format!("tree-gutter-{theme:?}-{changes}.png")),
                    &pixels,
                    640,
                    700,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
        }
    }
}

#[tokio::test]
async fn tree_gutter_preserves_alignment_and_ignores_pointer_events() {
    use crate::{Message, ProjectMessage};
    use iced::{Event, mouse};
    let mut renderer = super::renderer().await;
    for theme in [Theme::Light, Theme::Dark] {
        for changes in [false, true] {
            let app = alignment_app();
            let build = if changes { build_changes_list } else { build_file_tree_list };
            let tree = desktop_ui_controls::right_click_area::RightClickArea::new(
                build(app.inputs()),
                Box::new(|_| Message::Project(ProjectMessage::FileTreeMenuClose)),
            );
            let mut scene = RowScene::new(tree.into(), &mut renderer, &theme);
            assert_eq!(scene.label("原始视频.mov").x - scene.label("sp6").x, 20.0);
            let point = iced::Point::new(
                scene.icon("sp6").1.center_x(),
                scene.label("原始视频.mov").center_y(),
            );
            let mut messages = Vec::new();
            scene.ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                ],
                mouse::Cursor::Available(point),
                &mut renderer,
                &mut iced::advanced::clipboard::Null,
                &mut messages,
            );
            assert!(messages.iter().any(|message| if changes {
                matches!(message, Message::Project(ProjectMessage::OpenChangedFile(path)) if path == "sp6/原始视频.mov")
            } else {
                matches!(message, Message::Project(ProjectMessage::FileTreeSelected { path, directory: false, .. }) if path == "/tree-fixture/sp6/原始视频.mov")
            }), "guide must preserve full-row click targets");
            messages.clear();
            scene.ui.update(
                &[
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
                ],
                mouse::Cursor::Available(point),
                &mut renderer,
                &mut iced::advanced::clipboard::Null,
                &mut messages,
            );
            assert!(
                !messages.iter().any(|message| matches!(
                    message,
                    Message::Project(ProjectMessage::FileTreeMenuClose)
                )),
                "the row must consume the click before the pane"
            );
            assert!(
                messages.iter().any(|message| matches!(message,
                    Message::Project(ProjectMessage::FileTreeRightClicked(path, source, _, _))
                    if path == "/tree-fixture/sp6/原始视频.mov"
                        && source == if changes { "changes-file" } else { "tree-file" }
                )),
                "guide must preserve the context menu target"
            );
        }
    }
}

#[tokio::test]
async fn tree_gutter_clips_deep_rows_and_skips_empty_subtrees() {
    use super::model::{FileTreeNode, build_file_tree_model};
    use iced::widget::{container, scrollable};
    let mut renderer = super::renderer().await;
    let mut app = alignment_app();
    let paths = vec!["/tree-fixture/a/b/c/d/原始视频.mov".to_string()];
    let mut model = build_file_tree_model("/tree-fixture", &paths);
    model.children.insert("empty".into(), FileTreeNode::default());
    app.file_tree_model = Some(model);
    for key in ["a", "a/b", "a/b/c", "a/b/c/d", "empty"] {
        app.file_tree_expanded_set.insert(key.into());
    }
    for theme in [Theme::Light, Theme::Dark] {
        let scene = RowScene::new(build_file_tree_list(app.inputs()), &mut renderer, &theme);
        let child = scene.label("原始视频.mov");
        let lines =
            scene.quads.iter().filter(|(quad, _)| quad.bounds.width == 1.0).collect::<Vec<_>>();
        assert_eq!(lines.len(), 16);
        assert_eq!(
            lines
                .iter()
                .filter(|(quad, _)| quad.bounds.y <= child.y
                    && (quad.bounds.y + quad.bounds.height) >= (child.y + child.height))
                .count(),
            5
        );
        let empty = scene.label("empty");
        let project = scene.icon("tree-fixture").1;
        let empty_guides = lines
            .iter()
            .filter(|(quad, _)| {
                quad.bounds.y <= empty.center_y()
                    && quad.bounds.y + quad.bounds.height >= empty.center_y()
            })
            .collect::<Vec<_>>();
        assert_eq!(empty_guides.len(), 1);
        assert!((empty_guides[0].0.bounds.center_x() - project.center_x()).abs() < 0.01);
        drop(scene);
        let clipped = RowScene::new(
            container(scrollable(build_file_tree_list(app.inputs())).height(80)).height(80).into(),
            &mut renderer,
            &theme,
        );
        let lines =
            clipped.quads.iter().filter(|(quad, _)| quad.bounds.width == 1.0).collect::<Vec<_>>();
        assert!(!lines.is_empty());
        assert!(
            lines
                .iter()
                .all(|(quad, _)| quad.bounds.y >= 0.0
                    && (quad.bounds.y + quad.bounds.height) <= 80.0)
        );
    }
}

#[tokio::test]
async fn tree_gutter_remains_visible_on_selected_and_hovered_rows() {
    use iced::advanced::{Renderer as _, renderer::Headless as _};
    use iced::{Event, Point, Size, mouse};
    let mut renderer = super::renderer().await;
    for theme in [Theme::Light, Theme::Dark] {
        for changes in [false, true] {
            let mut app = alignment_app();
            app.git_focused_file = Some("sp6/原始视频.mov".into());
            let selected = "/tree-fixture/sp6/原始视频.mov".to_string();
            app.file_tree_selection.select(
                "/tree-fixture",
                selected.clone(),
                false,
                false,
                &[selected],
            );
            let build = if changes { build_changes_list } else { build_file_tree_list };
            let mut scene = RowScene::new(build(app.inputs()), &mut renderer, &theme);
            let child = scene.label("原始视频.mov");
            let guide = Point::new(scene.icon("sp6").1.center_x(), child.center_y());
            for hovered in [false, true] {
                let cursor = if hovered {
                    mouse::Cursor::Available(guide)
                } else {
                    mouse::Cursor::Unavailable
                };
                scene.ui.update(
                    &[
                        Event::Mouse(mouse::Event::CursorMoved { position: guide }),
                        Event::Window(iced::window::Event::RedrawRequested(
                            iced::time::Instant::now(),
                        )),
                    ],
                    cursor,
                    &mut renderer,
                    &mut iced::advanced::clipboard::Null,
                    &mut Vec::new(),
                );
                renderer.reset(iced::Rectangle::with_size(Size::new(640.0, 700.0)));
                scene.ui.draw(
                    &mut renderer,
                    &theme,
                    &iced::advanced::renderer::Style { text_color: theme.palette().text },
                    cursor,
                );
                let iced::Renderer::Secondary(software) = &mut renderer else {
                    panic!("tiny-skia renderer")
                };
                let quads =
                    software.layers().iter().flat_map(|layer| &layer.quads).collect::<Vec<_>>();
                assert!(
                    quads
                        .iter()
                        .any(|(quad, _)| quad.bounds.width == 1.0 && quad.bounds.contains(guide))
                );
                let alpha = if changes || hovered { 0.10 } else { 0.18 };
                let primary = theme.palette().primary;
                let expected = Background::Color(iced::Color::from_rgba(
                    primary.r, primary.g, primary.b, alpha,
                ));
                assert!(quads.iter().any(|(quad, color)| quad.bounds.width > 1.0
                    && quad.bounds.contains(guide)
                    && *color == expected));
                let pixels =
                    renderer.screenshot(Size::new(640, 700), 1.0, theme.palette().background);
                let pixel = |x: usize| &pixels[(guide.y as usize * 640 + x) * 4..][..3];
                assert_ne!(pixel(guide.x.floor() as usize), pixel(guide.x.floor() as usize + 3));
                if let Some(directory) = std::env::var_os("SHIJU_TREE_GUTTER_EVIDENCE") {
                    std::fs::create_dir_all(&directory).unwrap();
                    image::save_buffer(
                        std::path::PathBuf::from(directory)
                            .join(format!("tree-gutter-{theme:?}-{changes}-hover-{hovered}.png")),
                        &pixels,
                        640,
                        700,
                        image::ColorType::Rgba8,
                    )
                    .unwrap();
                }
            }
        }
    }
}
