//! 文件搜索结果组件
//!
//! 该模块提供文件内容搜索功能的 UI 组件，包括搜索控件和结果列表。
//! 用户可以在项目范围内搜索关键字，并查看所有匹配结果。
//!
//! 主要功能：
//! - 高级搜索选项：区分大小写、全词匹配、正则表达式
//! - 搜索结果预览：高亮显示匹配内容
//! - 上下文菜单：右键点击结果项可打开文件菜单
//!
//! # 组件结构
//!
//! - [`build_find_results_list`][]: 构建搜索结果列表，包含搜索控件和匹配项列表

use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{
    Space, button, column, container, rich_text, row, scrollable, span, text, text_editor, text_input,
};
use iced::{Background, Color, Element, Font, Length, Theme};

use desktop_assets::assets::Icon;
use crate::icons::{file_name_icon_svg, themed_icon_svg};
use crate::menu::file_tree_menu_overlay;
use crate::widgets::RightClickArea;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::system_settings_common::{primary_action_btn_style, rounded_action_btn_style};
use crate::ProjectMessage;
use crate::state::{FindInFolderMatch, ReplaceAction, ReplaceState, find_results_page_bounds};
use crate::{FileTreeView, Message};

/// 搜索匹配高亮样式枚举
///
/// 定义搜索结果中匹配文本的高亮显示风格，参考 VSCode 的两种常见高亮配色。
#[derive(Clone, Copy)]
#[allow(dead_code)]
enum FindMatchHighlightStyle {
    /// VSCode 风格的黄色高亮
    /// - 深色主题：金黄色半透明
    /// - 浅色主题：淡黄色半透明
    VscodeYellow,
    /// VSCode 风格的蓝色高亮
    /// - 深色主题：天蓝色半透明
    /// - 浅色主题：淡蓝色半透明
    VscodeBlue,
}

/// 当前使用的高亮样式
const FIND_MATCH_HIGHLIGHT_STYLE: FindMatchHighlightStyle = FindMatchHighlightStyle::VscodeYellow;

/// 搜索结果数量上限
///
/// 为避免性能问题，当搜索结果达到此数量时将停止继续搜索。
const FIND_RESULTS_LIMIT: usize = 3000;
pub const FIND_RESULTS_SCROLLBAR_GUTTER: f32 = 10.0;
pub const FIND_RESULTS_TAB_HEIGHT: f32 = 30.0;
pub const FIND_RESULT_ITEM_ICON_SIZE: f32 = 14.0 * 2.0 / 3.0;

#[cfg(target_os = "macos")]
pub const FIND_CASE_SHORTCUT: &str = "⌥⌘C";
#[cfg(not(target_os = "macos"))]
pub const FIND_CASE_SHORTCUT: &str = "Ctrl+Alt+C";
#[cfg(target_os = "macos")]
pub const FIND_WHOLE_WORD_SHORTCUT: &str = "⌥⌘W";
#[cfg(not(target_os = "macos"))]
pub const FIND_WHOLE_WORD_SHORTCUT: &str = "Ctrl+Alt+W";
#[cfg(target_os = "macos")]
pub const FIND_REGEX_SHORTCUT: &str = "⌥⌘X";
#[cfg(not(target_os = "macos"))]
pub const FIND_REGEX_SHORTCUT: &str = "Ctrl+Alt+X";

/// 将绝对路径转换为相对于项目根目录的相对路径
///
/// # 参数
///
/// - `project_root`: 项目根目录的绝对路径
/// - `path`: 需要转换的绝对路径
///
/// # 返回值
///
/// 返回相对路径字符串，路径分隔符统一为 `/`。如果无法剥离前缀，则返回原路径。
///
/// # 示例
///
/// ```ignore
/// let rel = to_relative_path("/home/user/project", "/home/user/project/src/main.rs");
/// // rel = "src/main.rs"
/// ```
pub fn to_relative_path(project_root: &str, path: &str) -> String {
    let normalized_root = project_root.trim().replace('\\', "/").trim_end_matches('/').to_string();
    let normalized_path = path.trim().replace('\\', "/");
    if let Some(relative) = normalized_path
        .strip_prefix(&normalized_root)
        .map(|value| value.trim_start_matches('/'))
        .filter(|value| !value.is_empty())
    {
        return relative.to_string();
    }
    normalized_path
}

pub fn find_scope_input_value(project_root: &str, scope_path: &str) -> String {
    let normalized_root = project_root.trim().replace('\\', "/").trim_end_matches('/').to_string();
    let normalized_scope = scope_path.trim().replace('\\', "/").trim_end_matches('/').to_string();
    if normalized_root.is_empty() || normalized_scope == normalized_root {
        return String::new();
    }

    normalized_scope
        .strip_prefix(&normalized_root)
        .and_then(|relative| relative.strip_prefix('/'))
        .unwrap_or_default()
        .to_string()
}

/// 根据主题计算搜索匹配高亮的背景颜色
///
/// 该函数根据当前主题的明暗模式，选择合适的高亮颜色，确保在深色和浅色主题下
/// 都有良好的可读性和对比度。
///
/// # 参数
///
/// - `theme`: 当前的 iced 主题引用
///
/// # 返回值
///
/// 返回用于高亮匹配文本的背景颜色
///
/// # 算法说明
///
/// 1. 使用亮度公式计算背景颜色的感知亮度：
///    `luma = 0.2126 * R + 0.7152 * G + 0.0722 * B`
/// 2. 根据 `luma` 值判断是深色还是浅色主题（阈值为 0.5）
/// 3. 根据配置的高亮样式（黄色/蓝色）返回对应的颜色
pub fn find_match_highlight_bg(theme: &Theme) -> Color {
    let p = theme.extended_palette();
    let base = p.background.base.color;
    // 使用 ITU-R BT.709 标准计算感知亮度
    let luma = 0.2126 * base.r + 0.7152 * base.g + 0.0722 * base.b;
    // 亮度低于 0.5 认为是深色主题
    let is_dark = luma < 0.5;

    match FIND_MATCH_HIGHLIGHT_STYLE {
        FindMatchHighlightStyle::VscodeYellow => {
            if is_dark {
                // 深色主题：金黄色，透明度 34%
                Color::from_rgba8(0xEA, 0xD5, 0x6B, 0.34)
            } else {
                // 浅色主题：淡黄色，透明度 70%
                Color::from_rgba8(0xFF, 0xE8, 0x9A, 0.70)
            }
        }
        FindMatchHighlightStyle::VscodeBlue => {
            if is_dark {
                // 深色主题：天蓝色，透明度 34%
                Color::from_rgba8(0x4F, 0x99, 0xFF, 0.34)
            } else {
                // 浅色主题：淡蓝色，透明度 78%
                Color::from_rgba8(0xB8, 0xD7, 0xFF, 0.78)
            }
        }
    }
}

fn is_preview_space(ch: char) -> bool {
    ch.is_whitespace() || ch.is_control()
}

pub(super) fn find_preview_fragments(item: &FindInFolderMatch) -> [String; 3] {
    let source = &item.preview;
    let start = item.column.saturating_sub(1);
    let end = start.saturating_add(item.match_len).min(source.len());
    let fragments = match source.get(start..end) {
        Some(matched) => [&source[..start], matched, &source[end..]],
        None => [source.as_str(), "", ""],
    };

    // 合并跨片段的连续空白。空白本身命中时，将合并后的空格归给高亮片段。
    let mut compact = [String::new(), String::new(), String::new()];
    let mut pending_space: Option<usize> = None;
    let mut has_text = false;
    for (index, fragment) in fragments.into_iter().enumerate() {
        for ch in fragment.chars() {
            if is_preview_space(ch) {
                if pending_space.is_none() || index == 1 {
                    pending_space = Some(index);
                }
                continue;
            }
            if let Some(space_index) = pending_space.take()
                && (has_text || space_index == 1)
            {
                compact[space_index].push(' ');
            }
            compact[index].push(ch);
            has_text = true;
        }
    }
    if pending_space == Some(1) {
        compact[1].push(' ');
    }
    compact
}

fn find_tab_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    active: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let base_background = palette.background.base.color;
    let luma = 0.2126 * base_background.r + 0.7152 * base_background.g + 0.0722 * base_background.b;
    let is_dark = luma < 0.5;
    let hover_background = if is_dark {
        palette.background.strong.color.scale_alpha(0.8)
    } else {
        Color::from_rgba(
            palette.primary.base.color.r,
            palette.primary.base.color.g,
            palette.primary.base.color.b,
            0.10,
        )
    };
    let selected_background = if is_dark {
        palette.background.strong.color.scale_alpha(0.95)
    } else {
        Color::from_rgba(
            palette.primary.base.color.r,
            palette.primary.base.color.g,
            palette.primary.base.color.b,
            0.18,
        )
    };
    let background = match (active, status) {
        (true, _) => Some(selected_background),
        (false, iced::widget::button::Status::Hovered) => Some(hover_background),
        (false, iced::widget::button::Status::Pressed) => Some(selected_background),
        _ => None,
    };

    iced::widget::button::Style {
        background: background.map(Background::Color),
        text_color: theme.palette().text,
        border: iced::Border { radius: 4.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn find_tab_close_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let primary = theme.palette().primary;
    let background = match status {
        iced::widget::button::Status::Hovered => {
            Some(Background::Color(Color::from_rgba(primary.r, primary.g, primary.b, 0.10)))
        }
        iced::widget::button::Status::Pressed => {
            Some(Background::Color(Color::from_rgba(primary.r, primary.g, primary.b, 0.18)))
        }
        _ => None,
    };

    iced::widget::button::Style {
        background,
        text_color: theme.palette().text,
        border: iced::Border { width: 0.0, color: Color::TRANSPARENT, radius: 4.0.into() },
        ..Default::default()
    }
}

pub fn find_results_tab_title(query_input: &str) -> String {
    let first_line = query_input.trim().lines().next().unwrap_or_default().trim();
    let title = first_line.chars().take(10).collect::<String>();

    if title.is_empty() { "搜索".to_string() } else { title }
}

pub fn find_results_tab_add_message() -> Message {
    Message::Project(ProjectMessage::FileTreeFindInProject)
}

pub fn find_tab_menu_messages(tab_id: &str) -> [Message; 4] {
    [
        Message::Project(ProjectMessage::FileTreeFindTabClosed(tab_id.to_string())),
        Message::Project(ProjectMessage::FileTreeFindTabMenuCloseLeft(tab_id.to_string())),
        Message::Project(ProjectMessage::FileTreeFindTabMenuCloseRight(tab_id.to_string())),
        Message::Project(ProjectMessage::FileTreeFindTabMenuCloseAll),
    ]
}

fn find_tab_menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        iced::widget::button::Status::Hovered => palette.background.weak.color,
        iced::widget::button::Status::Pressed => palette.background.strong.color,
        _ => Color::TRANSPARENT,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        text_color: theme.palette().text,
        border: iced::Border { radius: 4.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn build_find_tab_menu<'a>(app: FileTreeView<'_>, tab_id: &str) -> Element<'a, Message> {
    let [close, close_left, close_right, close_all] = find_tab_menu_messages(tab_id);
    let menu_button = |label: &'static str, message: Message| {
        button(
            container(text(desktop_i18n::I18n::new(app.desktop_locale).__(label)).size(13))
                .width(Length::Fill)
                .padding([2, 8]),
        )
        .on_press(message)
        .style(find_tab_menu_button_style)
        .width(Length::Fill)
    };
    let separator = || {
        container(Space::new()).width(Length::Fill).height(Length::Fixed(1.0)).style(
            |theme: &Theme| {
                let palette = theme.extended_palette();
                container::Style {
                    background: Some(palette.background.strong.color.into()),
                    ..Default::default()
                }
            },
        )
    };

    let content = column![
        menu_button("关闭", close),
        separator(),
        menu_button("关闭左侧", close_left),
        menu_button("关闭右侧", close_right),
        separator(),
        menu_button("关闭所有", close_all),
    ]
    .width(Length::Fixed(140.0))
    .padding(2)
    .spacing(1);

    container(content)
        .style(|theme: &Theme| {
            let palette = theme.extended_palette();
            container::Style {
                background: Some(palette.background.weak.color.into()),
                border: iced::Border {
                    color: palette.background.strong.color,
                    width: 1.0,
                    radius: 8.0.into(),
                },
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.30),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                ..Default::default()
            }
        })
        .into()
}

/// 构建搜索结果标签页栏，允许在多个搜索会话之间切换。
pub fn build_find_results_tabs(app: FileTreeView<'_>) -> Element<'_, Message> {
    let mut tabs = row![].spacing(4).width(Length::Fill).height(Length::Fixed(28.0));
    let selection_locked = app.find_results_tabs.iter().any(|tab| {
        tab.running && app.active_find_results_tab_id.as_deref() == Some(tab.id.as_str())
    });

    for tab in app.find_results_tabs {
        let active = app.active_find_results_tab_id.as_deref() == Some(tab.id.as_str());
        let tab_id = tab.id.clone();
        let close_id = tab.id.clone();
        let menu_id = tab.id.clone();
        let title = if tab.query_input.trim().is_empty() {
            desktop_i18n::I18n::new(app.desktop_locale).__("搜索").to_owned()
        } else {
            find_results_tab_title(&tab.query_input)
        };

        let close = button(themed_icon_svg(Icon::X))
            .on_press(Message::Project(ProjectMessage::FileTreeFindTabClosed(close_id)))
            .padding(2)
            .style(find_tab_close_button_style);
        let tab_content = row![
            container(themed_icon_svg(Icon::Search)).width(Length::Fixed(16.0)),
            container(text(title).size(13))
                .width(Length::Fill)
                .align_y(iced::alignment::Vertical::Center),
            container(close).width(Length::Shrink),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill);
        let tab_button: Element<'_, Message> = button(
            container(tab_content).padding([4, 6]).height(Length::Fixed(28.0)).width(Length::Fill),
        )
        .on_press_maybe(
            (!selection_locked)
                .then_some(Message::Project(ProjectMessage::FileTreeFindTabSelected(tab_id))),
        )
        .style(move |theme, status| find_tab_button_style(theme, status, active))
        .padding(0)
        .width(Length::Fill)
        .into();
        let right_click = Element::new(RightClickArea::new(
            tab_button,
            Box::new(move |position| {
                Message::Project(ProjectMessage::FileTreeFindTabRightClicked(
                    menu_id.clone(),
                    position.x,
                    position.y,
                ))
            }),
            None,
            None,
        ));
        let tab_item = if app.find_results_tab_menu_id.as_deref() == Some(tab.id.as_str()) {
            PointBelowOverlay::new(right_click, build_find_tab_menu(app, &tab.id))
                .show(true)
                .anchor(app.find_results_tab_menu_pos.unwrap_or(iced::Point::ORIGIN))
                .on_close(Message::Project(ProjectMessage::FileTreeFindTabMenuClose))
                .capture_outside_click(false)
                .into()
        } else {
            right_click
        };

        tabs = tabs.push(tab_item);
    }

    let add_tab = button(
        container(themed_icon_svg(Icon::Plus))
            .width(Length::Fixed(28.0))
            .height(Length::Fixed(28.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(find_results_tab_add_message())
    .padding(0)
    .style(find_tab_close_button_style);
    tabs = tabs.push(add_tab);

    super::scroll_surface(
        scrollable(container(tabs).width(Length::Fill).padding([0, 2]))
            .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4)))
            .height(Length::Fixed(FIND_RESULTS_TAB_HEIGHT)),
        false,
    )
}

pub fn find_run_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let p = theme.extended_palette();
    let background = match status {
        iced::widget::button::Status::Hovered => Some(p.primary.strong.color),
        iced::widget::button::Status::Pressed => Some(p.primary.base.color),
        _ => Some(p.primary.base.color),
    };
    iced::widget::button::Style {
        background: background.map(Background::Color),
        text_color: Color::WHITE,
        border: iced::Border { radius: 999.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn find_page_button(
    icon: Icon,
    label: &'static str,
    message: Option<Message>,
) -> Element<'static, Message> {
    let glyph = container(themed_icon_svg(icon))
        .width(Length::Fixed(22.0))
        .height(Length::Fixed(22.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let trigger = button(glyph)
        .on_press_maybe(message)
        .padding(0)
        .style(|theme, status| find_tab_button_style(theme, status, false));
    let tip = container(text(label).size(12)).padding([6, 8]).style(find_option_tooltip_style);

    Tooltip::new(trigger, tip, TooltipPosition::Bottom).gap(6).into()
}

pub fn find_option_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    active: bool,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let primary = theme.palette().primary;
    let background = if active {
        primary.scale_alpha(match status {
            iced::widget::button::Status::Hovered => 0.28,
            iced::widget::button::Status::Pressed => 0.34,
            _ => 0.20,
        })
    } else {
        match status {
            iced::widget::button::Status::Hovered => palette.background.strong.color,
            iced::widget::button::Status::Pressed => palette.background.weak.color,
            _ => Color::TRANSPARENT,
        }
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        text_color: if active { primary } else { palette.background.strong.text },
        border: iced::Border {
            width: 1.0,
            color: if active { primary.scale_alpha(0.68) } else { palette.background.strong.color },
            radius: 7.0.into(),
        },
        ..Default::default()
    }
}

pub fn find_scope_input_style(
    theme: &Theme,
    status: iced::widget::text_input::Status,
) -> iced::widget::text_input::Style {
    let palette = theme.extended_palette();
    let focused = matches!(status, iced::widget::text_input::Status::Focused { .. });
    let hovered = matches!(status, iced::widget::text_input::Status::Hovered)
        || matches!(status, iced::widget::text_input::Status::Focused { is_hovered: true });
    let border_color = if focused {
        palette.primary.base.color
    } else if hovered {
        palette.background.strong.color
    } else {
        palette.background.weak.color
    };

    iced::widget::text_input::Style {
        background: Background::Color(palette.background.base.color),
        border: iced::Border { width: 1.0, color: border_color, radius: 999.0.into() },
        icon: palette.background.base.text.scale_alpha(0.65),
        placeholder: palette.background.strong.text.scale_alpha(0.70),
        value: palette.background.base.text,
        selection: palette.primary.base.color.scale_alpha(0.30),
    }
}

fn find_option_tooltip_style(_theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(Background::Color(Color::from_rgba8(12, 13, 15, 0.97))),
        text_color: Some(Color::WHITE),
        border: iced::Border {
            width: 1.0,
            color: Color::WHITE.scale_alpha(0.08),
            radius: 10.0.into(),
        },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.32),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 20.0,
        },
        ..Default::default()
    }
}

pub fn find_option_button<Message: Clone + 'static>(
    glyph: &'static str,
    label: &'static str,
    shortcut: &'static str,
    active: bool,
    message: Message,
) -> Element<'static, Message> {
    let glyph = container(text(glyph).size(14).font(Font::MONOSPACE))
        .width(Length::Fixed(34.0))
        .height(Length::Fixed(32.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center);
    let trigger = button(glyph)
        .on_press(message)
        .padding(0)
        .style(move |theme, status| find_option_button_style(theme, status, active));
    let tip = container(
        row![
            text(label).size(13),
            Space::new().width(Length::Fixed(14.0)),
            text(shortcut).size(12),
        ]
        .align_y(iced::Alignment::Center),
    )
    .padding([8, 10])
    .style(find_option_tooltip_style);

    Tooltip::new(trigger, tip, TooltipPosition::Bottom).gap(6).into()
}

/// 构建搜索结果列表面板
///
/// 创建完整的搜索界面，包含搜索控件和结果列表。该函数是搜索功能的主 UI 入口。
///
/// # 参数
///
/// - `app`: 应用状态引用，包含搜索配置、结果数据和 UI 状态
///
/// # 返回值
///
/// 返回包含搜索控件和结果列表的 UI 元素。如果没有活动搜索标签页，返回空状态提示。
///
/// # UI 结构
///
/// ```text
/// ┌────────────────────────────────────────┐
/// │ [搜索输入框]                            │
/// │ [替换输入框（可选）]                     │
/// │ [Aa] [wd] [.*]                          │
/// │ [       搜索       ] [      全部替换     ] │
/// │ [错误信息（如有）]                       │
/// │ 搜索选项摘要                            │
/// ├────────────────────────────────────────┤
/// │ 3000 条 · 第 1/30 页               [‹][›] │
/// │ 结果已达上限 3000 条，已停止搜索。         │
/// │ [文件图标] 文件路径:相对路径    行号:列号 │
/// │            匹配上下文预览（高亮显示）      │
/// │ [文件图标] 文件路径:相对路径    行号:列号 │
/// │            匹配上下文预览（高亮显示）      │
/// │ ...                                    │
/// └────────────────────────────────────────┘
/// ```
///
/// # 功能特性
///
/// - 多行搜索输入支持
/// - Enter 键触发搜索（无修饰键时）
/// - 可选的文本替换功能
/// - 搜索选项：区分大小写、全词匹配、正则表达式
/// - 结果数量限制保护
/// - 右键菜单和拖拽支持
pub fn build_find_results_list(app: FileTreeView<'_>) -> Element<'_, Message> {
    // 检查是否有活动的搜索标签页
    let Some(tab_id) = app.active_find_results_tab_id.as_deref() else {
        return column![
            text(desktop_i18n::I18n::new(app.desktop_locale).__("无查找结果")).size(13)
        ]
        .padding(10)
        .into();
    };
    let Some(tab) = app.find_results_tabs.iter().find(|t| t.id == tab_id) else {
        return column![
            text(desktop_i18n::I18n::new(app.desktop_locale).__("无查找结果")).size(13)
        ]
        .padding(10)
        .into();
    };

    let root = app.project_path.as_deref().unwrap_or("");
    let active_id = tab.id.clone();

    // 构建搜索输入框
    let query_input = text_editor(&tab.query_editor)
        .placeholder(desktop_i18n::I18n::new(app.desktop_locale).__("搜索关键字"))
        .on_action({
            let active_id = active_id.clone();
            move |a| {
                Message::Project(ProjectMessage::FileTreeFindQueryEditorAction(
                    active_id.clone(),
                    a,
                ))
            }
        })
        // 自定义键盘绑定：Enter 键触发搜索
        .key_binding({
            let active_id = active_id.clone();
            move |kp| {
                // 检测 Enter 键（包括命名键和字符形式）
                if matches!(
                    kp.key,
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                ) || matches!(kp.key, iced::keyboard::Key::Character(ref c) if c == "\n" || c == "\r")
                {
                    // 仅在无修饰键时触发搜索
                    if !kp.modifiers.shift()
                        && !kp.modifiers.control()
                        && !kp.modifiers.alt()
                        && !kp.modifiers.command()
                    {
                        Some(iced::widget::text_editor::Binding::Custom(Message::Project(
                            ProjectMessage::FileTreeFindRun(active_id.clone()),
                        )))
                    } else {
                        iced::widget::text_editor::Binding::from_key_press(kp)
                    }
                } else {
                    iced::widget::text_editor::Binding::from_key_press(kp)
                }
            }
        })
        .size(13)
        .padding([6, 8])
        .height(Length::Fixed(64.0))
        .style(|theme: &Theme, _status: text_editor::Status| {
            let p = theme.extended_palette();
            iced::widget::text_editor::Style {
                background: Background::Color(p.background.base.color),
                border: iced::Border {
                    width: 1.0,
                    color: p.background.strong.color,
                    radius: 6.0.into(),
                },
                value: theme.palette().text,
                selection: theme.palette().primary.scale_alpha(0.30),
                placeholder: p.background.strong.text.scale_alpha(0.8),
            }
        });

    // 构建替换输入框（可选功能）
    let replace_input = text_editor(&tab.replace_editor)
        .placeholder(desktop_i18n::I18n::new(app.desktop_locale).__("替换词语（可选）"))
        .on_action({
            let active_id = active_id.clone();
            move |a| {
                Message::Project(ProjectMessage::FileTreeFindReplaceEditorAction(
                    active_id.clone(),
                    a,
                ))
            }
        })
        .size(13)
        .padding([6, 8])
        .height(Length::Fixed(64.0))
        .style(|theme: &Theme, _status: text_editor::Status| {
            let p = theme.extended_palette();
            iced::widget::text_editor::Style {
                background: Background::Color(p.background.base.color),
                border: iced::Border {
                    width: 1.0,
                    color: p.background.strong.color,
                    radius: 6.0.into(),
                },
                value: theme.palette().text,
                selection: theme.palette().primary.scale_alpha(0.30),
                placeholder: p.background.strong.text.scale_alpha(0.8),
            }
        });

    // 构建搜索选项图标按钮组
    let options = row![
        find_option_button(
            "Aa",
            desktop_i18n::I18n::new(app.desktop_locale).__("区分大小写"),
            FIND_CASE_SHORTCUT,
            tab.case_sensitive,
            Message::Project(ProjectMessage::FileTreeFindCaseSensitiveToggled(
                active_id.clone(),
                !tab.case_sensitive,
            )),
        ),
        find_option_button(
            "wd",
            desktop_i18n::I18n::new(app.desktop_locale).__("全词匹配"),
            FIND_WHOLE_WORD_SHORTCUT,
            tab.whole_word,
            Message::Project(ProjectMessage::FileTreeFindWholeWordToggled(
                active_id.clone(),
                !tab.whole_word,
            )),
        ),
        find_option_button(
            ".*",
            desktop_i18n::I18n::new(app.desktop_locale).__("使用正则"),
            FIND_REGEX_SHORTCUT,
            tab.use_regex,
            Message::Project(ProjectMessage::FileTreeFindRegexToggled(
                active_id.clone(),
                !tab.use_regex,
            )),
        ),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);

    let scope_value = find_scope_input_value(root, &tab.scope_path);
    let scope_input = text_input(
        desktop_i18n::I18n::new(app.desktop_locale).__("作用域（相对路径，留空为项目根目录）"),
        &scope_value,
    )
    .on_input({
        let active_id = active_id.clone();
        move |value| {
            Message::Project(ProjectMessage::FileTreeFindScopeChanged(active_id.clone(), value))
        }
    })
    .padding([7, 8])
    .size(12)
    .width(Length::Fill)
    .style(find_scope_input_style);

    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let replace = |action| {
        Message::Project(ProjectMessage::FileTreeFindReplace(active_id.clone(), action))
    };
    let can_replace = tab.can_replace() && !app.file_tree_operation_in_progress;
    let secondary = |label: &'static str, action: Option<Message>| {
        button(text(label).size(14))
            .on_press_maybe(action)
            .padding([10, 8])
            .width(Length::Fill)
            .style(|theme, status| {
                let mut style = rounded_action_btn_style(theme, status);
                style.border.radius = 999.0.into();
                style
            })
    };
    let actions = if tab.running {
        row![secondary(
            i18n.__("取消搜索"),
            Some(Message::Project(ProjectMessage::FileTreeFindCancel(active_id.clone()))),
        )]
    } else if tab.replace_state == ReplaceState::Running {
        row![secondary(i18n.__("替换中…"), None)]
    } else if tab.replace_state == ReplaceState::Confirming {
        row![
            button(text(i18n.__("确认")).size(14))
                .on_press_maybe(can_replace.then(|| replace(ReplaceAction::Confirm)))
                .padding([10, 8])
                .width(Length::Fill)
                .style(|theme, status| {
                    let mut style = primary_action_btn_style(theme, status);
                    style.border.radius = 999.0.into();
                    style
                }),
            secondary(i18n.__("取消"), Some(replace(ReplaceAction::Cancel))),
        ]
    } else {
        row![
            button(text(i18n.__("搜索")).size(14))
                .on_press(Message::Project(ProjectMessage::FileTreeFindRun(active_id.clone())))
                .padding([10, 8])
                .width(Length::Fill)
                .style(find_run_button_style),
            secondary(i18n.__("全部替换"), can_replace.then(|| replace(ReplaceAction::Request))),
        ]
    }
    .spacing(6)
    .width(Length::Fill);

    // 显示错误信息（如果存在）
    let error_line: Element<'_, Message> = if let Some(err) = &tab.error {
        text(desktop_i18n::project::search_error(
            desktop_i18n::I18n::new(app.desktop_locale),
            err,
            tab.localized_error.as_ref(),
        ))
        .size(12)
        .color(Color::from_rgb(0.82, 0.2, 0.2))
        .into()
    } else if tab.replace_state == ReplaceState::Confirming {
        let prompt = if tab.replace_input.is_empty() {
            "替换内容为空，将删除全部 %u 处匹配。"
        } else {
            "将替换全部 %u 处匹配并保存文件。"
        };
        text(i18n.format(prompt, &[tab.matches.len().into()]).expect("valid replace prompt"))
            .size(12)
            .into()
    } else if let ReplaceState::Completed(count) = tab.replace_state {
        text(i18n.format("已替换 %u 处。", &[count.into()]).expect("valid replace count"))
            .size(12)
            .into()
    } else {
        Space::new().height(Length::Fixed(2.0)).into()
    };

    // 组合所有控件到控制面板
    let controls = column![query_input, replace_input, options, scope_input, actions, error_line]
        .spacing(6)
        .width(Length::Fill);

    let (visible_range, current_page, page_count) =
        find_results_page_bounds(tab.matches.len(), tab.results_page);
    let previous = find_page_button(
        Icon::ChevronLeft,
        desktop_i18n::I18n::new(app.desktop_locale).__("上一页"),
        (current_page > 0).then_some(Message::Project(
            ProjectMessage::FileTreeFindResultsPageChanged(
                active_id.clone(),
                current_page.saturating_sub(1),
            ),
        )),
    );
    let next = find_page_button(
        Icon::ChevronRight,
        desktop_i18n::I18n::new(app.desktop_locale).__("下一页"),
        (current_page < page_count.saturating_sub(1)).then_some(Message::Project(
            ProjectMessage::FileTreeFindResultsPageChanged(
                active_id.clone(),
                current_page.saturating_add(1),
            ),
        )),
    );
    let page_summary = if page_count == 0 {
        desktop_i18n::I18n::new(app.desktop_locale).__("0 条").to_string()
    } else {
        desktop_i18n::I18n::new(app.desktop_locale)
            .format(
                "%u 条 · %u/%u",
                &[tab.matches.len().into(), (current_page + 1).into(), page_count.into()],
            )
            .expect("valid result count template")
    };
    let results_header = container(
        row![
            text(desktop_i18n::I18n::new(app.desktop_locale).__("搜索结果")).size(13),
            Space::new().width(Length::Fill),
            text(page_summary).size(11),
            previous,
            next,
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_y(iced::Alignment::Center),
    )
    .width(Length::Fill)
    .padding(iced::Padding {
        top: 0.0,
        right: FIND_RESULTS_SCROLLBAR_GUTTER,
        bottom: 0.0,
        left: 0.0,
    });

    // 结果状态保持在滚动列表上方，翻页或滚动时始终可见。
    let mut results_status = column![results_header].spacing(4).width(Length::Fill);
    if tab.running {
        results_status = results_status.push(text(i18n.__("搜索中...")).size(12));
    }
    if tab.limit_reached {
        results_status = results_status.push(
            text(
                desktop_i18n::I18n::new(app.desktop_locale)
                    .format("结果已达上限 %u 条，已停止搜索。", &[FIND_RESULTS_LIMIT.into()])
                    .expect("valid result limit template"),
            )
            .size(12)
            .color(Color::from_rgb(0.78, 0.48, 0.10)),
        );
    }

    // 构建搜索结果列表
    let mut results = column![].spacing(4).width(Length::Fill);

    if tab.matches.is_empty() && !tab.running && tab.replace_state != ReplaceState::Running {
        // 无匹配结果
        results = results
            .push(text(desktop_i18n::I18n::new(app.desktop_locale).__("没有匹配项")).size(13));
    } else {
        // 同一路径可能命中多行，只在当前页渲染一个重命名输入框。
        let mut rename_rendered = false;
        let match_highlight = find_match_highlight_bg(app.app_theme);
        // 每次只构建当前页，避免大量复杂结果项阻塞 UI 主线程。
        for item in &tab.matches[visible_range] {
            if !rename_rendered && app.file_tree_rename_path.as_deref() == Some(&item.path) {
                results = results.push(super::inline_rename::view(app, 0, false, false));
                rename_rendered = true;
                continue;
            }
            // 构建标题行：文件图标 + 相对路径 + 行号:列号
            let rel = to_relative_path(root, &item.path);
            let path_label: String =
                rel.chars().map(|ch| if is_preview_space(ch) { ' ' } else { ch }).collect();
            let line_col = format!("{}:{}", item.line, item.column);
            let title = row![
                container(
                    file_name_icon_svg(&rel)
                        .width(Length::Fixed(FIND_RESULT_ITEM_ICON_SIZE))
                        .height(Length::Fixed(FIND_RESULT_ITEM_ICON_SIZE)),
                )
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
                container(text(path_label).size(12).wrapping(text::Wrapping::None))
                    .width(Length::Fill)
                    .clip(true),
                text(line_col).size(11).color(Color::from_rgb(0.5, 0.5, 0.5))
            ]
            .spacing(6)
            .width(Length::Fill)
            .align_y(iced::Alignment::Center);

            let [before, matched, after] = find_preview_fragments(item);
            // 同一段落共享整列宽度，高亮片段和普通文字一起换行。
            let preview = rich_text::<(), _, _, _>([
                span(before),
                span(matched)
                    .background(match_highlight)
                    .border(iced::Border { radius: 3.0.into(), ..Default::default() }),
                span(after),
            ])
            .size(12)
            .width(Length::Fill)
            .wrapping(text::Wrapping::WordOrGlyph);

            // 保存点击所需的数据
            let path = item.path.clone();
            let line = item.line;
            let column = item.column;
            // 生成菜单源标识符，用于区分不同位置的右键菜单
            let menu_source = format!("find:{}:{}:{}", item.path, line, column);

            // 构建结果项按钮
            let btn = button(column![title, preview].spacing(2).width(Length::Fill))
                .width(Length::Fill)
                .padding([6, 8])
                .style(|theme: &Theme, status| {
                    let p = theme.palette().primary;
                    // 悬停和按下时使用半透明主色作为背景
                    let hover_bg = Color::from_rgba(p.r, p.g, p.b, 0.06);
                    let pressed_bg = Color::from_rgba(p.r, p.g, p.b, 0.10);
                    let bg = match status {
                        iced::widget::button::Status::Hovered => Some(Background::Color(hover_bg)),
                        iced::widget::button::Status::Pressed => {
                            Some(Background::Color(pressed_bg))
                        }
                        _ => None,
                    };
                    iced::widget::button::Style {
                        background: bg,
                        text_color: theme.palette().text,
                        border: iced::Border { radius: 6.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                })
                .on_press(Message::Project(ProjectMessage::FileTreeFindMatchSelected {
                    path,
                    line,
                    column,
                }));

            // 为右键菜单和拖拽功能准备数据
            let abs_for_right_click = item.path.clone();
            let menu_source_for_right_click = menu_source.clone();
            let drag_path = item.path.clone();

            // 包装按钮以支持右键点击和拖拽
            let right_click = Element::new(RightClickArea::new(
                btn.into(),
                Box::new(move |pos| {
                    Message::Project(ProjectMessage::FileTreeRightClicked(
                        abs_for_right_click.clone(),
                        menu_source_for_right_click.clone(),
                        pos.x,
                        pos.y,
                    ))
                }),
                (app.drag_enabled).then(|| Message::Project(ProjectMessage::FileTreeDragStart(
                    drag_path,
                    Some((line, column)),
                ))),
                (app.drag_enabled).then_some(Message::Project(ProjectMessage::FileTreeDragEnd)),
            ));

            // 检查是否需要显示右键菜单
            let item = if app.file_tree_menu_path.as_deref() == Some(item.path.as_str())
                && app.file_tree_menu_source.as_deref() == Some(menu_source.as_str())
            {
                // 显示带有菜单覆盖层的结果项
                file_tree_menu_overlay(app, right_click, false)
            } else {
                right_click
            };
            results = results.push(item);
        }
    }

    // 组合控制面板和结果列表到最终布局
    column![
        controls,
        results_status,
        super::scroll_tree(
            container(results)
                .width(Length::Fill)
                .padding(iced::Padding {
                    top: 4.0,
                    right: FIND_RESULTS_SCROLLBAR_GUTTER,
                    bottom: 4.0,
                    left: 0.0,
                })
                .into(),
            false,
            None,
        )
    ]
    .spacing(8)
    .padding([8, 12])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
