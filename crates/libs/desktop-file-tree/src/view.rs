use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Scrollable, button, column, container, responsive, row, scrollable, stack, text};
use iced::{Background, Color, Element, Length, Padding, Theme};

use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::spinner_frame;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, icon_btn, settings_text_input,
};
use crate::{FileTreeView, Message, message};
use desktop_assets::assets::Icon;
use crate::{icons, tree_list, find_results};
use crate::widgets::RightClickArea;

const FILE_MANAGER_MODE_ICON_SIZE: f32 = 12.0;
const FILE_MANAGER_REFRESH_BUTTON_SIZE: f32 = 24.0;
pub(crate) const FILE_MANAGER_SEARCH_ICON_SIZE: f32 = 14.0;
const FILE_MANAGER_SEARCH_BUTTON_SIZE: f32 = 28.0;
pub(crate) const FILE_MANAGER_SEARCH_TAB_WIDTH: f32 = 36.0;
pub(crate) const FILE_MANAGER_MODE_BAR_HEIGHT: f32 = 30.0;

pub fn view(app: FileTreeView<'_>) -> Element<'_, Message> {
    if app.project_path.is_none() {
        column![text(desktop_i18n::I18n::new(app.desktop_locale).__("未打开项目"))].into()
    } else {
        scroll_file_rows(app, None, true)
    }
}

fn scroll_file_rows<'a>(
    app: FileTreeView<'a>,
    changes: Option<&'a [String]>,
    drag_targets: bool,
) -> Element<'a, Message> {
    responsive(move |size| {
        // Both axes overlay the content. Leave 4px for each bar and 3px of clearance.
        const GUTTER: f32 = 7.0;
        let mut width = 0.0;
        let rows = if let Some(files) = changes {
            tree_list::build_changes_list_for(app, files, &mut width)
        } else {
            tree_list::file_tree_rows(app, &mut width)
        };
        let content = container(rows)
            .width(size.width.max(width.ceil() + 2.0 * GUTTER))
            .padding(Padding::ZERO.left(GUTTER).right(GUTTER).bottom(GUTTER));
        let bar = || Scrollbar::new().width(4).scroller_width(4);
        let mut scroll = scrollable(content)
            .direction(Direction::Both { vertical: bar(), horizontal: bar() })
            .width(Length::Fill)
            .height(Length::Fill);
        if let Some(root) = app.project_path.as_deref() {
            scroll = scroll.id(crate::reveal::scroll_id(root));
        }
        scroll_surface(scroll, drag_targets)
    }).into()
}

pub(crate) fn scroll_tree<'a>(content: Element<'a, Message>, file_tree: bool, root: Option<&str>) -> Element<'a, Message> {
    let scroll = scrollable(content)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill);
    let scroll = if let Some(root) = root { scroll.id(crate::reveal::scroll_id(root)) } else { scroll };
    scroll_surface(scroll, file_tree)
}

pub(crate) fn scroll_surface(scroll: Scrollable<'_, Message>, drag_targets: bool) -> Element<'_, Message> {
    let mut surface = RightClickArea::new(scroll.into(), Box::new(|_| Message::None), None, None)
        .track_window_cursor();
    if drag_targets {
        surface = surface.file_tree_surface(
            Message::Project(message::ProjectMessage::FileTreeDropTargetChanged(None)),
            Message::Project(message::ProjectMessage::FileTreeDragCancel),
        );
    }
    Element::new(surface)
}

pub fn view_file_manager(app: FileTreeView<'_>) -> Element<'_, Message> {
    view_file_manager_with_changes(app, app.git_changed_files)
}

pub fn view_file_manager_with_changes<'a>(
    app: FileTreeView<'a>,
    changes: &'a [String],
) -> Element<'a, Message> {
    if app.project_path.is_none() {
        return column![text(desktop_i18n::I18n::new(app.desktop_locale).__("未打开项目"))]
            .into();
    }

    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let refresh_content = |refreshing: bool| {
        if refreshing {
            container(text(spinner_frame(app.file_manager_refresh_frame)).size(13))
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
        } else {
            container(icons::themed_icon_svg(Icon::ArrowRepeat))
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
        }
    };

    let segment_style = |active: bool| {
        move |theme: &Theme| {
            let p = theme.palette().primary;
            let background = if active {
                Some(Background::Color(Color::from_rgba(p.r, p.g, p.b, 0.10)))
            } else {
                None
            };

            iced::widget::container::Style {
                background,
                text_color: Some(theme.palette().text),
                border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 6.0.into() },
                ..Default::default()
            }
        }
    };

    let refresh_button = |message: Message, refreshing: bool| {
        button(
            container(refresh_content(refreshing))
                .width(Length::Fixed(FILE_MANAGER_REFRESH_BUTTON_SIZE))
                .height(Length::Fixed(FILE_MANAGER_REFRESH_BUTTON_SIZE))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press_maybe((!refreshing).then_some(message))
        .padding(0)
        .style(button::text)
    };

    let mode_button = |icon, label: String, hint: String, changes| {
        let label_width = label.chars().map(|c| if c.is_ascii() { 8.0 } else { 13.0 }).sum::<f32>();
        let content = responsive(move |size| {
            let icon = icons::themed_icon_svg(icon)
                .width(FILE_MANAGER_MODE_ICON_SIZE)
                .height(FILE_MANAGER_MODE_ICON_SIZE);
            let mut content = row![icon].spacing(4).align_y(iced::Alignment::Center);
            if size.width >= FILE_MANAGER_MODE_ICON_SIZE + 4.0 + label_width {
                content = content.push(SingleLineLabel::new(label.clone(), 13.0).shrink());
            }
            container(content).center(Length::Fill).into()
        });
        Tooltip::new(
            button(content)
                .on_press(Message::Project(message::ProjectMessage::FileManagerShowChanges(changes)))
                .style(button::text)
                .padding([0, 2])
                .height(FILE_MANAGER_MODE_BAR_HEIGHT)
                .width(Length::Fill),
            text(hint).size(12),
            TooltipPosition::Bottom,
        )
        .gap(6)
        .padding(7)
        .style(tooltip_dark_style)
    };

    let changes_count = changes.len();
    let count_label = i18n.format("%u 更改", &[changes_count.into()]).expect("valid changes template");
    let changes_label = if changes_count > 0 {
        count_label.clone()
    } else {
        i18n.__("更改").to_owned()
    };
    let changes_hint = i18n.format("切换到更改（%s）", &[count_label.as_str().into()])
        .expect("valid changes tooltip template");
    let changes_btn = mode_button(Icon::GitBranch, changes_label, changes_hint, true);
    let files_btn = mode_button(
        Icon::Pencil,
        i18n.__("全部文件").to_owned(),
        i18n.__("切换到全部文件").to_owned(),
        false,
    );

    let searching = app.active_find_results_tab_id.is_some();
    let search_btn = button(
        container(
            icons::themed_icon_svg(Icon::Search)
                .width(Length::Fixed(FILE_MANAGER_SEARCH_ICON_SIZE))
                .height(Length::Fixed(FILE_MANAGER_SEARCH_ICON_SIZE)),
        )
        .width(Length::Fixed(FILE_MANAGER_SEARCH_BUTTON_SIZE))
        .height(Length::Fixed(FILE_MANAGER_SEARCH_BUTTON_SIZE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(Message::Project(file_manager_search_message(app)))
    .padding(0)
    .style(button::text);
    let search_btn = Tooltip::new(
        search_btn,
        text(i18n.__("搜索")).size(12),
        TooltipPosition::Bottom,
    )
    .gap(6)
    .padding(7)
    .style(tooltip_dark_style);

    let header = row![
        container(changes_btn)
            .width(Length::Fill)
            .style(segment_style(app.file_manager_show_changes && !searching)),
        container(files_btn)
            .width(Length::Fill)
            .style(segment_style(!app.file_manager_show_changes && !searching)),
        container(search_btn)
            .width(Length::Fixed(FILE_MANAGER_SEARCH_TAB_WIDTH))
            .height(Length::Fixed(FILE_MANAGER_MODE_BAR_HEIGHT))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(segment_style(searching))
    ]
    .spacing(4)
    .width(Length::Fill)
    .height(Length::Fixed(FILE_MANAGER_MODE_BAR_HEIGHT))
    .align_y(iced::Alignment::Center)
    .padding([0, 5]);

    let list_content = if app.active_find_results_tab_id.is_some() {
        find_results::build_find_results_list(app)
    } else if app.file_manager_show_changes {
        scroll_file_rows(app, Some(changes), false)
    } else {
        scroll_file_rows(app, None, app.drag_enabled)
    };

    let content = container(list_content).width(Length::Fill).height(Length::Fill);

    let results_tabs = (searching && !app.find_results_tabs.is_empty())
        .then(|| find_results::build_find_results_tabs(app));

    let filter = (!searching).then(|| {
        let refresh = if app.file_manager_show_changes {
            refresh_button(
                Message::Project(message::ProjectMessage::FileManagerRefreshChanges),
                app.file_manager_changes_refreshing,
            )
        } else {
            refresh_button(
                Message::Project(message::ProjectMessage::FileManagerRefreshFileTree),
                app.file_manager_file_tree_refreshing,
            )
        };
        row![file_filter_input(app), refresh]
            .align_y(iced::Alignment::Center)
            .spacing(4)
            .padding([2, 7])
    });
    let base: Element<'_, Message> = column![header, filter, results_tabs, content]
        .spacing(2)
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    base
}

fn file_filter_input(app: FileTreeView<'_>) -> Element<'_, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let changed = |value| Message::Project(message::ProjectMessage::FileManagerFilterChanged(value));
    let input = settings_text_input(i18n.__("筛选文件..."), app.file_filter)
        .width(Length::Fill)
        .size(SETTINGS_CONTROL_TEXT_SIZE - 1.0)
        .padding(Padding::from(SETTINGS_CONTROL_PADDING)
            .top(5.0).bottom(5.0).left(25.0).right(30.0))
        .on_input(changed);
    let icon = container(icons::themed_icon_svg(Icon::Search).width(12).height(12))
        .padding(Padding::ZERO.left(8.0))
        .center_y(Length::Fill);
    let mut field = stack![input, icon].width(Length::Fill);
    if !app.file_filter.is_empty() {
        let clear = icon_btn(Icon::X, i18n.__("清空"), Some(changed(String::new())));
        field = field.push(container(clear)
            .align_right(Length::Fill)
            .center_y(Length::Fill)
            .padding([0, 2]));
    }
    field.into()
}

fn file_manager_search_message(app: FileTreeView<'_>) -> message::ProjectMessage {
    app.active_find_results_tab_id
        .as_ref()
        .filter(|active_id| {
            app.find_results_tabs.iter().any(|tab| tab.id.as_str() == active_id.as_str())
        })
        .cloned()
        .or_else(|| app.find_results_tabs.last().map(|tab| tab.id.clone()))
        .map(message::ProjectMessage::FileTreeFindTabSelected)
        .unwrap_or(message::ProjectMessage::FileTreeFindInProject)
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
