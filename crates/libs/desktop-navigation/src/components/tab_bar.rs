//! 标签栏：末尾溢出标签收进下拉菜单，非首页标签悬停时显示关闭按钮。

use desktop_assets::assets::{self, Icon};
use desktop_editor::components::preview_panel::styles::file_tab_icon_svg;
use desktop_ui_controls::overlays::PointBelowOverlay;

use super::top_bar::Message;
use super::top_bar::types::AppTab;
use super::top_bar::widgets;
use crate::panel::tabs::{TabCloseScope, is_closable_main_tab, parse_work_resource_tab_id};
use crate::ui_types::Screen;

mod strip;

#[derive(Clone, Copy)]
pub struct State<'a> {
    pub open_tabs: &'a [AppTab],
    pub aliases: &'a std::collections::HashMap<String, String>,
    pub tab_icons: &'a [(&'a str, Icon)],
    pub active_tab_id: &'a Option<String>,
    pub hovered_tab_id: &'a Option<String>,
    pub screen: Screen,
    pub desktop_locale: config_ui::DesktopLocale,
    pub overflow_open: bool,
    pub context_menu: Option<&'a (String, Point)>,
}

use iced::widget::canvas::{Frame, Geometry, Path, Program, Stroke};
use iced::widget::svg::Svg;
use iced::widget::{Space, button, canvas, column, container, stack, text};
use iced::{Element, Length, Point, Rectangle, Renderer, Theme};

/// 标签栏的默认高度（像素）
pub const TAB_BAR_HEIGHT: f32 = 36.0;

fn is_dark_theme(theme: &Theme) -> bool {
    let base = theme.extended_palette().background.base.color;
    let luma = 0.2126 * base.r + 0.7152 * base.g + 0.0722 * base.b;
    luma < 0.5
}

fn add_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let hover_bg = if is_dark_theme(theme) {
        palette.background.strong.color.scale_alpha(0.8)
    } else {
        palette.background.weak.color
    };

    iced::widget::button::Style {
        background: if status == iced::widget::button::Status::Hovered {
            Some(hover_bg.into())
        } else {
            None
        },
        text_color: theme.palette().text,
        border: iced::Border { radius: 999.0.into(), ..Default::default() },
        ..Default::default()
    }
}

fn tab_bar_style(theme: &Theme, screen: Screen) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let base = palette.background.base.color;
    let hide_border = screen == Screen::Project || screen.shows_workspace_session_sidebar();
    let border_color = if is_dark_theme(theme) {
        palette.background.strong.color
    } else {
        palette.background.weak.color
    };

    iced::widget::container::Style {
        background: Some(base.into()),
        border: iced::Border {
            width: if hide_border { 0.0 } else { 1.0 },
            color: border_color,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn display_tab_label(label: &str, is_home: bool) -> String {
    let max_chars = if is_home { 22 } else { 24 };
    if label.chars().count() > max_chars {
        let mut display_label: String = label.chars().take(max_chars).collect();
        display_label.push_str("...");
        display_label
    } else {
        label.to_string()
    }
}

fn tab_label_style(theme: &Theme, active: bool, hovered: bool) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let active_bg = if is_dark {
        palette.background.strong.color.scale_alpha(0.85)
    } else {
        palette.background.weak.color.scale_alpha(0.35)
    };
    let hover_bg = if is_dark {
        palette.background.weak.color.scale_alpha(0.7)
    } else {
        palette.background.weak.color.scale_alpha(0.25)
    };
    let background = if active {
        active_bg
    } else if hovered {
        hover_bg
    } else {
        iced::Color::TRANSPARENT
    };
    let text_color = if active {
        theme.palette().text
    } else {
        theme.palette().text.scale_alpha(if is_dark { 0.78 } else { 0.55 })
    };

    iced::widget::container::Style {
        background: Some(background.into()),
        text_color: Some(text_color),
        border: iced::Border {
            radius: iced::border::Radius {
                top_left: 6.0,
                top_right: 6.0,
                bottom_left: 0.0,
                bottom_right: 0.0,
            },
            ..Default::default()
        },
        ..Default::default()
    }
}

/// 按可用宽度显示标签、新增按钮和溢出菜单。
///
/// - 过滤掉以 `"find:"` 开头的标签（这些是搜索功能的内部标签，不显示在标签栏中）
/// - 始终为新增标签页按钮预留位置
/// - 在项目页和带会话侧栏的页面隐藏标签栏边框，避免与下方的面板描边重叠
pub fn view(app: &State<'_>) -> Element<'static, Message> {
    let screen = app.screen;
    let bar = container(Element::new(strip::TabStrip::new(app)))
        .width(Length::Fill)
        .height(Length::Fixed(TAB_BAR_HEIGHT))
        .padding(iced::Padding { top: 4.0, right: 4.0, bottom: 0.0, left: 4.0 })
        .style(move |theme: &Theme| tab_bar_style(theme, screen));
    if let Some((id, position)) = app.context_menu
        && is_closable_main_tab(id)
        && let Some(index) = app.open_tabs.iter().position(|tab| tab.id == *id)
    {
        PointBelowOverlay::new(bar, tab_menu(app, index))
            .show(true)
            .global_anchor(*position)
            .within_window()
            .on_close(Message::TabContextMenu(None))
            .close_on_target_click(true)
            .capture_keyboard()
            .into()
    } else {
        bar.into()
    }
}

fn tab_menu(app: &State<'_>, index: usize) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let tab = &app.open_tabs[index];
    let id = &tab.id;
    let left = app.open_tabs[..index].iter().rfind(|tab| is_closable_main_tab(&tab.id));
    let right = app.open_tabs[index + 1..].iter().find(|tab| is_closable_main_tab(&tab.id));
    let action = |icon, label: &'static str, message: Option<Message>| {
        let enabled = message.is_some();
        let icon =
            widgets::icon_svg(icon).style(move |theme, _| widgets::icon_svg_style(theme, enabled));
        widgets::menu_item_icon_btn_with_action(
            icon.into(),
            i18n.__(label),
            None,
            message,
            std::convert::identity,
        )
    };
    let move_to = |target: &AppTab| Message::MoveTab(id.clone(), target.id.clone());
    let mut items = column![
        action(Icon::Pencil, "重命名", Some(Message::RenameTab(id.clone()))),
        action(Icon::ChevronLeft, "左移", left.map(move_to)),
        action(Icon::ChevronRight, "右移", right.map(move_to)),
    ];
    if let Some(resource_id) = parse_work_resource_tab_id(id)
        && tab.project_path.is_some()
    {
        items = items.push(action(
            Icon::ArrowDown,
            "移回工作区面板",
            Some(Message::MoveResourceTabToPanel(resource_id)),
        ));
    }
    let items = items
        .push(widgets::menu_separator())
        .push(action(Icon::Trash, "关闭", Some(Message::TabClosed(id.clone()))))
        .push(widgets::menu_separator())
        .push(action(
            Icon::ArrowLeft,
            "关闭左侧",
            left.map(|_| Message::CloseTabs(id.clone(), TabCloseScope::Left)),
        ))
        .push(action(
            Icon::ArrowRight,
            "关闭右侧",
            right.map(|_| Message::CloseTabs(id.clone(), TabCloseScope::Right)),
        ))
        .push(widgets::menu_separator())
        .push(action(
            Icon::XCircle,
            "关闭所有",
            Some(Message::CloseTabs(id.clone(), TabCloseScope::All)),
        ));
    widgets::menu_container(items.into())
}

/// 在关闭区域右上角绘制红色三角形和白色叉号。
#[derive(Debug, Clone, Copy)]
struct CloseCornerTriangle;

impl Program<Message> for CloseCornerTriangle {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());

        // 边界检查：如果绘制区域无效，返回空几何体
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return vec![frame.into_geometry()];
        }

        // 使用 iOS 系统红色作为三角形背景色
        let color = iced::Color::from_rgba8(255, 59, 48, 0.98);

        // 绘制右上角三角形路径
        let triangle = Path::new(|b| {
            b.move_to(Point::new(0.0, 0.0));
            b.line_to(Point::new(bounds.width, 0.0));
            b.line_to(Point::new(bounds.width, bounds.height));
            b.close();
        });

        frame.fill(&triangle, color);

        // 绘制白色"X"图标
        let w = bounds.width;
        let h = bounds.height;
        // X 图标中心点位置（偏向右上角）
        let cx = w * (2.0 / 3.0);
        let cy = h * (1.0 / 3.0);
        // X 图标大小，基于按钮尺寸的比例
        let s = w.min(h) * 0.18;
        let stroke = Stroke { width: 1.6, style: iced::Color::WHITE.into(), ..Stroke::default() };
        // 绘制 X 的两条对角线
        frame.stroke(&Path::line(Point::new(cx - s, cy - s), Point::new(cx + s, cy + s)), stroke);
        frame.stroke(&Path::line(Point::new(cx - s, cy + s), Point::new(cx + s, cy - s)), stroke);

        vec![frame.into_geometry()]
    }
}

fn tab_icon_svg(icon: Icon) -> Svg<'static> {
    match icon {
        Icon::Plus | Icon::Terminal | Icon::Globe | Icon::BarChartFill => {
            desktop_ui_controls::icons::icon_svg(icon, 14.0)
        }
        _ => file_tab_icon_svg(icon),
    }
}

/// 创建标签按钮；首页不可关闭，其他标签悬停时显示关闭角标。
///
/// - 首页标签（id == "home"）显示为房子图标，不可关闭
/// - 非首页标签在悬停时显示关闭按钮（右上角红色三角形 + X 图标）
/// - 标签标题过长时会被截断并添加省略号
/// - 活动标签和悬停标签有不同的背景色和文本颜色
fn tab_btn<'a>(
    id: String,
    label: String,
    icon: Option<Icon>,
    active: bool,
    hovered: bool,
) -> Element<'a, Message> {
    let is_home = id == "home";
    let close_btn_size = 18.0;
    let close_gap = 6.0;

    // 标签标题截断逻辑：首页标签最多22字符，其他标签最多24字符
    let display_label = display_tab_label(&label, is_home);

    // 关闭按钮：仅对非首页标签且悬停时显示
    let close_btn = if !is_home && hovered {
        // 创建透明背景的按钮，覆盖整个关闭区域
        let btn = button(container(Space::new()).width(Length::Fill).height(Length::Fill))
            .on_press(Message::TabClosed(id))
            .padding(0)
            .width(Length::Fixed(close_btn_size))
            .height(Length::Fixed(close_btn_size))
            .style(|_theme: &Theme, _status| iced::widget::button::Style {
                background: None,
                border: iced::Border::default(),
                ..Default::default()
            });

        // 将三角形背景和按钮叠加，定位到标签右上角
        Some(
            container(
                container(stack![
                    canvas(CloseCornerTriangle)
                        .width(Length::Fixed(close_btn_size))
                        .height(Length::Fixed(close_btn_size)),
                    btn
                ])
                .width(Length::Fixed(close_btn_size))
                .height(Length::Fixed(close_btn_size)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top)
            .padding(iced::Padding { top: 0.0, right: 0.0, ..Default::default() }),
        )
    } else {
        None
    };

    let label_inner: Element<'_, Message> = if is_home {
        let icon = Svg::new(assets::get_icon(Icon::Home))
            .width(Length::Fixed(16.0))
            .height(Length::Fixed(16.0))
            .style(move |theme: &Theme, _status| {
                // 活动标签图标不透明，非活动标签图标半透明
                let color = if active {
                    theme.palette().text
                } else {
                    theme.palette().text.scale_alpha(0.7)
                };
                iced::widget::svg::Style { color: Some(color) }
            });
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    } else {
        let label = text(display_label)
            .size(13)
            .align_y(iced::alignment::Vertical::Center)
            .align_x(iced::alignment::Horizontal::Center);
        if let Some(icon) = icon {
            iced::widget::row![tab_icon_svg(icon), label]
                .spacing(6)
                .align_y(iced::Alignment::Center)
                .into()
        } else {
            label.into()
        }
    };

    // 标签内容容器，设置内边距和样式
    let label_content = container(label_inner)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .padding(if is_home {
            // 首页标签固定内边距
            iced::Padding { left: 18.0, right: 18.0, top: 0.0, bottom: 0.0 }
        } else {
            // 其他标签根据关闭按钮大小调整内边距，避免文字与按钮重叠
            let p = close_btn_size + close_gap;
            iced::Padding { left: p, right: p, top: 0.0, bottom: 0.0 }
        })
        .style(move |theme: &Theme| tab_label_style(theme, active, hovered));

    // 叠加标签内容和关闭按钮（如果存在）
    let stack_content = if let Some(close) = close_btn {
        stack![label_content, close]
    } else {
        stack![label_content]
    };

    // The strip handles selection after the close button has had first chance at the press.
    container(stack_content).padding([0, 2]).width(Length::Shrink).height(Length::Fill).into()
}

#[cfg(test)]
#[path = "tab_bar_tests.rs"]
mod tab_bar_tests;
