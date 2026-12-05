//! 输入面板局部组件。
//!
//! 本模块负责输入区附件、文件搜索或图标展示相关的可复用逻辑。

use iced::widget::svg;
/// 重新导出 use iced::widget::{button, column, container, row, scrollable, text}，让上层模块通过稳定路径访问。
use iced::widget::{button, column, container, row, scrollable, text};
/// 重新导出 use iced::{Background, Border, Color, Element, Length, Theme}，让上层模块通过稳定路径访问。
use iced::{Element, Length, Theme};

use super::slice_message::Message;
use super::suggestions::FILE_SEARCH_LIMIT;
/// 重新导出 use desktop_assets::assets::{self, Icon}，让上层模块通过稳定路径访问。
use desktop_assets::assets::{self, Icon};

pub fn highlighted_file_search_query(query: &str) -> String {
    format!("@{}", query.trim().replace('\\', "/"))
}

pub fn display_file_search_path(path: &str, project_root: Option<&str>) -> String {
    if let Some(project_root) = project_root {
        std::path::Path::new(path)
            .strip_prefix(project_root)
            .ok()
            .and_then(|path| path.to_str())
            .unwrap_or(path)
            .replace('\\', "/")
    } else {
        path.replace('\\', "/")
    }
}

pub fn empty_file_search_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.extended_palette().secondary.base.text) }
}

pub fn file_search_icon_style(theme: &Theme, _status: svg::Status) -> svg::Style {
    svg::Style { color: Some(theme.palette().text.scale_alpha(0.65)) }
}

pub use super::styles::selectable_list_button_style as file_search_entry_style;

pub fn file_search_query_text_style(theme: &Theme) -> iced::widget::text::Style {
    iced::widget::text::Style { color: Some(theme.palette().primary) }
}

pub use super::styles::popover_style as file_search_overlay_style;

/// 构建或定位 file search overlay，用于把浮层稳定附着到目标控件。
///
/// # 参数
///
/// 参数沿用调用点中的应用状态、工具输入或渲染上下文，不在这里扩大权限或补造状态。
///
/// # 返回值
///
/// 返回值是 Iced `Element`，调用方继续组合到当前界面树中。
///
/// # 错误处理
///
/// 本函数不吞掉底层错误；没有显式错误通道时，会用空集合、`None` 或现有 UI 状态表达不可用结果。
pub fn file_search_overlay(
    i18n: desktop_i18n::I18n,
    files: Option<&[FileSearchEntry<'_>]>,
    query: &str,
    project_root: Option<&str>,
    selected_index: usize,
    scroll_id: iced::widget::Id,
) -> Element<'static, Message> {
    let highlighted_query = highlighted_file_search_query(query);

    let mut list = column![].spacing(4);

    if let Some(files) = files.filter(|files| !files.is_empty()) {
        for (i, entry) in files.iter().take(FILE_SEARCH_LIMIT).enumerate() {
            let path = &entry.path;
            let display_path = display_file_search_path(path, project_root);

            let icon = if entry.is_dir { Icon::FolderOpen } else { Icon::FileText };
            let icon_svg = svg::Svg::<iced::Theme>::new(assets::get_icon(icon))
                .width(Length::Fixed(14.0))
                .height(Length::Fixed(14.0))
                .style(file_search_icon_style);

            let row_content = row![icon_svg, text(display_path).size(13)]
                .spacing(8)
                .align_y(iced::alignment::Vertical::Center);

            let selected = i == selected_index;
            let btn = button(row_content)
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |theme: &Theme, status| {
                    file_search_entry_style(theme, status, selected)
                })
                .on_press(Message::FileSearchSelect(path.to_string()));

            list = list.push(btn);
        }
    } else {
        let status = if files.is_none() {
            i18n.__("搜索中...")
        } else {
            i18n.__("没有匹配的文件")
        };
        list = list.push(text(status).size(13).style(empty_file_search_text_style));
    }

    container(
        column![
            container(text(highlighted_query).size(12).style(file_search_query_text_style))
                .padding([2, 2]),
            scrollable(container(list).padding([0, 7]))
                .id(scroll_id)
                .height(Length::Fixed(320.0))
                .direction(iced::widget::scrollable::Direction::Vertical(
                    iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4)
                ))
        ]
        .spacing(6),
    )
    .padding([6, 8])
    .width(Length::Fixed(320.0))
    .style(file_search_overlay_style)
    .into()
}

/// 搜索缓存的只读展示投影。
pub struct FileSearchEntry<'a> {
    pub path: &'a str,
    pub is_dir: bool,
}
