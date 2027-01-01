use std::collections::{BTreeMap, BTreeSet, HashSet};

use iced::widget::{Space, button, column, container, row, svg, text, tooltip};
use iced::{Background, Color, Element, Font, Length, Theme};

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::tooltip::project_tooltip;

use super::{row_layout, tree_gutter};
use crate::icons::{file_name_icon_svg, themed_icon_svg};
use crate::menu::file_tree_menu_overlay;
use crate::model::{
    FileTreeViewport, TREE_ROW_HEIGHT, VirtualRowRange, VisibleTreeList, VisibleTreeRow,
    VisibleTreeRowKind, compute_virtual_row_range, flatten_changes_list, flatten_file_tree,
};
use crate::widgets::RightClickArea;
use crate::{FileTreeView, Message, ProjectMessage, message};

#[derive(Default)]
pub(super) struct DirNode {
    pub(super) children: BTreeMap<String, DirNode>,
    pub(super) files: Vec<String>,
}

#[cfg_attr(not(test), allow(dead_code))]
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

pub fn changed_tree_paths_set(files: &[String]) -> HashSet<String> {
    changed_tree_paths(files)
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
    let background =
        (selected || status == button::Status::Pressed).then(|| primary_background(theme, 0.10));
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

fn empty_tree_view(app: FileTreeView<'_>) -> Element<'_, Message> {
    column![
        text(desktop_i18n::I18n::new(app.desktop_locale).__("暂无文件"))
            .size(13)
            .color(Color::from_rgb(0.5, 0.5, 0.5)),
    ]
    .spacing(10)
    .padding(10)
    .align_x(iced::Alignment::Center)
    .into()
}

pub fn build_visible_file_tree(app: FileTreeView<'_>) -> VisibleTreeList {
    let Some(root) = app.project_path.as_deref().filter(|root| !root.is_empty()) else {
        return VisibleTreeList::default();
    };
    let fallback;
    let tree = match app.file_tree_model.filter(|tree| tree.has_entries()) {
        Some(tree) => tree,
        None => {
            fallback = crate::model::build_file_tree_model(root, app.file_index);
            &fallback
        }
    };
    let changed = changed_tree_paths(app.git_changed_files);
    let create_parent =
        app.file_tree_create.filter(|draft| draft.root == root).map(|draft| draft.parent.as_str());
    flatten_file_tree(
        root,
        tree,
        app.file_tree_expanded_set,
        app.collapsed_project_roots.contains(root),
        app.file_filter,
        &changed,
        create_parent,
        app.file_tree_rename_path.as_deref(),
    )
}

pub fn build_visible_changes_list(app: FileTreeView<'_>, files: &[String]) -> VisibleTreeList {
    let root = app.project_path.as_deref().unwrap_or("");
    flatten_changes_list(
        root,
        files,
        app.file_tree_expanded_set,
        app.file_filter,
        app.file_tree_rename_path.as_deref(),
    )
}

pub fn build_file_tree_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    let mut width = 0.0;
    file_tree_rows_virtualized(app, None, FileTreeViewport::new(0.0, f32::MAX), &mut width)
}

pub fn build_virtual_file_tree_list<'a>(
    app: FileTreeView<'a>,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
) -> Element<'a, Message> {
    build_virtual_file_tree_rows(app, visible, viewport).0
}

pub fn build_virtual_file_tree_rows<'a>(
    app: FileTreeView<'a>,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
) -> (Element<'a, Message>, VirtualRowRange) {
    build_virtual_file_tree_rows_with_height(app, visible, viewport, TREE_ROW_HEIGHT)
}

pub(crate) fn build_virtual_file_tree_rows_with_height<'a>(
    app: FileTreeView<'a>,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
    row_height: f32,
) -> (Element<'a, Message>, VirtualRowRange) {
    let Some(root) = app.project_path.as_deref().filter(|root| !root.is_empty()) else {
        return (
            empty_tree_view(app),
            VirtualRowRange {
                start: 0,
                end: 0,
                top_spacer_height: 0.0,
                bottom_spacer_height: 0.0,
                total_height: 0.0,
            },
        );
    };
    if visible.rows.is_empty() {
        return (
            empty_tree_view(app),
            VirtualRowRange {
                start: 0,
                end: 0,
                top_spacer_height: 0.0,
                bottom_spacer_height: 0.0,
                total_height: 0.0,
            },
        );
    }

    let range = compute_virtual_row_range(
        visible.rows.len(),
        if row_height > 0.0 { row_height } else { TREE_ROW_HEIGHT },
        viewport,
    );
    let mut col = column![].spacing(0).width(Length::Fill);
    if range.top_spacer_height > 0.0 {
        col = col.push(Space::new().height(Length::Fixed(range.top_spacer_height)));
    }
    for row in &visible.rows[range.start..range.end] {
        col = col.push(render_file_tree_row(app, root, row));
    }
    if range.bottom_spacer_height > 0.0 {
        col = col.push(Space::new().height(Length::Fixed(range.bottom_spacer_height)));
    }

    let root_expanded = visible
        .rows
        .first()
        .is_some_and(|row| row.kind == VisibleTreeRowKind::ProjectRoot && row.is_expanded);
    if root_expanded && !visible.has_tree_entries {
        if visible.filtering {
            col = col.push(no_matching_files(app));
        } else {
            col = col.push(tree_gutter::view(
                1,
                container(empty_tree_view(app))
                    .padding(iced::Padding::ZERO.left(row_layout::INDENT))
                    .into(),
            ));
        }
    }

    (col.into(), range)
}

#[allow(dead_code)]
pub(crate) fn file_tree_rows<'a>(app: FileTreeView<'a>, width: &mut f32) -> Element<'a, Message> {
    file_tree_rows_virtualized(app, None, FileTreeViewport::default(), width)
}

pub(crate) fn file_tree_rows_virtualized<'a>(
    app: FileTreeView<'a>,
    precomputed: Option<&VisibleTreeList>,
    viewport: FileTreeViewport,
    width: &mut f32,
) -> Element<'a, Message> {
    let owned;
    let visible = match precomputed {
        Some(list) => list,
        None => {
            owned = build_visible_file_tree(app);
            &owned
        }
    };
    *width = width.max(visible.max_estimated_width);
    build_virtual_file_tree_rows(app, visible, viewport).0
}

fn render_file_tree_row<'a>(
    app: FileTreeView<'a>,
    project_root: &'a str,
    row: &VisibleTreeRow,
) -> Element<'a, Message> {
    match row.kind {
        VisibleTreeRowKind::ProjectRoot => {
            project_directory_row(app, project_root, !row.is_expanded, row.git_changed)
        }
        VisibleTreeRowKind::CreateDraft => {
            if let Some(draft) = app.file_tree_create.filter(|draft| draft.root == project_root) {
                super::inline_rename::create_view(app, draft, row.depth)
            } else {
                Space::new().height(Length::Fixed(0.0)).into()
            }
        }
        VisibleTreeRowKind::Directory => render_file_tree_dir_row(app, project_root, row),
        VisibleTreeRowKind::File => render_file_tree_file_row(app, project_root, row),
    }
}

fn render_file_tree_dir_row<'a>(
    app: FileTreeView<'a>,
    project_root: &'a str,
    row: &VisibleTreeRow,
) -> Element<'a, Message> {
    let abs = row.abs_path.as_str();
    if app.file_tree_rename_path.as_deref() == Some(abs) {
        return super::inline_rename::view(app, row.depth, true, row.is_expanded);
    }

    let modified = row.git_changed;
    let mut folder = themed_icon_svg(row_layout::folder_icon(row.is_expanded));
    if modified {
        folder = folder.style(|theme, _| svg::Style { color: Some(change_color(theme)) });
    }
    let header_row = row_layout::content(
        row.depth,
        folder,
        text(row.display_name.clone()).size(13).wrapping(text::Wrapping::None),
    );
    let targeted = app.file_tree_drop_target.as_deref() == Some(abs);
    let selected = app.file_tree_selection.contains(project_root, abs);
    let header_btn = button(container(header_row).width(Length::Fill))
        .padding(row_layout::ROW_PADDING)
        .on_press(Message::None)
        .style(move |theme, status| {
            let mut style = if selected && !targeted {
                tree_file_button_style(theme, status, true)
            } else {
                file_tree_drop_directory_style(theme, status, targeted)
            };
            if modified {
                style.text_color = change_color(theme);
            }
            style
        })
        .width(Length::Fill);

    let abs_path = row.abs_path.clone();
    let abs_path_for_click = abs_path.clone();
    let abs_path_for_select = abs_path.clone();
    let abs_path_for_drop = abs_path.clone();
    let right_click = Element::new(
        RightClickArea::new(
            tree_gutter::view(row.depth, header_btn.into()),
            Box::new(move |pos| {
                Message::Project(ProjectMessage::FileTreeRightClicked(
                    abs_path_for_click.clone(),
                    "tree-dir".to_string(),
                    pos.x,
                    pos.y,
                ))
            }),
            (app.drag_enabled).then(|| {
                Message::Project(ProjectMessage::FileTreeInternalDragStart {
                    project_path: project_root.to_string(),
                    source_path: abs_path.clone(),
                })
            }),
            (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
        )
        .on_select(move |modifiers| {
            Message::Project(ProjectMessage::FileTreeSelected {
                project_path: project_root.to_string(),
                path: abs_path_for_select.clone(),
                directory: true,
                modifiers,
            })
        })
        .for_row("tree-dir", abs_path)
        .on_drag_cancel(Message::Project(ProjectMessage::FileTreeDragCancel)),
    );

    let right_click = directory_drop_area(app, right_click, abs_path_for_drop);

    if app.file_tree_menu_path.as_deref() == Some(abs)
        && app.file_tree_menu_source.as_deref() == Some("tree-dir")
    {
        file_tree_menu_overlay(app, right_click, true)
    } else {
        right_click
    }
}

fn render_file_tree_file_row<'a>(
    app: FileTreeView<'a>,
    project_root: &'a str,
    row: &VisibleTreeRow,
) -> Element<'a, Message> {
    let abs = row.abs_path.as_str();
    if app.file_tree_rename_path.as_deref() == Some(abs) {
        return super::inline_rename::view(app, row.depth, false, false);
    }

    let selected = app.file_tree_selection.contains(project_root, abs);
    let modified = row.git_changed;
    let content_row = row_layout::content(
        row.depth,
        file_name_icon_svg(&row.display_name),
        text(row.display_name.clone()).size(13).wrapping(text::Wrapping::None),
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

    let abs_owned = row.abs_path.clone();
    let abs_for_right_click = abs_owned.clone();
    let abs_for_select = abs_owned.clone();
    let right_click = Element::new(
        RightClickArea::new(
            tree_gutter::view(row.depth, btn.into()),
            Box::new(move |pos| {
                Message::Project(ProjectMessage::FileTreeRightClicked(
                    abs_for_right_click.clone(),
                    "tree-file".to_string(),
                    pos.x,
                    pos.y,
                ))
            }),
            (app.drag_enabled).then(|| {
                Message::Project(ProjectMessage::FileTreeInternalDragStart {
                    project_path: project_root.to_string(),
                    source_path: abs_owned.clone(),
                })
            }),
            (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
        )
        .on_select(move |modifiers| {
            Message::Project(ProjectMessage::FileTreeSelected {
                project_path: project_root.to_string(),
                path: abs_for_select.clone(),
                directory: false,
                modifiers,
            })
        })
        .for_row("tree-file", abs_owned)
        .on_drag_cancel(Message::Project(ProjectMessage::FileTreeDragCancel)),
    );

    let item = if app.file_tree_menu_path.as_deref() == Some(abs)
        && app.file_tree_menu_source.as_deref() == Some("tree-file")
    {
        file_tree_menu_overlay(app, right_click, false)
    } else {
        right_click
    };

    container(item).width(Length::Fill).id(crate::reveal::row_id(abs)).into()
}

fn project_directory_row<'a>(
    app: FileTreeView<'a>,
    root: &'a str,
    collapsed: bool,
    modified: bool,
) -> Element<'a, Message> {
    let name = root
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(root);
    let selected = app.file_tree_selection.contains(root, root);
    let targeted = app.file_tree_drop_target.as_deref() == Some(root);
    let modified = modified || !app.git_changed_files.is_empty();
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
            .width(Length::Fill)
            .size(13)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
            .shaping(text::Shaping::Advanced)
            .wrapping(text::Wrapping::None),
    );
    let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    let content = row![label, accent_icon(chevron)]
        .width(Length::Fill)
        .spacing(4)
        .align_y(iced::Alignment::Center);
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
    let mut width = 0.0;
    build_changes_list_virtualized(
        app,
        app.git_changed_files,
        None,
        FileTreeViewport::new(0.0, f32::MAX),
        &mut width,
    )
}

pub fn build_virtual_changes_list<'a>(
    app: FileTreeView<'a>,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
) -> Element<'a, Message> {
    build_virtual_changes_rows(
        app,
        visible.rows.is_empty() && !visible.filtering,
        visible,
        viewport,
    )
    .0
}

pub fn build_virtual_changes_rows<'a>(
    app: FileTreeView<'a>,
    files_empty: bool,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
) -> (Element<'a, Message>, VirtualRowRange) {
    build_virtual_changes_rows_with_height(app, files_empty, visible, viewport, TREE_ROW_HEIGHT)
}

pub(crate) fn build_virtual_changes_rows_with_height<'a>(
    app: FileTreeView<'a>,
    files_empty: bool,
    visible: &VisibleTreeList,
    viewport: FileTreeViewport,
    row_height: f32,
) -> (Element<'a, Message>, VirtualRowRange) {
    let empty_range = VirtualRowRange {
        start: 0,
        end: 0,
        top_spacer_height: 0.0,
        bottom_spacer_height: 0.0,
        total_height: 0.0,
    };
    if files_empty {
        if app.git_changed_files_loading {
            return (
                column![text(desktop_i18n::I18n::new(app.desktop_locale).__("加载中"))]
                    .padding(10)
                    .into(),
                empty_range,
            );
        }
        return (
            column![text(desktop_i18n::I18n::new(app.desktop_locale).__("无变更"))]
                .padding(10)
                .into(),
            empty_range,
        );
    }

    if visible.filtering && visible.rows.is_empty() {
        return (no_matching_files(app), empty_range);
    }

    if visible.rows.is_empty() {
        return (column![].spacing(0).width(Length::Fill).into(), empty_range);
    }

    let range = compute_virtual_row_range(
        visible.rows.len(),
        if row_height > 0.0 { row_height } else { TREE_ROW_HEIGHT },
        viewport,
    );
    let mut col = column![].spacing(0).width(Length::Fill);
    if range.top_spacer_height > 0.0 {
        col = col.push(Space::new().height(Length::Fixed(range.top_spacer_height)));
    }
    for row in &visible.rows[range.start..range.end] {
        col = col.push(render_changes_row(app, row, visible.filtering));
    }
    if range.bottom_spacer_height > 0.0 {
        col = col.push(Space::new().height(Length::Fixed(range.bottom_spacer_height)));
    }
    (col.into(), range)
}

#[allow(dead_code)]
pub(crate) fn build_changes_list_for<'a>(
    app: FileTreeView<'a>,
    files: &[String],
    width: &mut f32,
) -> Element<'a, Message> {
    build_changes_list_virtualized(app, files, None, FileTreeViewport::default(), width)
}

pub(crate) fn build_changes_list_virtualized<'a>(
    app: FileTreeView<'a>,
    files: &[String],
    precomputed: Option<&VisibleTreeList>,
    viewport: FileTreeViewport,
    width: &mut f32,
) -> Element<'a, Message> {
    if files.is_empty() {
        return build_virtual_changes_rows(app, true, &VisibleTreeList::default(), viewport).0;
    }
    let owned;
    let visible = match precomputed {
        Some(list) => list,
        None => {
            owned = build_visible_changes_list(app, files);
            &owned
        }
    };
    *width = width.max(visible.max_estimated_width);
    build_virtual_changes_rows(app, false, visible, viewport).0
}

fn render_changes_row<'a>(
    app: FileTreeView<'a>,
    row: &VisibleTreeRow,
    filtering: bool,
) -> Element<'a, Message> {
    let abs = row.abs_path.as_str();
    match row.kind {
        VisibleTreeRowKind::Directory => {
            if app.file_tree_rename_path.as_deref() == Some(abs) {
                return super::inline_rename::view(app, row.depth, true, row.is_expanded);
            }
            let header_row = row_layout::content(
                row.depth,
                themed_icon_svg(row_layout::folder_icon(row.is_expanded)),
                text(row.display_name.clone()).size(13).wrapping(text::Wrapping::None),
            );
            let header_btn = button(container(header_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press_maybe((!filtering).then_some(Message::Project(
                    message::ProjectMessage::ToggleTreeDir(row.expand_key.clone()),
                )))
                .style(|theme, status| changes_row_button_style(theme, status, false))
                .width(Length::Fill);

            let abs_path = row.abs_path.clone();
            let abs_path_for_click = abs_path.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(row.depth, header_btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_path_for_click.clone(),
                            "changes-dir".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| {
                        Message::Project(ProjectMessage::FileTreeDragStart(abs_path.clone(), None))
                    }),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .for_row("changes-dir", abs_path),
            );

            if app.file_tree_menu_path.as_deref() == Some(abs)
                && app.file_tree_menu_source.as_deref() == Some("changes-dir")
            {
                file_tree_menu_overlay(app, right_click, true)
            } else {
                right_click
            }
        }
        VisibleTreeRowKind::File => {
            if app.file_tree_rename_path.as_deref() == Some(abs) {
                return super::inline_rename::view(app, row.depth, false, false);
            }
            let selected = app.git_focused_file.as_deref() == Some(row.rel_path.as_str());
            let content_row = row_layout::content(
                row.depth,
                file_name_icon_svg(&row.display_name),
                text(row.display_name.clone()).size(13).wrapping(text::Wrapping::None),
            );
            let btn = button(container(content_row).width(Length::Fill))
                .padding(row_layout::ROW_PADDING)
                .on_press(Message::Project(message::ProjectMessage::OpenChangedFile(
                    row.rel_path.clone(),
                )))
                .style(move |theme, status| changes_row_button_style(theme, status, selected))
                .width(Length::Fill);

            let abs_owned = row.abs_path.clone();
            let abs_for_click = abs_owned.clone();
            let right_click = Element::new(
                RightClickArea::new(
                    tree_gutter::view(row.depth, btn.into()),
                    Box::new(move |pos| {
                        Message::Project(ProjectMessage::FileTreeRightClicked(
                            abs_for_click.clone(),
                            "changes-file".to_string(),
                            pos.x,
                            pos.y,
                        ))
                    }),
                    (app.drag_enabled).then(|| {
                        Message::Project(ProjectMessage::FileTreeDragStart(abs_owned.clone(), None))
                    }),
                    (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
                )
                .for_row("changes-file", abs_owned),
            );

            let item = if app.file_tree_menu_path.as_deref() == Some(abs)
                && app.file_tree_menu_source.as_deref() == Some("changes-file")
            {
                file_tree_menu_overlay(app, right_click, false)
            } else {
                right_click
            };

            container(item).width(Length::Fill).id(crate::reveal::row_id(&row.rel_path)).into()
        }
        VisibleTreeRowKind::ProjectRoot | VisibleTreeRowKind::CreateDraft => {
            Space::new().height(Length::Fixed(0.0)).into()
        }
    }
}

fn no_matching_files(app: FileTreeView<'_>) -> Element<'_, Message> {
    container(text(I18n::new(app.desktop_locale).__("没有匹配的文件")).size(13)).padding(10).into()
}
