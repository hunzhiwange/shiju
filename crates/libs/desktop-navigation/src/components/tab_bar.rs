use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::glass::{ChromeDensity, ResolvedGlassTokens};
use desktop_ui_controls::icons::{file_icon_svg, icon_svg};
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_workspace::views::project::utils::truncate_display_width;

use super::top_bar::Message;
use super::top_bar::types::AppTab;
use super::top_bar::widgets;
use crate::panel::tabs::{
    TabCloseScope, TabGroup, TabShortcut, is_closable_main_tab, parse_work_resource_tab_id,
};
use crate::ui_types::Screen;

mod strip;

#[derive(Clone, Copy)]
pub enum TabIcon {
    Themed(Icon),
    File(Icon),
}

impl TabIcon {
    pub fn svg(self, size: f32) -> Svg<'static> {
        match self {
            Self::Themed(icon) => icon_svg(icon, size),
            Self::File(icon) => file_icon_svg(icon, size),
        }
    }
}

#[derive(Clone, Copy)]
pub struct State<'a> {
    pub open_tabs: &'a [AppTab],
    pub tab_groups: &'a [TabGroup],
    pub aliases: &'a std::collections::HashMap<String, String>,
    pub tab_icons: &'a [(&'a str, TabIcon)],
    pub active_tab_id: &'a Option<String>,
    pub hovered_tab_id: &'a Option<String>,
    pub screen: Screen,
    pub desktop_locale: config_ui::DesktopLocale,
    pub projects_open: bool,
    pub overflow_open: bool,
    pub context_menu: Option<&'a (String, Point)>,
    pub can_duplicate: bool,
}

use iced::widget::canvas::{Frame, Geometry, Path, Program, Stroke};
use iced::widget::pane_grid::Direction;
use iced::widget::svg::Svg;
use iced::widget::{Space, button, canvas, column, container, scrollable, stack, text};
use iced::{Element, Length, Point, Rectangle, Renderer, Theme};

pub const TAB_BAR_HEIGHT: f32 = 36.0;
pub const TAB_BAR_MINIMAL_HEIGHT: f32 = 32.0;

pub const SPLIT_DIRECTIONS: [(Direction, Icon, &str); 4] = [
    (Direction::Left, Icon::ArrowLeft, "向左拆分"),
    (Direction::Right, Icon::ArrowRight, "向右拆分"),
    (Direction::Up, Icon::ArrowUp, "向上拆分"),
    (Direction::Down, Icon::ArrowDown, "向下拆分"),
];

pub fn tab_bar_height(tokens: Option<&ResolvedGlassTokens>) -> f32 {
    match tokens.map(|tokens| tokens.chrome_density) {
        Some(ChromeDensity::Minimal | ChromeDensity::Compact) => TAB_BAR_MINIMAL_HEIGHT,
        Some(ChromeDensity::Balanced) | None => TAB_BAR_HEIGHT,
    }
}

fn is_dark_theme(theme: &Theme) -> bool {
    let base = theme.extended_palette().background.base.color;
    let luma = 0.2126 * base.r + 0.7152 * base.g + 0.0722 * base.b;
    luma < 0.5
}

pub fn tab_bar_shows_bottom_hairline(screen: Screen) -> bool {
    !(screen == Screen::Project || screen.shows_workspace_session_sidebar())
}

pub fn tab_bar_glass_style(
    tokens: &ResolvedGlassTokens,
    _screen: Screen,
) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(tokens.topbar_bg)),
        text_color: Some(tokens.text_primary),
        border: iced::Border::default(),
        ..Default::default()
    }
}

fn tab_bar_style(theme: &Theme, screen: Screen) -> iced::widget::container::Style {
    tab_bar_glass_style(&widgets::default_glass_tokens(theme), screen)
}

fn tab_bar_bottom_hairline_style(tokens: &ResolvedGlassTokens) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(tokens.hairline)),
        ..Default::default()
    }
}

fn display_tab_label(label: &str) -> String {
    truncate_display_width(label, 7 * 2)
}

pub fn tab_label_glass_style(
    tokens: &ResolvedGlassTokens,
    active: bool,
    hovered: bool,
) -> iced::widget::container::Style {
    let radius = tokens.radius_sm.clamp(6.0, 9.0);
    if active {
        let base = tokens.tab_active_bg;
        let top = if tokens.is_dark {
            let lift = (tokens.inner_highlight.a * 0.45).clamp(0.03, 0.14);
            iced::Color {
                r: base.r + (1.0 - base.r) * lift,
                g: base.g + (1.0 - base.g) * lift,
                b: base.b + (1.0 - base.b) * lift,
                a: (base.a + 0.04).min(1.0),
            }
        } else {
            iced::Color {
                r: base.r + (1.0 - base.r) * 0.25,
                g: base.g + (1.0 - base.g) * 0.25,
                b: base.b + (1.0 - base.b) * 0.25,
                a: (base.a + 0.06).min(1.0),
            }
        };
        let border_color = if tokens.specular_top.a > 0.001 {
            iced::Color {
                r: tokens.hairline.r + (tokens.specular_top.r - tokens.hairline.r) * 0.30,
                g: tokens.hairline.g + (tokens.specular_top.g - tokens.hairline.g) * 0.30,
                b: tokens.hairline.b + (tokens.specular_top.b - tokens.hairline.b) * 0.30,
                a: tokens.hairline.a.max(if tokens.is_dark { 0.12 } else { 0.10 }),
            }
        } else {
            tokens.hairline
        };
        let background = iced::Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(iced::Degrees(180.0))
                .add_stop(0.0, top)
                .add_stop(1.0, base),
        ));
        let shadow = if tokens.is_dark {
            iced::Shadow::default()
        } else {
            iced::Shadow {
                color: iced::Color::from_rgb8(15, 23, 42).scale_alpha(0.05),
                offset: iced::Vector::new(0.0, 1.0),
                blur_radius: 4.0,
            }
        };
        iced::widget::container::Style {
            background: Some(background),
            text_color: Some(tokens.text_primary),
            border: iced::Border { width: 1.0, color: border_color, radius: radius.into() },
            shadow,
            ..Default::default()
        }
    } else if hovered {
        iced::widget::container::Style {
            background: Some(iced::Background::Color(tokens.tab_hover_bg)),
            text_color: Some(tokens.text_primary),
            border: iced::Border {
                width: 0.0,
                color: iced::Color::TRANSPARENT,
                radius: radius.into(),
            },
            ..Default::default()
        }
    } else {
        iced::widget::container::Style {
            background: Some(iced::Background::Color(iced::Color::TRANSPARENT)),
            text_color: Some(tokens.text_secondary),
            border: iced::Border {
                width: 0.0,
                color: iced::Color::TRANSPARENT,
                radius: radius.into(),
            },
            ..Default::default()
        }
    }
}

fn tab_label_style(theme: &Theme, active: bool, hovered: bool) -> iced::widget::container::Style {
    tab_label_glass_style(&widgets::default_glass_tokens(theme), active, hovered)
}

pub fn view(app: &State<'_>) -> Element<'static, Message> {
    view_with_glass(app, None)
}

pub fn view_with_glass(
    app: &State<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let screen = app.screen;
    let height = tab_bar_height(tokens);
    let minimal = tokens.is_some_and(|tokens| tokens.chrome_density == ChromeDensity::Minimal);
    let show_bottom_hairline = tab_bar_shows_bottom_hairline(screen);
    let bar_padding = if minimal {
        iced::Padding {
            top: 3.0,
            right: 4.0,
            bottom: if show_bottom_hairline { 2.0 } else { 3.0 },
            left: 4.0,
        }
    } else {
        iced::Padding {
            top: 4.0,
            right: 4.0,
            bottom: if show_bottom_hairline { 3.0 } else { 4.0 },
            left: 4.0,
        }
    };
    let strip = container(Element::new(strip::TabStrip::new_with_glass(app, tokens.cloned())))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(bar_padding);
    let bar_content: Element<'static, Message> = if show_bottom_hairline {
        let hairline_style = tokens.map(tab_bar_bottom_hairline_style);
        let hairline = container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(move |theme: &Theme| {
                hairline_style.unwrap_or_else(|| {
                    tab_bar_bottom_hairline_style(&widgets::default_glass_tokens(theme))
                })
            });
        column![strip, hairline].width(Length::Fill).height(Length::Fill).into()
    } else {
        strip.into()
    };
    let bar = container(bar_content).width(Length::Fill).height(Length::Fixed(height));
    let bar = if let Some(tokens) = tokens {
        let style = tab_bar_glass_style(tokens, screen);
        bar.style(move |_| style)
    } else {
        bar.style(move |theme: &Theme| tab_bar_style(theme, screen))
    };
    if let Some((id, position)) = app.context_menu
        && is_closable_main_tab(id)
        && let Some(index) = app.open_tabs.iter().position(|tab| tab.id == *id)
    {
        PointBelowOverlay::new(bar, tab_menu_with_glass(app, index, tokens))
            .show(true)
            .global_anchor(*position)
            .within_window()
            .on_close(Message::TabContextMenu(None))
            .context_menu()
            .into()
    } else {
        bar.into()
    }
}

struct TabMenuIcon {
    base: Svg<'static>,
    hovered: Svg<'static>,
    enabled: bool,
}

impl TabMenuIcon {
    fn new(icon: Icon, enabled: bool) -> Self {
        Self {
            base: widgets::icon_svg(icon)
                .style(move |theme, _| widgets::icon_svg_style(theme, enabled)),
            hovered: widgets::icon_svg(icon)
                .style(|_, _| iced::widget::svg::Style { color: Some(iced::Color::WHITE) }),
            enabled,
        }
    }
}

impl iced::advanced::Widget<Message, Theme, Renderer> for TabMenuIcon {
    fn size(&self) -> iced::Size<Length> {
        <Svg<'static> as iced::advanced::Widget<Message, Theme, Renderer>>::size(&self.base)
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        <Svg<'static> as iced::advanced::Widget<Message, Theme, Renderer>>::layout(
            &mut self.base,
            tree,
            renderer,
            limits,
        )
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::advanced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let icon =
            if !is_dark_theme(theme) && self.enabled && style.text_color == iced::Color::WHITE {
                &self.hovered
            } else {
                &self.base
            };
        <Svg<'static> as iced::advanced::Widget<Message, Theme, Renderer>>::draw(
            icon, tree, renderer, theme, style, layout, cursor, viewport,
        );
    }
}

#[cfg(test)]
fn tab_menu(app: &State<'_>, index: usize) -> Element<'static, Message> {
    tab_menu_with_glass(app, index, None)
}

fn tab_menu_with_glass(
    app: &State<'_>,
    index: usize,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let tab = &app.open_tabs[index];
    let id = &tab.id;
    let group = app.tab_groups.iter().find(|group| group.header() == id);
    let left = app.open_tabs[..index].iter().rfind(|tab| is_closable_main_tab(&tab.id));
    let right = app.open_tabs[index + 1..].iter().find(|tab| is_closable_main_tab(&tab.id));
    let action = |icon, label: &'static str, message: Option<Message>| {
        let enabled = message.is_some();
        let shortcut = match &message {
            Some(Message::SplitTab(_, direction)) => TabShortcut::Split(*direction).hint(),
            Some(Message::CloseSubtab(_)) => TabShortcut::Close.hint(),
            Some(Message::TabClosed(_)) if group.is_none() => TabShortcut::Close.hint(),
            _ => None,
        };
        widgets::menu_item_icon_btn_with_action(
            Element::new(TabMenuIcon::new(icon, enabled)),
            i18n.__(label),
            shortcut,
            message,
            std::convert::identity,
        )
    };
    let move_to = |target: &AppTab| Message::MoveTab(id.clone(), target.id.clone());
    let mut items = column![action(Icon::Pencil, "重命名", Some(Message::RenameTab(id.clone())))];
    if group.is_none() && app.can_duplicate {
        items = items.push(action(Icon::Copy, "复制", Some(Message::DuplicateTab(id.clone()))));
    }
    items = items
        .push(action(Icon::ChevronLeft, "左移", left.map(move_to)))
        .push(action(Icon::ChevronRight, "右移", right.map(move_to)))
        .push(widgets::menu_separator());
    for (direction, icon, label) in SPLIT_DIRECTIONS {
        items = items.push(action(icon, label, Some(Message::SplitTab(id.clone(), direction))));
    }
    items = items.push(action(Icon::Plus, "新建子标签页", Some(Message::NewSubtab(id.clone()))));
    if let Some(resource_id) = parse_work_resource_tab_id(id)
        && tab.project_path.is_some()
    {
        items = items.push(action(
            Icon::ArrowDown,
            "移回工作区面板",
            Some(Message::MoveResourceTabToPanel(resource_id)),
        ));
    }
    items = items.push(widgets::menu_separator());
    if let Some(group) = group {
        items = items.push(action(
            Icon::X,
            "关闭子标签",
            Some(Message::CloseSubtab(group.focused().to_owned())),
        ));
    }
    let close_label = if group.is_some() { "关闭分组" } else { "关闭" };
    let items = items
        .push(action(Icon::Trash, close_label, Some(Message::TabClosed(id.clone()))))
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
    let items = scrollable(container(items).padding([0, 7])).height(Length::Shrink).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    );
    match tokens {
        Some(tokens) => widgets::menu_container_with_glass(items.into(), tokens),
        None => widgets::menu_container(items.into()),
    }
}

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

        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return vec![frame.into_geometry()];
        }

        let color = iced::Color::from_rgba8(255, 59, 48, 0.98);

        let triangle = Path::new(|b| {
            b.move_to(Point::new(0.0, 0.0));
            b.line_to(Point::new(bounds.width, 0.0));
            b.line_to(Point::new(bounds.width, bounds.height));
            b.close();
        });

        frame.fill(&triangle, color);

        let w = bounds.width;
        let h = bounds.height;
        let cx = w * (2.0 / 3.0);
        let cy = h * (1.0 / 3.0);
        let s = w.min(h) * 0.18;
        let stroke = Stroke { width: 1.6, style: iced::Color::WHITE.into(), ..Stroke::default() };
        frame.stroke(&Path::line(Point::new(cx - s, cy - s), Point::new(cx + s, cy + s)), stroke);
        frame.stroke(&Path::line(Point::new(cx - s, cy + s), Point::new(cx + s, cy - s)), stroke);

        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
fn tab_btn<'a>(
    id: String,
    label: String,
    icon: Option<TabIcon>,
    picker: Option<Element<'a, Message>>,
    active: bool,
    hovered: bool,
) -> Element<'a, Message> {
    tab_btn_with_glass(id, label, icon, picker, active, hovered, None)
}

fn tab_btn_with_glass<'a>(
    id: String,
    label: String,
    icon: Option<TabIcon>,
    picker: Option<Element<'a, Message>>,
    active: bool,
    hovered: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, Message> {
    let is_home = id == "home";
    let minimal = tokens.is_some_and(|tokens| tokens.chrome_density == ChromeDensity::Minimal);
    let close_btn_size = 18.0;
    let close_gap = if minimal { 3.0 } else { 6.0 };

    let close_btn = if !is_home && hovered {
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

    let home_icon_color = tokens
        .map(|tokens| if active || hovered { tokens.text_primary } else { tokens.text_secondary });
    let label_inner: Element<'_, Message> = if is_home {
        let icon = Svg::new(assets::get_icon(Icon::Home))
            .width(Length::Fixed(16.0))
            .height(Length::Fixed(16.0))
            .style(move |theme: &Theme, _status| {
                let color = home_icon_color.unwrap_or_else(|| {
                    if active || hovered {
                        theme.palette().text
                    } else {
                        theme.palette().text.scale_alpha(0.72)
                    }
                });
                iced::widget::svg::Style { color: Some(color) }
            });
        container(icon)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .into()
    } else {
        let label = text(display_tab_label(&label))
            .size(13)
            .align_y(iced::alignment::Vertical::Center)
            .align_x(iced::alignment::Horizontal::Center);
        if let Some(icon) = icon {
            iced::widget::row![icon.svg(14.0), label]
                .spacing(6)
                .align_y(iced::Alignment::Center)
                .into()
        } else {
            label.into()
        }
    };

    let label_inner = if let Some(picker) = picker {
        iced::widget::row![label_inner, picker].spacing(4).align_y(iced::Alignment::Center).into()
    } else {
        label_inner
    };
    let home_pad = if minimal { 14.0 } else { 18.0 };
    let label_content = container(label_inner)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .padding(if is_home {
            iced::Padding { left: home_pad, right: home_pad, top: 0.0, bottom: 0.0 }
        } else {
            let p = close_btn_size + close_gap;
            iced::Padding { left: p, right: p, top: 0.0, bottom: 0.0 }
        });
    let label_content = if let Some(tokens) = tokens {
        let style = tab_label_glass_style(tokens, active, hovered);
        label_content.style(move |_| style)
    } else {
        label_content.style(move |theme: &Theme| tab_label_style(theme, active, hovered))
    };

    let stack_content = if let Some(close) = close_btn {
        stack![label_content, close]
    } else {
        stack![label_content]
    };

    let outer_pad = if minimal { [0, 1] } else { [0, 2] };
    container(stack_content).padding(outer_pad).width(Length::Shrink).height(Length::Fill).into()
}

#[cfg(test)]
#[path = "tab_bar_tests.rs"]
mod tab_bar_tests;
