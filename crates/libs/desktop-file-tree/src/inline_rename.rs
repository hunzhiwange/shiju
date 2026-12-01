//! 文件树原位新建和重命名，保留图标和层级。
use iced::widget::{container, text_input};
use iced::{Background, Color, Element, Length, Theme};

use super::icons::{file_icon_for, static_icon_svg, themed_icon_svg};
use super::{row_layout, tree_gutter};
use crate::ProjectMessage;
use crate::{FileTreeView, Message};
use desktop_ui_controls::system_settings_common::{settings_text_input, settings_text_input_style};
use vw_api_file::file::FileNodeKind;

pub const INPUT_ID: &str = "file-tree-inline-rename";
pub const CREATE_INPUT_ID: &str = "file-tree-inline-create";

#[derive(Debug)]
pub struct CreateDraft {
    pub root: String,
    pub parent: String,
    pub kind: FileNodeKind,
    pub name: String,
}

pub(crate) fn create_view<'a>(
    app: FileTreeView<'a>,
    draft: &'a CreateDraft,
    depth: usize,
) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let (icon, placeholder) = match draft.kind {
        FileNodeKind::Directory => (themed_icon_svg(row_layout::folder_icon(false)), "文件夹名称"),
        FileNodeKind::File => (static_icon_svg(file_icon_for(&draft.name)), "文件名称"),
    };
    let content =
        row_layout::content(
            depth,
            icon,
            settings_text_input(i18n.__(placeholder), &draft.name)
                // 保持原位输入与相邻文件行的字号、行高一致。
                .padding(0)
                .size(13)
                .style(input_style)
                .id(CREATE_INPUT_ID)
                .on_input_maybe((!app.file_tree_operation_in_progress).then_some(|name| {
                    Message::Project(ProjectMessage::FileTreeCreateChanged(name))
                }))
                .on_submit(Message::Project(ProjectMessage::FileTreeCreateSave))
                .width(Length::Fill),
        );
    tree_gutter::view(
        depth,
        container(content)
            .padding(row_layout::ROW_PADDING)
            .width(Length::Fill)
            .style(|theme: &Theme| container::Style {
                border: iced::Border {
                    color: theme.palette().primary,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            })
            .into(),
    )
}

pub fn selection_end(name: &str, directory: bool) -> usize {
    let selected = if directory {
        name
    } else {
        std::path::Path::new(name).file_stem().and_then(|stem| stem.to_str()).unwrap_or(name)
    };
    text_input::Value::new(selected).len()
}

fn input_style(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let mut style = settings_text_input_style(theme, status);
    style.background = Background::Color(Color::TRANSPARENT);
    style.border = iced::Border::default();
    style
}

pub fn view(
    app: FileTreeView<'_>,
    depth: usize,
    directory: bool,
    expanded: bool,
) -> Element<'_, Message> {
    let icon = if directory {
        themed_icon_svg(row_layout::folder_icon(expanded))
    } else {
        static_icon_svg(file_icon_for(app.file_tree_rename_value))
    };
    let content = row_layout::content(
        depth,
        icon,
        settings_text_input("", app.file_tree_rename_value)
            // 行内编辑沿用文件名字号与行高，不使用表单控件的额外留白。
            .padding(0)
            .size(13)
            .style(input_style)
            .id(INPUT_ID)
            .on_input(|value| Message::Project(ProjectMessage::FileTreeRenameChanged(value)))
            .on_submit(Message::Project(ProjectMessage::FileTreeRenameSave))
            .width(Length::Fill),
    );
    tree_gutter::view(
        depth,
        container(content).padding(row_layout::ROW_PADDING).width(Length::Fill).into(),
    )
}

#[cfg(test)]
#[path = "inline_rename_tests.rs"]
mod inline_rename_tests;
