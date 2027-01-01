use std::path::Path;

use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer, widget};
use iced::widget::svg;
use iced::widget::tooltip::{Position as TooltipPosition, Tooltip};
use iced::widget::{Space, button, column, container, mouse_area, responsive, row, text};
use iced::{
    Background, Border, Color, Element, Event, Length, Padding, Rectangle, Renderer, Size, Theme,
    Vector,
};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::icons::file_icon_svg;
use desktop_ui_controls::system_settings_common::settings_divider_style;
use desktop_ui_controls::tooltip::tooltip_dark_style;

use super::super::handles::HResizeHandle;
use super::styles::{default_glass_tokens, work_resources_panel_style};
use super::subagents;

// Two 24px mode buttons, 36px search, 8px gaps and 38px total horizontal padding.
pub const MIN_FILE_MANAGER_WIDTH: f32 = 130.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceBodyKind {
    Overview,
    Subagents,
    WorkspaceFiles,
    Browser,
    Dynamic(u64),
}

pub struct OverviewModel {
    pub project_name: String,
    pub project_path: String,
    pub session_title: String,
    pub session_count: usize,
    pub changed_files: usize,
    pub branch: String,
    pub is_git_repo: bool,
}

pub fn active_session_title<'a>(
    active: Option<&str>,
    mut sessions: impl Iterator<Item = (&'a str, &'a str)>,
    locale: config_ui::DesktopLocale,
) -> String {
    let i18n = desktop_i18n::I18n::new(locale);
    let Some(id) = active else {
        return i18n.__("暂无活动会话").into();
    };
    sessions
        .find_map(|(key, title)| (key == id).then_some(title.trim()))
        .filter(|title| !title.is_empty())
        .unwrap_or(i18n.__("未命名会话"))
        .into()
}
pub fn overview_model(
    project_path: Option<&str>,
    session_title: String,
    cached_count: Option<usize>,
    session_directories: impl Iterator<Item = impl AsRef<str>>,
    changed_files: usize,
    branch: Option<&str>,
    is_git_repo: bool,
    locale: config_ui::DesktopLocale,
) -> OverviewModel {
    let i18n = desktop_i18n::I18n::new(locale);
    let path = project_path.unwrap_or_default();
    let project_name = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(i18n.__("未打开项目"))
        .into();
    let session_count = cached_count.unwrap_or_else(|| {
        project_path.map_or(0, |path| {
            session_directories.filter(|directory| directory.as_ref() == path).count()
        })
    });
    OverviewModel {
        project_name,
        project_path: path.into(),
        session_title,
        session_count,
        changed_files,
        is_git_repo,
        branch: branch.unwrap_or(i18n.__("未获取")).into(),
    }
}
#[derive(Clone, Copy)]
pub enum ResourceEvent {
    ModeSelected(ResourceBodyKind),
    FileManagerDragStarted { width: f32, min_width: f32, max_width: f32 },
    FloatingToggled,
    HalfFullscreenToggled,
    FullscreenToggled,
    PanelToggled,
}
fn panel_style(theme: &Theme) -> container::Style {
    work_resources_panel_style(theme)
}

fn translucent_panel_style(theme: &Theme) -> container::Style {
    let mut style = work_resources_panel_style(theme);
    let alpha = if theme.extended_palette().is_dark { 0.72 } else { 0.66 };
    if let Some(Background::Color(color)) = style.background {
        style.background = Some(Background::Color(iced::Color { a: alpha, ..color }));
    }
    style
}

fn card_style(theme: &Theme) -> container::Style {
    let tokens = default_glass_tokens(theme);
    container::Style {
        background: Some(Background::Color(tokens.glass_card_bottom)),
        border: Border { width: 1.0, color: tokens.hairline, radius: tokens.radius_md.into() },
        ..Default::default()
    }
}

fn selector_style(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style + Copy {
    move |theme, status| {
        let tokens = default_glass_tokens(theme);
        let background = if active || status == button::Status::Pressed {
            Some(tokens.sidebar_active_pill)
        } else if status == button::Status::Hovered {
            Some(tokens.sidebar_hover_pill)
        } else {
            None
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: if active
                || matches!(status, button::Status::Hovered | button::Status::Pressed)
            {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
            border: Border {
                radius: tokens.radius_md.clamp(8.0, 10.0).into(),
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

fn selector_button<Message: Clone + 'static>(
    label: impl Into<String>,
    mode: ResourceBodyKind,
    active: ResourceBodyKind,
    event: fn(ResourceEvent) -> Message,
    file_icon: Option<Icon>,
) -> Element<'static, Message> {
    let mut content = row![].spacing(5).align_y(iced::Alignment::Center);
    if let Some(icon) = file_icon {
        content = content.push(file_icon_svg(icon, 14.0));
    } else if mode == ResourceBodyKind::Subagents {
        content = content.push(resource_header_icon(Icon::Robot));
    }
    button(content.push(text(label.into()).size(12)))
        .on_press(event(ResourceEvent::ModeSelected(mode)))
        .padding([6, 8])
        .style(selector_style(mode == active))
        .into()
}

fn resource_header_icons(fullscreen: bool) -> [Icon; 3] {
    [
        Icon::LayoutTextWindow,
        if fullscreen { Icon::FullscreenExit } else { Icon::Fullscreen },
        Icon::LayoutSidebarReverse,
    ]
}

pub const NEW_TAB_SHORTCUT: &str = if cfg!(target_os = "macos") { "⌘T" } else { "Ctrl+T" };
pub const NEW_TAB_SIZE: f32 = 28.0;
const FULLSCREEN_SHORTCUT: &str =
    if cfg!(target_os = "macos") { "⇧⌘F" } else { "Ctrl+Shift+F" };
const TOGGLE_PANEL_SHORTCUT: &str =
    if cfg!(target_os = "macos") { "⇧⌘B" } else { "Ctrl+Shift+B" };

pub fn resource_tooltip<'a, Message: Clone + 'a>(
    control: impl Into<Element<'a, Message>>,
    label: impl text::IntoFragment<'a>,
    shortcut: Option<&'static str>,
) -> Element<'a, Message> {
    let badge = shortcut.map(|keys| {
        container(text(keys).size(11)).padding([2, 5]).style(|_| container::Style {
            background: Some(Color::WHITE.scale_alpha(0.19).into()),
            border: Border { radius: 4.0.into(), ..Border::default() },
            ..Default::default()
        })
    });
    let content = row![text(label).size(12), badge].spacing(7).align_y(iced::Alignment::Center);
    Tooltip::new(
        control,
        container(content).padding([5, 8]).style(tooltip_dark_style),
        TooltipPosition::Bottom,
    )
    .gap(5)
    .into()
}

pub fn new_tab_button<Message: Clone + 'static>(message: Message) -> Element<'static, Message> {
    let plus = resource_header_icon(Icon::Plus);
    button(container(plus).center(Length::Fill))
        .on_press(message)
        .width(NEW_TAB_SIZE)
        .height(NEW_TAB_SIZE)
        .padding(0)
        .style(desktop_ui_controls::system_settings_common::icons::icon_btn_style)
        .into()
}

fn resource_header_icon(icon: Icon) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(icon))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(|theme: &Theme, _status| svg::Style {
            color: Some(theme.palette().text.scale_alpha(0.86)),
        })
}

pub fn floating_button<Message: Clone + 'static>(
    i18n: desktop_i18n::I18n,
    floating: bool,
    message: Message,
) -> Element<'static, Message> {
    resource_header_icon_button(
        Icon::PinAngleFill,
        if floating { i18n.__("固定文件面板") } else { i18n.__("浮动文件面板") },
        None,
        !floating,
        message,
    )
}

fn resource_header_icon_button<Message: Clone + 'static>(
    icon: Icon,
    label: &'static str,
    shortcut: Option<&'static str>,
    active: bool,
    message: Message,
) -> Element<'static, Message> {
    let control = button(resource_header_icon(icon))
        .on_press(message)
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(28.0))
        .padding(7)
        .style(move |theme, status| {
            let mut style = selector_style(active)(theme, status);
            style.border.radius = 14.0.into();
            style
        });

    resource_tooltip(control, label, shortcut)
}

fn overview_card<'a, Message: 'a>(
    label: &'static str,
    value: impl Into<String>,
) -> Element<'a, Message> {
    container(
        column![
            text(label).size(11).style(|theme: &Theme| text::Style {
                color: Some(theme.palette().text.scale_alpha(0.56)),
            }),
            text(value.into()).size(14),
        ]
        .spacing(5),
    )
    .width(Length::Fill)
    .padding([11, 12])
    .style(card_style)
    .into()
}

pub fn overview<Message: 'static>(
    model: OverviewModel,
    locale: config_ui::DesktopLocale,
) -> Element<'static, Message> {
    let mut content = column![
        text(model.project_name).size(20),
        text(if model.project_path.is_empty() {
            desktop_i18n::I18n::new(locale).__("请选择项目以查看资源").to_string()
        } else {
            model.project_path
        })
        .size(12)
        .style(|theme: &Theme| text::Style { color: Some(theme.palette().text.scale_alpha(0.58)) }),
        row![
            overview_card(desktop_i18n::I18n::new(locale).__("当前会话"), model.session_title),
            overview_card(
                desktop_i18n::I18n::new(locale).__("项目会话"),
                model.session_count.to_string()
            ),
        ]
        .spacing(10),
    ]
    .spacing(12)
    .width(Length::Fill);
    if model.is_git_repo {
        content = content.push(
            row![
                overview_card(desktop_i18n::I18n::new(locale).__("Git 分支"), model.branch),
                overview_card(
                    desktop_i18n::I18n::new(locale).__("工作区更改"),
                    model.changed_files.to_string()
                ),
            ]
            .spacing(10),
        );
    }
    content.into()
}

pub fn workspace_files<'a, Message: Clone + 'a>(
    file_manager_width: f32,
    file_tree_left: bool,
    panes: impl Fn() -> (Element<'a, Message>, Element<'a, Message>) + 'a,
    event: fn(ResourceEvent) -> Message,
) -> Element<'a, Message> {
    responsive(move |size| {
        let available = (size.width - HResizeHandle::HIT_WIDTH).max(0.0);
        let preview_min = 180.0_f32.min(available / 3.0);
        let min_width = MIN_FILE_MANAGER_WIDTH.min(preview_min);
        let max_width = 600.0_f32.min(available - preview_min);
        let width = file_manager_width.clamp(min_width, max_width);

        let (preview, files) = panes();
        let preview_padding = Padding::from([2, 0]);
        let file_manager = container(files)
            .width(Length::Fixed(width))
            .height(Length::Fill)
            .padding(Padding::from(6).top(preview_padding.top))
            .clip(true);
        let line =
            container(Space::new()).width(1).height(Length::Fill).style(settings_divider_style);
        let divider = mouse_area(container(line).center_x(Length::Fixed(HResizeHandle::HIT_WIDTH)))
            .interaction(iced::mouse::Interaction::ResizingHorizontally)
            .on_press(event(ResourceEvent::FileManagerDragStarted { width, min_width, max_width }));
        let preview = container(preview)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(preview_padding)
            .clip(true);

        let panes = if file_tree_left {
            row![file_manager, divider, preview]
        } else {
            row![preview, divider, file_manager]
        };
        panes.width(Length::Fill).height(Length::Fill).into()
    })
    .into()
}

pub struct ResourceTabs<'a, Message> {
    pub files_floating: Option<bool>,
    pub show_browser: bool,
    pub browser_title: Option<&'a str>,
    pub workspace_file_icon: Icon,
    pub additional: Option<Box<dyn Fn() -> (Element<'a, Message>, f32) + 'a>>,
}

fn abbreviated_page_title(title: &str) -> String {
    let mut chars = title.chars();
    let mut label: String = chars.by_ref().take(5).collect();
    if chars.next().is_some() {
        label.push('…');
    }
    label
}

pub fn view<'a, Message: Clone + 'static>(
    resource_mode: ResourceBodyKind,
    fullscreen: bool,
    half_fullscreen: bool,
    locale: config_ui::DesktopLocale,
    body: Element<'a, Message>,
    subagent_refresh: Option<Message>,
    tabs: ResourceTabs<'a, Message>,
    event: fn(ResourceEvent) -> Message,
) -> Element<'a, Message> {
    view_with_translucent_backdrop(
        resource_mode,
        fullscreen,
        half_fullscreen,
        locale,
        body,
        subagent_refresh,
        tabs,
        event,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn view_with_translucent_backdrop<'a, Message: Clone + 'static>(
    resource_mode: ResourceBodyKind,
    fullscreen: bool,
    half_fullscreen: bool,
    locale: config_ui::DesktopLocale,
    body: Element<'a, Message>,
    subagent_refresh: Option<Message>,
    tabs: ResourceTabs<'a, Message>,
    event: fn(ResourceEvent) -> Message,
    translucent_backdrop: bool,
) -> Element<'a, Message> {
    let showing_subagents = resource_mode == ResourceBodyKind::Subagents;
    let build_header = |inline| {
        header(
            resource_mode,
            fullscreen,
            half_fullscreen,
            locale,
            subagent_refresh.clone(),
            &tabs,
            event,
            inline,
        )
    };
    let selector = if tabs.additional.is_some() {
        let (inline, min_strip_width) = build_header(true);
        Element::new(ResourceHeader {
            layouts: [inline, build_header(false).0],
            active: 0,
            min_strip_width,
        })
    } else {
        build_header(false).0
    };
    let mut panel = column![container(selector).width(Length::Fill).padding([7, 8])];
    if showing_subagents {
        panel = panel.push(subagents::separator());
    }

    let body_padding: [u16; 2] =
        if resource_mode == ResourceBodyKind::WorkspaceFiles { [3, 8] } else { [8, 10] };
    container(
        panel
            .push(
                container(body)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(body_padding)
                    .clip(true),
            )
            .spacing(2)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(if translucent_backdrop { translucent_panel_style } else { panel_style })
    .into()
}

fn header<'a, Message: Clone + 'static>(
    resource_mode: ResourceBodyKind,
    fullscreen: bool,
    half_fullscreen: bool,
    locale: config_ui::DesktopLocale,
    subagent_refresh: Option<Message>,
    tabs: &ResourceTabs<'a, Message>,
    event: fn(ResourceEvent) -> Message,
    inline: bool,
) -> (Element<'a, Message>, f32) {
    let [half_fullscreen_icon, fullscreen_icon, collapse_icon] = resource_header_icons(fullscreen);
    let i18n = desktop_i18n::I18n::new(locale);
    let mut modes = row![
        selector_button(i18n.__("概览"), ResourceBodyKind::Overview, resource_mode, event, None),
        selector_button(
            i18n.__("工作空间文件"),
            ResourceBodyKind::WorkspaceFiles,
            resource_mode,
            event,
            Some(tabs.workspace_file_icon),
        ),
    ];
    if subagent_refresh.is_some() {
        modes = modes.push(selector_button(
            i18n.__("子智能体列表"),
            ResourceBodyKind::Subagents,
            resource_mode,
            event,
            None,
        ));
    }
    if tabs.show_browser {
        let title = tabs.browser_title.filter(|title| !title.trim().is_empty());
        let browser = selector_button(
            title.map_or_else(|| i18n.__("浏览器").to_owned(), abbreviated_page_title),
            ResourceBodyKind::Browser,
            resource_mode,
            event,
            None,
        );
        modes = if let Some(title) = title {
            modes.push(resource_tooltip(browser, title, None))
        } else {
            modes.push(browser)
        };
    }
    let modes = modes.spacing(4).align_y(iced::Alignment::Center);
    let floating = tabs
        .files_floating
        .map(|active| floating_button(i18n, active, event(ResourceEvent::FloatingToggled)));
    let mut controls = row![
        floating,
        resource_header_icon_button(
            half_fullscreen_icon,
            if half_fullscreen { i18n.__("退出半屏") } else { i18n.__("半屏") },
            None,
            half_fullscreen,
            event(ResourceEvent::HalfFullscreenToggled),
        ),
        resource_header_icon_button(
            fullscreen_icon,
            if fullscreen { i18n.__("退出全屏") } else { i18n.__("全屏") },
            Some(FULLSCREEN_SHORTCUT),
            fullscreen,
            event(ResourceEvent::FullscreenToggled),
        ),
        resource_header_icon_button(
            collapse_icon,
            i18n.__("隐藏资源面板"),
            Some(TOGGLE_PANEL_SHORTCUT),
            false,
            event(ResourceEvent::PanelToggled),
        ),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center);
    let showing_subagents = resource_mode == ResourceBodyKind::Subagents;
    if showing_subagents {
        controls = controls.push(subagents::refresh_button(i18n, subagent_refresh));
    }
    let (additional, min_strip_width) = tabs.additional.as_ref().map_or((None, 0.0), |build| {
        let (strip, width) = build();
        (Some(container(strip).width(Length::Fill)), width)
    });
    let content = match (inline, additional) {
        (true, Some(additional)) => row![modes, additional, controls]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .width(Length::Fill)
            .into(),
        (false, Some(additional)) => {
            let modes = modes.width(Length::Fill).wrap().vertical_spacing(4);
            let tabs = row![additional, controls.wrap()]
                .spacing(4)
                .align_y(iced::Alignment::Center)
                .width(Length::Fill);
            column![modes, tabs].spacing(4).width(Length::Fill).into()
        }
        (_, None) if tabs.files_floating.is_some() => row![modes.wrap(), controls.wrap()]
            .width(Length::Fill)
            .spacing(4)
            .wrap()
            .align_x(iced::alignment::Horizontal::Right)
            .into(),
        (_, None) => row![modes.width(Length::Fill).wrap().vertical_spacing(4), controls]
            .spacing(4)
            .align_y(iced::Alignment::Center)
            .width(Length::Fill)
            .into(),
    };
    (content, min_strip_width)
}

struct ResourceHeader<'a, Message> {
    layouts: [Element<'a, Message>; 2],
    active: usize,
    min_strip_width: f32,
}

impl<Message> Widget<Message, Theme, Renderer> for ResourceHeader<'_, Message> {
    fn tag(&self) -> widget::tree::Tag {
        widget::tree::Tag::of::<ResourceHeader<'static, ()>>()
    }

    fn children(&self) -> Vec<widget::Tree> {
        self.layouts.iter().map(widget::Tree::new).collect()
    }

    fn diff(&self, tree: &mut widget::Tree) {
        tree.diff_children(&self.layouts);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let inline =
            self.layouts[0].as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        if inline.children()[1].size().width >= self.min_strip_width {
            self.active = 0;
            inline
        } else {
            self.active = 1;
            self.layouts[1].as_widget_mut().layout(&mut tree.children[1], renderer, limits)
        }
    }

    fn operate(
        &mut self,
        tree: &mut widget::Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn widget::Operation,
    ) {
        self.layouts[self.active].as_widget_mut().operate(
            &mut tree.children[self.active],
            layout,
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut widget::Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.layouts[self.active].as_widget_mut().update(
            &mut tree.children[self.active],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn draw(
        &self,
        tree: &widget::Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.layouts[self.active].as_widget().draw(
            &tree.children[self.active],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &widget::Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.layouts[self.active].as_widget().mouse_interaction(
            &tree.children[self.active],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut widget::Tree,
        layout: Layout<'a>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.layouts[self.active].as_widget_mut().overlay(
            &mut tree.children[self.active],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

#[cfg(test)]
#[path = "work_resources_tests.rs"]
mod work_resources_tests;
