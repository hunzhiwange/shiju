use iced::widget::svg;
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Element, Length, Theme};

use super::slice_message::Message;
use super::suggestions::FILE_SEARCH_LIMIT;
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

    menu_frame(highlighted_query, scroll_id, list)
}

use desktop_session::message::chat::input::popovers::MentionChoice;

pub struct MenuRow {
    pub icon: Option<Icon>,
    pub label: String,
    pub detail: Option<String>,
    pub choice: Option<MentionChoice>,
}

pub fn mention_overlay<M: Clone + 'static>(
    rows: Vec<MenuRow>,
    query: &str,
    selected: usize,
    scroll_id: iced::widget::Id,
    map: impl Fn(MentionChoice) -> M,
) -> Element<'static, M> {
    let mut list = column![].spacing(4);
    let mut index = 0;
    for item in rows {
        let Some(icon) = item.icon else {
            list = list.push(text(item.label).size(12).style(file_search_query_text_style));
            continue;
        };
        let mut lines = column![text(item.label).size(13)].spacing(2).width(Length::Fill);
        if let Some(detail) = item.detail {
            lines = lines.push(
                text(detail)
                    .size(11)
                    .style(desktop_ui_controls::system_settings_common::settings_muted_text_style),
            );
        }
        let content = row![
            svg::Svg::<Theme>::new(assets::get_icon(icon))
                .width(16)
                .height(16)
                .style(file_search_icon_style),
            lines,
        ]
        .spacing(8)
        .align_y(iced::alignment::Vertical::Center);
        let active = item.choice.is_some() && selected == index;
        index += usize::from(item.choice.is_some());
        list = list.push(
            button(content)
                .width(Length::Fill)
                .padding([6, 10])
                .style(move |theme, status| file_search_entry_style(theme, status, active))
                .on_press_maybe(item.choice.map(&map)),
        );
    }
    menu_frame(highlighted_file_search_query(query), scroll_id, list)
}

fn menu_frame<M: 'static>(
    highlighted_query: String,
    scroll_id: iced::widget::Id,
    list: iced::widget::Column<'static, M>,
) -> Element<'static, M> {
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

pub struct FileSearchEntry<'a> {
    pub path: &'a str,
    pub is_dir: bool,
}
