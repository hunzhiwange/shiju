use std::collections::{BTreeMap, BTreeSet, HashSet};

use iced::widget::{button, column, container, row, svg, text, tooltip};
use iced::{Background, Color, Element, Font, Length, Theme};

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::tooltip::project_tooltip;

use super::{row_layout, tree_gutter};
use crate::icons::{file_name_icon_svg, themed_icon_svg};
use crate::menu::file_tree_menu_overlay;
use crate::model::{FileTreeNode, matches_file_filter, normalize_file_filter};
use crate::widgets::RightClickArea;
use crate::{FileTreeView, Message, ProjectMessage, message};

#[derive(Default)]
pub(super) struct DirNode {
    pub(super) children: BTreeMap<String, DirNode>,
    pub(super) files: Vec<String>,
}

pub(super) fn insert_path(tree: &mut DirNode, rel: &str) {
    let parts = rel.split('/').filter(|segment| !segment.is_empty()).collect::<Vec<_>>();
    if parts.is_empty() {
        return;
    }
    if parts.len() == 1 {
        tree.files.push(rel.to_string());
        return;
    }

    let mut node = tree;
    for (index, part) in parts.iter().enumerate() {
        if index == parts.len() - 1 {
            node.files.push(rel.to_string());
            return;
        }
        node = node.children.entry((*part).to_string()).or_default();
    }
}

pub fn change_list_expand_keys<'a, I>(files: I) -> BTreeSet<String>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut keys = BTreeSet::new();
    for file in files {
        let parts = file.split('/').filter(|part| !part.is_empty()).collect::<Vec<_>>();
        if parts.len() <= 1 {
            continue;
        }
        for idx in 0..(parts.len() - 1) {
            keys.insert(format!("chg:{}", parts[..=idx].join("/")));
        }
    }
    keys
}

pub(super) fn changed_tree_paths(files: &[String]) -> HashSet<String> {
    let mut paths = HashSet::with_capacity(files.len());
    for file in files {
        let normalized = file.replace('\\', "/");
        let mut path = normalized.trim_start_matches("./").trim_end_matches('/');
        while !path.is_empty() && paths.insert(path.to_owned()) {
            let Some((parent, _)) = path.rsplit_once('/') else { break };
            path = parent;
        }
    }
    paths
}

fn change_color(theme: &Theme) -> Color {
    if theme.extended_palette().is_dark {
        Color::from_rgb8(235, 193, 123)
    } else {
        Color::from_rgb8(135, 78, 8)
    }
}

fn primary_background(theme: &Theme, alpha: f32) -> Background {
    let primary = theme.palette().primary;
    Background::Color(Color::from_rgba(primary.r, primary.g, primary.b, alpha))
}

fn button_style(theme: &Theme, background: Option<Background>) -> iced::widget::button::Style {
    iced::widget::button::Style {
        background,
        text_color: theme.palette().text,
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 4.0.into() },
        ..Default::default()
    }
}

pub(super) fn tree_directory_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let background = match status {
        iced::widget::button::Status::Hovered => Some(primary_background(theme, 0.10)),
        iced::widget::button::Status::Pressed => Some(primary_background(theme, 0.18)),
        _ => None,
    };
    button_style(theme, background)
}

pub(super) fn tree_file_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    selected: bool,
) -> iced::widget::button::Style {
    let background = match status {
        iced::widget::button::Status::Hovered => Some(primary_background(theme, 0.10)),
        iced::widget::button::Status::Pressed => Some(primary_background(theme, 0.18)),
        _ if selected => Some(primary_background(theme, 0.18)),
        _ => None,
    };
    button_style(theme, background)
}

pub(super) fn changes_row_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    selected: bool,
) -> iced::widget::button::Style {
    let background = (selected || status == button::Status::Pressed)
        .then(|| primary_background(theme, 0.10));
    let mut style = button_style(theme, background);
    if status == button::Status::Hovered {
        let palette = theme.palette();
        style.text_color = iced::theme::palette::readable(palette.background, palette.primary);
    }
    style
}

pub(super) fn file_tree_drop_directory_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    targeted: bool,
) -> iced::widget::button::Style {
    if targeted {
        button_style(theme, Some(primary_background(theme, 0.24)))
    } else {
        tree_directory_button_style(theme, status)
    }
}

fn directory_drop_area<'a>(
    app: FileTreeView<'_>,
    content: Element<'a, Message>,
    target: String,
) -> Element<'a, Message> {
    if !app.drag_enabled {
        return content;
    }
    let mut area = RightClickArea::new(content, Box::new(|_| Message::None), None, None);
    if let Some(project_path) = &app.project_path {
        let root = project_path.clone();
        let directory = target.clone();
        area = area.external_file_drop(move |path| {
            Message::Project(ProjectMessage::FileTreeExternalDropRequested {
                project_path: root.clone(),
                target_directory: directory.clone(),
                source_path: path.to_string_lossy().into_owned(),
            })
        });
    }
    if !app.file_tree_operation_in_progress
        && let Some(project_path) = &app.project_path
    {
        Element::new(area.file_tree_drop(
            Message::Project(ProjectMessage::FileTreeDropTargetChanged(Some(target.clone()))),
            Message::Project(ProjectMessage::FileTreeDropTargetReleased {
                project_path: project_path.clone(),
                target_directory: target,
            }),
        ))
    } else {
        Element::new(area)
    }
}

pub fn build_file_tree_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    file_tree_rows(app, &mut 0.0)
}

pub(crate) fn file_tree_rows<'a>(app: FileTreeView<'a>, width: &mut f32) -> Element<'a, Message> {
    fn render_dir<'a>(
        app: FileTreeView<'a>,
        node: &FileTreeNode,
        prefix: String,
        depth: usize,
        project_root: &'a str,
        filtering: bool,
        changed: &HashSet<String>,
        width: &mut f32,
    ) -> Element<'a, Message> {
        let mut col = column![].spacing(0).width(Length::Fill);
        if let Some(draft) = app.file_tree_create.filter(|draft| draft.root == project_root) {
            let parent = if prefix.is_empty() {
                std::path::PathBuf::from(project_root)
            } else {
                std::path::Path::new(project_root).join(&prefix)
            };
            if std::path::Path::new(&draft.parent) == parent {
                row_layout::include_editor(width, depth);
                col = col.push(super::inline_rename::create_view(app, draft, depth));
            }
        }

        for (name, child_node) in &node.children {
            let full =
                if prefix.is_empty() { name.clone() } else { format!("{}/{}", prefix, name) };
            let expanded = filtering || app.file_tree_expanded_set.contains(&full);
            let abs = std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                row_layout::include_editor(width, depth);
                col = col.push(super::inline_rename::view(app, depth, true, expanded));
                if expanded {
                    col = col.push(render_dir(app, child_node, full, depth + 1, project_root, filtering, changed, width));
                }
                continue;
            }
            let name = full.rsplit('/').next().unwrap_or(&full);
            row_layout::include_name(width, depth, name, false);
            let modified = changed.contains(&full);
            let mut folder = themed_icon_svg(row_layout::folder_icon(expanded));
            if modified {
                folder = folder.style(|theme, _| svg::Style { color: Some(change_color(theme)) });
            }
            let header_row = row_layout::content(
                depth,
                folder,
                text(name.to_owned()).size(13).wrapping(text::Wrapping::None),
            );
            let header_btn = button(container(header_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::None)
                .style({
                    let targeted = app.file_tree_drop_target.as_deref()
                        == Some(
                            std::path::Path::new(project_root)
                                .join(&full)
                                .to_string_lossy()
                                .as_ref(),
                        );
                    let selected = app.file_tree_selection.contains(
                        project_root,
                        &std::path::Path::new(project_root).join(&full).to_string_lossy(),
                    );
                    move |theme, status| {
                        let mut style = if selected && !targeted {
                            tree_file_button_style(theme, status, true)
                        } else {
                            file_tree_drop_directory_style(theme, status, targeted)
                        };
                        if modified {
                            style.text_color = change_color(theme);
                        }
                        style
                    }
                })
                .width(Length::Fill);

            let abs_path =
                std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            let abs_path_for_click = abs_path.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(depth, header_btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_path_for_click.clone(),
                            "tree-dir".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| Message::Project(ProjectMessage::FileTreeInternalDragStart {
                        project_path: project_root.to_string(),
                        source_path: abs_path.clone(),
                    })),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .on_select({
                    let path = abs_path.clone();
                    move |modifiers| {
                        Message::Project(ProjectMessage::FileTreeSelected {
                            project_path: project_root.to_string(),
                            path: path.clone(),
                            directory: true,
                            modifiers,
                        })
                    }
                })
                .for_row("tree-dir", abs_path.clone())
                .on_drag_cancel(Message::Project(ProjectMessage::FileTreeDragCancel)),
            );

            let right_click = directory_drop_area(app, right_click, abs_path.clone());

            let item = if app.file_tree_menu_path.as_deref()
                == Some(std::path::Path::new(project_root).join(&full).to_string_lossy().as_ref())
                && app.file_tree_menu_source.as_deref() == Some("tree-dir")
            {
                file_tree_menu_overlay(app, right_click, true)
            } else {
                right_click
            };

            col = col.push(item);
            if expanded {
                col = col.push(render_dir(app, child_node, full, depth + 1, project_root, filtering, changed, width));
            }
        }

        for rel in &node.files {
            let file_name = std::path::Path::new(rel)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(rel)
                .to_string();
            let abs = std::path::Path::new(project_root).join(rel).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                row_layout::include_editor(width, depth);
                col = col.push(super::inline_rename::view(app, depth, false, false));
                continue;
            }
            let selected = app.file_tree_selection.contains(project_root, &abs);
            row_layout::include_name(width, depth, &file_name, false);
            let modified = changed.contains(rel);
            let content_row = row_layout::content(
                depth,
                file_name_icon_svg(&file_name),
                text(file_name).size(13).wrapping(text::Wrapping::None),
            );
            let btn = button(container(content_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::None)
                .style(move |theme, status| {
                    let mut style = tree_file_button_style(theme, status, selected);
                    if modified {
                        style.text_color = change_color(theme);
                    }
                    style
                })
                .width(Length::Fill);

            let abs_for_right_click = abs.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(depth, btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_for_right_click.clone(),
                            "tree-file".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| Message::Project(ProjectMessage::FileTreeInternalDragStart {
                        project_path: project_root.to_string(),
                        source_path: abs.clone(),
                    })),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .on_select({
                    let path = abs.clone();
                    move |modifiers| {
                        Message::Project(ProjectMessage::FileTreeSelected {
                            project_path: project_root.to_string(),
                            path: path.clone(),
                            directory: false,
                            modifiers,
                        })
                    }
                })
                .for_row("tree-file", abs.clone())
                .on_drag_cancel(Message::Project(ProjectMessage::FileTreeDragCancel)),
            );

            let item = if app.file_tree_menu_path.as_deref() == Some(&abs)
                && app.file_tree_menu_source.as_deref() == Some("tree-file")
            {
                file_tree_menu_overlay(app, right_click, false)
            } else {
                right_click
            };

            col = col.push(container(item).width(Length::Fill).id(crate::reveal::row_id(&abs)));
        }

        col.into()
    }

    let empty = || {
        column![
            text(desktop_i18n::I18n::new(app.desktop_locale).__("暂无文件"))
                .size(13)
                .color(Color::from_rgb(0.5, 0.5, 0.5)),
        ]
        .spacing(10)
        .padding(10)
        .align_x(iced::Alignment::Center)
    };
    let Some(root) = app.project_path.as_deref().filter(|root| !root.is_empty()) else {
        return empty().into();
    };
    let query = normalize_file_filter(app.file_filter);
    let filtering = !query.is_empty();
    let collapsed = !filtering && app.collapsed_project_roots.contains(root);
    let mut list = column![project_directory_row(app, root, collapsed, width)].width(Length::Fill);
    if collapsed {
        return list.into();
    }
    let fallback;
    let tree = match app.file_tree_model.filter(|tree| tree.has_entries()) {
        Some(tree) => tree,
        None => {
            fallback = crate::model::build_file_tree_model(root, app.file_index);
            &fallback
        }
    };
    let filtered;
    let tree = if filtering {
        filtered = tree.filtered(&query);
        &filtered
    } else {
        tree
    };

    let creating_at_root =
        app.file_tree_create.is_some_and(|draft| draft.root == root && draft.parent == root);
    if tree.has_entries() || creating_at_root {
        let changed = changed_tree_paths(app.git_changed_files);
        list = list.push(render_dir(app, tree, String::new(), 1, root, filtering, &changed, width));
    } else if filtering {
        list = list.push(no_matching_files(app));
    } else {
        list = list.push(tree_gutter::view(
            1,
            container(empty()).padding(iced::Padding::ZERO.left(row_layout::INDENT)).into(),
        ));
    }
    list.into()
}

fn project_directory_row<'a>(
    app: FileTreeView<'a>,
    root: &'a str,
    collapsed: bool,
    width: &mut f32,
) -> Element<'a, Message> {
    let name = root
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(root);
    row_layout::include_name(width, 0, name, true);
    let selected = app.file_tree_selection.contains(root, root);
    let targeted = app.file_tree_drop_target.as_deref() == Some(root);
    let modified = !app.git_changed_files.is_empty();
    let accent_icon = move |icon| {
        themed_icon_svg(icon).style(move |theme: &Theme, _| svg::Style {
            color: Some(if modified {
                change_color(theme)
            } else {
                theme.extended_palette().primary.strong.color
            }),
        })
    };
    let label = row_layout::content(
        0,
        accent_icon(Icon::Box),
        text(name)
            .size(13)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
            .shaping(text::Shaping::Advanced)
            .wrapping(text::Wrapping::None),
    );
    let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    let content = row![label, accent_icon(chevron)].spacing(4).align_y(iced::Alignment::Center);
    let header = button(content)
        .padding(row_layout::ROW_PADDING)
        .width(Length::Fill)
        .clip(true)
        .on_press(Message::None)
        .style(move |theme, status| {
            let mut style = if targeted {
                file_tree_drop_directory_style(theme, status, true)
            } else {
                let alpha = match (status, selected) {
                    (button::Status::Pressed, _) | (button::Status::Hovered, true) => 0.22,
                    (_, true) => 0.18,
                    (button::Status::Hovered, false) => 0.14,
                    _ => 0.07,
                };
                button_style(theme, Some(primary_background(theme, alpha)))
            };
            let palette = theme.palette();
            style.text_color = if modified {
                change_color(theme)
            } else {
                iced::theme::palette::readable(palette.background, palette.primary)
            };
            style
        });
    let header = if app.file_tree_menu_path.is_none() && !targeted {
        let i18n = I18n::new(app.desktop_locale);
        let action = i18n.__(if collapsed { "展开" } else { "收起" });
        project_tooltip(
            header,
            format!("{} · {action}", i18n.__("项目根目录")),
            root,
            tooltip::Position::Top,
        )
    } else {
        header.into()
    };
    let row = Element::new(
        RightClickArea::new(
            header,
            Box::new(move |pos| {
                Message::Project(ProjectMessage::FileTreeRightClicked(
                    root.to_owned(),
                    "tree-root".into(),
                    pos.x,
                    pos.y,
                ))
            }),
            None,
            None,
        )
        .on_select(move |modifiers| {
            Message::Project(ProjectMessage::FileTreeSelected {
                project_path: root.to_owned(),
                path: root.to_owned(),
                directory: true,
                modifiers,
            })
        })
        .for_row("tree-root", root.to_owned()),
    );
    let row = directory_drop_area(app, row, root.to_owned());
    if app.file_tree_menu_path.as_deref() == Some(root)
        && app.file_tree_menu_source.as_deref() == Some("tree-root")
    {
        file_tree_menu_overlay(app, row, true)
    } else {
        row
    }
}

pub fn build_changes_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    build_changes_list_for(app, app.git_changed_files, &mut 0.0)
}

pub(crate) fn build_changes_list_for<'a>(
    app: FileTreeView<'a>,
    files: &[String],
    width: &mut f32,
) -> Element<'a, Message> {
    if files.is_empty() {
        if app.git_changed_files_loading {
            return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("加载中"))]
                .padding(10)
                .into();
        }
        return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("无变更"))]
            .padding(10)
            .into();
    }

    fn render_dir<'a>(
        app: FileTreeView<'a>,
        node: DirNode,
        prefix: String,
        depth: usize,
        project_root: &'a str,
        filtering: bool,
        width: &mut f32,
    ) -> Element<'a, Message> {
        let mut col = column![].spacing(0).width(Length::Fill);

        for (name, child) in node.children.into_iter() {
            let full = if prefix.is_empty() { name } else { format!("{}/{}", prefix, name) };
            let key = format!("chg:{}", full);
            let expanded = filtering || app.file_tree_expanded_set.contains(&key);
            let abs = std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                row_layout::include_editor(width, depth);
                col = col.push(super::inline_rename::view(app, depth, true, expanded));
                if expanded {
                    col = col.push(render_dir(app, child, full, depth + 1, project_root, filtering, width));
                }
                continue;
            }
            let name = full.rsplit('/').next().unwrap_or(&full);
            row_layout::include_name(width, depth, name, false);
            let header_row = row_layout::content(
                depth,
                themed_icon_svg(row_layout::folder_icon(expanded)),
                text(name.to_owned()).size(13).wrapping(text::Wrapping::None),
            );
            let header_btn = button(container(header_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press_maybe((!filtering).then_some(Message::Project(
                    message::ProjectMessage::ToggleTreeDir(key),
                )))
                .style(|theme, status| changes_row_button_style(theme, status, false))
                .width(Length::Fill);

            let abs_path =
                std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            let abs_path_for_click = abs_path.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(depth, header_btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_path_for_click.clone(),
                            "changes-dir".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| Message::Project(ProjectMessage::FileTreeDragStart(
                        abs_path.clone(),
                        None,
                    ))),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .for_row("changes-dir", abs_path.clone()),
            );

            let item = if app.file_tree_menu_path.as_deref() == Some(&abs_path)
                && app.file_tree_menu_source.as_deref() == Some("changes-dir")
            {
                file_tree_menu_overlay(app, right_click, true)
            } else {
                right_click
            };

            col = col.push(item);
            if expanded {
                col = col.push(render_dir(app, child, full, depth + 1, project_root, filtering, width));
            }
        }

        for rel in node.files.into_iter() {
            let file_name = std::path::Path::new(&rel)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&rel)
                .to_string();
            let rename_path =
                std::path::Path::new(project_root).join(&rel).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&rename_path) {
                row_layout::include_editor(width, depth);
                col = col.push(super::inline_rename::view(app, depth, false, false));
                continue;
            }
            let selected = app.git_focused_file.as_deref() == Some(rel.as_str());
            row_layout::include_name(width, depth, &file_name, false);
            let content_row = row_layout::content(
                depth,
                file_name_icon_svg(&file_name),
                text(file_name).size(13).wrapping(text::Wrapping::None),
            );
            let abs = std::path::Path::new(project_root).join(&rel).to_string_lossy().to_string();
            let rel_for_open = rel.clone();
            let btn = button(container(content_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::Project(message::ProjectMessage::OpenChangedFile(rel_for_open)))
                .style(move |theme, status| changes_row_button_style(theme, status, selected))
                .width(Length::Fill);

            let abs_for_click = abs.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(depth, btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_for_click.clone(),
                            "changes-file".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| Message::Project(ProjectMessage::FileTreeDragStart(abs.clone(), None))),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .for_row("changes-file", abs.clone()),
            );

            let item = if app.file_tree_menu_path.as_deref() == Some(&abs)
                && app.file_tree_menu_source.as_deref() == Some("changes-file")
            {
                file_tree_menu_overlay(app, right_click, false)
            } else {
                right_click
            };

            col = col.push(container(item).width(Length::Fill).id(crate::reveal::row_id(&rel)));
        }

        col.into()
    }

    let root = app.project_path.as_deref().unwrap_or("");
    let mut tree = DirNode::default();
    let query = normalize_file_filter(app.file_filter);
    for f in files.iter().filter(|path| matches_file_filter(path, &query)) {
        insert_path(&mut tree, f);
    }

    if !query.is_empty() && tree.children.is_empty() && tree.files.is_empty() {
        return no_matching_files(app);
    }

    render_dir(app, tree, String::new(), 0, root, !query.is_empty(), width)
}

fn no_matching_files(app: FileTreeView<'_>) -> Element<'_, Message> {
    container(text(I18n::new(app.desktop_locale).__("没有匹配的文件")).size(13))
        .padding(10)
        .into()
}
