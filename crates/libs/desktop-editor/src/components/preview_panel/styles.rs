//! 预览面板样式模块
//!
//! 本模块提供预览面板相关的样式定义、图标渲染和宽度计算辅助功能。
//! 主要包含：
//! - 菜单按钮样式配置
//! - 文件图标选择逻辑
//! - 标签页标题截断与宽度估算

use desktop_assets::assets::{self, Icon};
pub use desktop_assets::assets::file_icon_for;
use desktop_ui_controls::icons::file_icon_svg;
use iced::widget::svg::{self, Svg};
use iced::{Background, Border, Color, Length};
use unicode_width::UnicodeWidthChar;

/// 生成菜单按钮的样式配置
///
/// 根据当前主题和按钮状态（如悬停），生成对应的按钮样式。
/// 悬停时会显示带透明度的主题色背景，并应用圆角边框。
///
/// # 参数
/// - `theme`: 当前的 Iced 主题引用，用于获取调色板信息
/// - `status`: 按钮的当前状态（如 Active、Hovered、Pressed 等）
///
/// # 返回值
/// 返回配置好的 `iced::widget::button::Style` 实例
///
/// # 示例
/// ```ignore
/// let style = menu_button_style(&theme, iced::widget::button::Status::Hovered);
/// ```
pub fn menu_button_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    // 检测按钮是否处于悬停状态
    let hovered = matches!(status, iced::widget::button::Status::Hovered);

    // 悬停时使用主题色的半透明背景
    let bg = if hovered {
        Some(Background::Color(Color::from_rgba(
            theme.palette().primary.r,
            theme.palette().primary.g,
            theme.palette().primary.b,
            0.10, // 10% 不透明度
        )))
    } else {
        None
    };

    iced::widget::button::Style {
        background: bg,
        border: Border {
            radius: 6.0.into(), // 6像素圆角
            width: 0.0,         // 无边框宽度
            color: theme.palette().primary,
        },
        text_color: theme.palette().text,
        ..Default::default()
    }
}

/// 创建小尺寸图标的 SVG 组件
///
/// 将指定图标渲染为固定尺寸（14x14 像素）的 SVG 组件。
///
/// # 参数
/// - `icon`: 图标枚举值，指定要渲染的图标类型
///
/// # 返回值
/// 返回配置好尺寸的 `Svg` 组件
pub fn small_icon_svg<'a>(icon: Icon) -> Svg<'a> {
    Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(|theme: &iced::Theme, _status| svg::Style { color: Some(theme.palette().text) })
}

pub fn file_tab_icon_svg<'a>(icon: Icon) -> Svg<'a> {
    file_icon_svg(icon, 14.0)
}

/// 截断标题字符串到指定最大字符数
///
/// 当标题超过最大长度时，在末尾添加省略号（…）。
/// 保留完整字符，不会截断多字节字符的中间。
///
/// # 参数
/// - `s`: 原始标题字符串
/// - `max`: 最大字符数限制
///
/// # 返回值
/// 返回截断后的字符串，若超出限制则在末尾添加省略号
///
/// # 示例
/// ```ignore
/// assert_eq!(truncate_title("Hello World", 5), "Hello…");
/// assert_eq!(truncate_title("Hi", 5), "Hi");
/// ```
pub fn truncate_title(s: &str, max: usize) -> String {
    let mut out = String::new();

    // 按字符遍历，确保多字节字符完整性
    for (i, ch) in s.chars().enumerate() {
        if i >= max {
            // 超出限制时添加省略号并终止
            out.push('…');
            break;
        }
        out.push(ch);
    }

    out
}

/// 估算标签标题的像素宽度
///
/// 基于 Unicode 字符宽度计算标题的近似显示宽度。
/// 限制标题最多考虑前 40 个字符，以避免过长的计算。
///
/// # 参数
/// - `title`: 标签标题字符串
///
/// # 返回值
/// 返回估算的像素宽度值（至少 32.0 像素）
pub(crate) fn estimate_tab_title_width_px(title: &str) -> f32 {
    // 计算前40个字符的 Unicode 宽度总和
    let width_units = title
        .chars()
        .take(40)
        .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(1) as f32)
        .sum::<f32>();

    // 基于 UI 中 13 号字体的近似换算系数
    // 每个宽度单位约等于 7.2 像素
    (width_units * 7.2).max(32.0)
}

/// 估算标签页的总像素宽度
///
/// 计算一个标签页按钮的完整宽度，包括图标、标题、关闭按钮和间距。
///
/// # 参数
/// - `title`: 标签标题字符串
///
/// # 返回值
/// 返回估算的标签页总宽度（像素）
pub(crate) fn estimate_tab_width_px(title: &str) -> f32 {
    // 宽度组成：
    // - 图标: 16px
    // - 关闭按钮区域: 约22px
    // - 行间距: 6px * 2 = 12px
    // - 按钮容器水平内边距: 6px * 2 = 12px
    // - 标题宽度: 根据内容估算
    16.0 + 22.0 + 12.0 + 12.0 + estimate_tab_title_width_px(title)
}
