//! 文件树列表渲染模块
//!
//! 本模块提供文件树的 UI 渲染功能，包括：
//! - 项目文件树列表：显示项目的目录结构和文件
//! - Git 变更列表：显示当前 Git 仓库中已修改的文件
//!
//! # 核心功能
//!
//! - 构建层级目录结构的可展开/折叠树形视图
//! - 支持文件和目录的右键菜单
//! - 支持文件拖拽操作
//! - 支持文件/目录的点击选中与预览

use std::collections::{BTreeMap, BTreeSet};

use iced::widget::{button, column, container, row, svg, text, tooltip};
use iced::{Background, Color, Element, Font, Length, Theme};

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::tooltip::project_tooltip;

use super::{row_layout, tree_gutter};
use crate::icons::{file_icon_for, static_icon_svg, themed_icon_svg};
use crate::menu::file_tree_menu_overlay;
use crate::model::{FileTreeNode, matches_file_filter, normalize_file_filter};
use crate::widgets::RightClickArea;
use crate::{FileTreeView, Message, ProjectMessage, message};

/// Git 变更列表使用的目录节点。
#[derive(Default)]
pub(super) struct DirNode {
    pub(super) children: BTreeMap<String, DirNode>,
    pub(super) files: Vec<String>,
}

/// 将 Git 变更文件路径插入目录树。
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

/// 变更列表目录展开键（`chg:` 前缀），覆盖路径上每一层祖先目录。
///
/// 渲染侧使用 `chg:{相对目录}` 作为展开状态键；若漏掉前缀或中间层，
/// 嵌套变更会保持折叠，只剩仓库根部的新增文件可见。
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

/// 目录落点使用主题主色，明暗主题均保持文本对比度。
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
    // Register targets before a gesture starts: a native batch can contain the
    // press, movement and release before the next view rebuild.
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

/// 构建项目文件树列表
///
/// 根据应用状态渲染项目目录的树形结构视图。支持：
/// - 目录的展开/折叠
/// - 文件的点击预览
/// - 右键菜单
/// - 拖拽操作
///
/// # 参数
///
/// * `app` - 文件树只读投影，包含项目路径、文件索引、展开状态等信息
///
/// # 返回值
///
/// 返回渲染好的文件树 UI 元素
///
/// # 示例
///
/// ```ignore
/// let tree_element = build_file_tree_list(inputs);
/// ```
pub fn build_file_tree_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    /// 递归渲染目录节点
    ///
    /// 将目录树结构渲染为 UI 元素，包括目录项和文件项。
    /// 支持目录的展开/折叠、右键菜单、拖拽等交互。
    ///
    /// # 参数
    ///
    /// * `app` - 文件树只读投影
    /// * `node` - 当前要渲染的目录节点
    /// * `prefix` - 当前目录的相对路径前缀
    /// * `depth` - 当前目录的层级深度（用于缩进）
    /// * `project_root` - 项目根目录的绝对路径
    ///
    /// # 返回值
    ///
    /// 返回渲染好的目录内容 UI 元素
    fn render_dir<'a>(
        app: FileTreeView<'a>,
        node: &FileTreeNode,
        prefix: String,
        depth: usize,
        project_root: &'a str,
        filtering: bool,
    ) -> Element<'a, Message> {
        let mut col = column![].spacing(0).width(Length::Fill);
        if let Some(draft) = app.file_tree_create.filter(|draft| draft.root == project_root) {
            let parent = if prefix.is_empty() {
                std::path::PathBuf::from(project_root)
            } else {
                std::path::Path::new(project_root).join(&prefix)
            };
            if std::path::Path::new(&draft.parent) == parent {
                col = col.push(super::inline_rename::create_view(app, draft, depth));
            }
        }

        // 遍历并渲染所有子目录
        for (name, child_node) in &node.children {
            // 构建完整的相对路径
            let full =
                if prefix.is_empty() { name.clone() } else { format!("{}/{}", prefix, name) };
            // 检查当前目录是否处于展开状态
            let expanded = filtering || app.file_tree_expanded_set.contains(&full);
            let abs = std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                col = col.push(super::inline_rename::view(app, depth, true, expanded));
                if expanded {
                    col = col.push(render_dir(app, child_node, full, depth + 1, project_root, filtering));
                }
                continue;
            }
            let header_row = row_layout::content(
                depth,
                themed_icon_svg(row_layout::folder_icon(expanded)),
                text(full.split('/').next_back().unwrap_or(&full).to_string()).size(13),
            );
            // 构建可点击的目录按钮，点击时切换展开/折叠状态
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
                        if selected && !targeted {
                            tree_file_button_style(theme, status, true)
                        } else {
                            file_tree_drop_directory_style(theme, status, targeted)
                        }
                    }
                })
                .width(Length::Fill);

            // 构建目录的绝对路径
            let abs_path =
                std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            let abs_path_for_click = abs_path.clone();
            // 包装为支持右键菜单和拖拽的区域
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

            // 检查是否需要显示右键菜单（当前路径与菜单路径匹配）
            let item = if app.file_tree_menu_path.as_deref()
                == Some(std::path::Path::new(project_root).join(&full).to_string_lossy().as_ref())
                && app.file_tree_menu_source.as_deref() == Some("tree-dir")
            {
                // 显示右键菜单覆盖层
                file_tree_menu_overlay(app, right_click, true)
            } else {
                right_click
            };

            col = col.push(item);
            // 如果目录已展开，递归渲染子目录内容
            if expanded {
                col = col.push(render_dir(app, child_node, full, depth + 1, project_root, filtering));
            }
        }

        // 遍历并渲染所有文件
        for rel in &node.files {
            // 提取文件名（路径的最后一部分）
            let file_name = std::path::Path::new(rel)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(rel)
                .to_string();
            // 构建文件的绝对路径
            let abs = std::path::Path::new(project_root).join(rel).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                col = col.push(super::inline_rename::view(app, depth, false, false));
                continue;
            }
            let selected = app.file_tree_selection.contains(project_root, &abs);
            // 构建文件行：缩进 + 文件图标 + 文件名
            let content_row = row_layout::content(
                depth,
                static_icon_svg(file_icon_for(&file_name)),
                text(file_name).size(13),
            );
            // 构建可点击的文件按钮，点击时打开文件预览
            let btn = button(container(content_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::None)
                .style(move |theme, status| tree_file_button_style(theme, status, selected))
                .width(Length::Fill);

            let abs_for_right_click = abs.clone();
            // 包装为支持右键菜单和拖拽的区域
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

            // 检查是否需要显示右键菜单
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
    let mut list = column![project_directory_row(app, root, collapsed)].width(Length::Fill);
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
        list = list.push(render_dir(app, tree, String::new(), 1, root, filtering));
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
) -> Element<'a, Message> {
    let name = root
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(root);
    let selected = app.file_tree_selection.contains(root, root);
    let targeted = app.file_tree_drop_target.as_deref() == Some(root);
    let accent_icon = |icon| {
        themed_icon_svg(icon).style(|theme: &Theme, _| svg::Style {
            color: Some(theme.extended_palette().primary.strong.color),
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
            style.text_color = iced::theme::palette::readable(palette.background, palette.primary);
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

/// 构建 Git 变更文件列表
///
/// 根据 Git 仓库状态渲染已修改文件的树形结构视图。支持：
/// - 目录的展开/折叠
/// - 变更文件的点击查看
/// - 右键菜单
/// - 拖拽操作
///
/// # 参数
///
/// * `app` - 文件树只读投影，包含 Git 变更文件列表、展开状态等信息
///
/// # 返回值
///
/// 返回渲染好的变更文件列表 UI 元素
///
/// # 示例
///
/// ```ignore
/// let changes_element = build_changes_list(inputs);
/// ```
pub fn build_changes_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    build_changes_list_for(app, app.git_changed_files)
}

pub(crate) fn build_changes_list_for<'a>(
    app: FileTreeView<'a>,
    files: &[String],
) -> Element<'a, Message> {
    // 处理空列表情况
    if files.is_empty() {
        if app.git_changed_files_loading {
            // 显示加载中状态
            return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("加载中"))]
                .padding(10)
                .into();
        }
        // 显示无变更状态
        return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("无变更"))]
            .padding(10)
            .into();
    }

    /// 递归渲染变更目录节点
    ///
    /// 将变更文件树结构渲染为 UI 元素，包括目录项和文件项。
    /// 支持目录的展开/折叠、右键菜单、拖拽等交互。
    ///
    /// # 参数
    ///
    /// * `app` - 文件树只读投影
    /// * `node` - 当前要渲染的目录节点
    /// * `prefix` - 当前目录的相对路径前缀
    /// * `depth` - 当前目录的层级深度（用于缩进）
    /// * `project_root` - 项目根目录的绝对路径
    ///
    /// # 返回值
    ///
    /// 返回渲染好的目录内容 UI 元素
    fn render_dir<'a>(
        app: FileTreeView<'a>,
        node: DirNode,
        prefix: String,
        depth: usize,
        project_root: &'a str,
        filtering: bool,
    ) -> Element<'a, Message> {
        let mut col = column![].spacing(0).width(Length::Fill);

        // 遍历并渲染所有子目录
        for (name, child) in node.children.into_iter() {
            // 构建完整的相对路径
            let full = if prefix.is_empty() { name } else { format!("{}/{}", prefix, name) };
            // 变更列表使用 "chg:" 前缀作为展开状态的键
            let key = format!("chg:{}", full);
            // 检查当前目录是否处于展开状态
            let expanded = filtering || app.file_tree_expanded_set.contains(&key);
            let abs = std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&abs) {
                col = col.push(super::inline_rename::view(app, depth, true, expanded));
                if expanded {
                    col = col.push(render_dir(app, child, full, depth + 1, project_root, filtering));
                }
                continue;
            }
            let header_row = row_layout::content(
                depth,
                themed_icon_svg(row_layout::folder_icon(expanded)),
                text(full.split('/').next_back().unwrap_or(&full).to_string()).size(13),
            );
            // 构建可点击的目录按钮，点击时切换展开/折叠状态
            let header_btn = button(container(header_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press_maybe((!filtering).then_some(Message::Project(
                    message::ProjectMessage::ToggleTreeDir(key),
                )))
                .style(|theme, status| changes_row_button_style(theme, status, false))
                .width(Length::Fill);

            // 构建目录的绝对路径
            let abs_path =
                std::path::Path::new(project_root).join(&full).to_string_lossy().to_string();
            let abs_path_for_click = abs_path.clone();
            // 包装为支持右键菜单和拖拽的区域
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

            // 检查是否需要显示右键菜单（当前路径与菜单路径匹配）
            let item = if app.file_tree_menu_path.as_deref() == Some(&abs_path)
                && app.file_tree_menu_source.as_deref() == Some("changes-dir")
            {
                // 显示右键菜单覆盖层
                file_tree_menu_overlay(app, right_click, true)
            } else {
                right_click
            };

            col = col.push(item);
            // 如果目录已展开，递归渲染子目录内容
            if expanded {
                col = col.push(render_dir(app, child, full, depth + 1, project_root, filtering));
            }
        }

        // 遍历并渲染所有变更文件
        for rel in node.files.into_iter() {
            // 提取文件名（路径的最后一部分）
            let file_name = std::path::Path::new(&rel)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&rel)
                .to_string();
            let rename_path =
                std::path::Path::new(project_root).join(&rel).to_string_lossy().to_string();
            if app.file_tree_rename_path.as_deref() == Some(&rename_path) {
                col = col.push(super::inline_rename::view(app, depth, false, false));
                continue;
            }
            // 检查文件是否被选中（当前聚焦的变更文件）
            let selected = app.git_focused_file.as_deref() == Some(rel.as_str());
            // 构建文件行：缩进 + 文件图标 + 文件名
            let content_row = row_layout::content(
                depth,
                static_icon_svg(file_icon_for(&file_name)),
                text(file_name).size(13),
            );
            // 构建文件的绝对路径
            let abs = std::path::Path::new(project_root).join(&rel).to_string_lossy().to_string();
            let rel_for_open = rel.clone();
            // 构建可点击的文件按钮，点击时打开变更文件查看
            let btn = button(container(content_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::Project(message::ProjectMessage::OpenChangedFile(rel_for_open)))
                .style(move |theme, status| changes_row_button_style(theme, status, selected))
                .width(Length::Fill);

            let abs_for_click = abs.clone();
            // 包装为支持右键菜单和拖拽的区域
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

            // 检查是否需要显示右键菜单
            let item = if app.file_tree_menu_path.as_deref() == Some(&abs)
                && app.file_tree_menu_source.as_deref() == Some("changes-file")
            {
                file_tree_menu_overlay(app, right_click, false)
            } else {
                right_click
            };

            col = col.push(item);
        }

        col.into()
    }

    // 获取项目根路径
    let root = app.project_path.as_deref().unwrap_or("");
    // 初始化目录树根节点
    let mut tree = DirNode::default();
    // 将所有变更文件路径插入目录树
    let query = normalize_file_filter(app.file_filter);
    for f in files.iter().filter(|path| matches_file_filter(path, &query)) {
        insert_path(&mut tree, f);
    }

    if !query.is_empty() && tree.children.is_empty() && tree.files.is_empty() {
        return no_matching_files(app);
    }

    // 渲染变更文件树
    render_dir(app, tree, String::new(), 0, root, !query.is_empty())
}

fn no_matching_files(app: FileTreeView<'_>) -> Element<'_, Message> {
    container(text(I18n::new(app.desktop_locale).__("没有匹配的文件")).size(13))
        .padding(10)
        .into()
}
