use iced::advanced::{Layout, Widget, layout, mouse, renderer, widget};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position, Tooltip};
use iced::widget::{Column, column, container, mouse_area, scrollable, text};
use iced::{Element, Length, Radians, Rectangle, Renderer, Size, Theme};

use desktop_assets::assets::Icon;
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_ui_controls::overlays::SideOverlay;
use desktop_i18n::I18n;
use super::events::*;
use super::presentation::WORK_SIDEBAR_RAIL_WIDTH;
use super::{NavigationPage, ViewInput, WORK_SIDEBAR_BORDER_OVERLAP, navigation_selection_style};

#[cfg(not(target_arch = "wasm32"))]
use super::expert_hub_message;
use super::{
    WORK_SIDEBAR_SCROLLBAR_WIDTH, agent_settings_message, filter_control, icon_control,
    more_menu_action, more_menu_divider, more_menu_items, more_menu_style, navigation_icon_enabled,
    navigation_specs, project_create_message, project_navigation_message, refresh_all_control,
    search_control, sidebar_style, sidebar_toggle_control, task_pool_control,
};

const CONTROL_SIZE: f32 = 36.0;

pub(super) fn view(app: &ViewInput<'_>) -> Element<'static, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let navigation = column![control(
        i18n,
        "聊天",
        Icon::ChatTextFill,
        Some(Message::View(ViewMessage::WorkProjectHome)),
        app.navigation_page == Some(NavigationPage::Home),
    )];
    let (label, icon, _) = navigation_specs()[1];
    let navigation = navigation.push(control(
        i18n,
        label,
        icon,
        Some(agent_settings_message()),
        app.navigation_page == Some(NavigationPage::Agents),
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let navigation = navigation.extend(desktop_ui_controls::shiju_cloud_enabled().then(|| control(
        i18n, "数字员工", Icon::Person, Some(Message::DigitalEmployees),
        app.navigation_page == Some(NavigationPage::DigitalEmployees),
    )));
    let controls = navigation
        .push(control(
            i18n,
            "定时任务",
            Icon::Clock,
            Some(Message::View(ViewMessage::OpenCron)),
            app.navigation_page == Some(NavigationPage::Cron),
        ))
        .push(more_control(app, i18n))
        .push(container(more_menu_divider()).width(Length::Fixed(24.0)))
        .push(refresh_all_control(app))
        .push(task_pool_control(app))
        .push(search_control(i18n))
        .push(filter_control(app))
        .push(sidebar_toggle_control(app))
        .spacing(6)
        .align_x(iced::Alignment::Center)
        .width(Length::Fill);
    container(controls)
        .width(Length::Fixed(WORK_SIDEBAR_RAIL_WIDTH + WORK_SIDEBAR_BORDER_OVERLAP))
        .height(Length::Fill)
        .padding(iced::Padding {
            right: 9.0 + WORK_SIDEBAR_BORDER_OVERLAP,
            ..[10, 9].into()
        })
        .style(sidebar_style)
        .into()
}

fn control(
    i18n: I18n,
    label: &'static str,
    icon: Icon,
    message: Option<Message>,
    selected: bool,
) -> Element<'static, Message> {
    let icon = navigation_icon_enabled(icon, message.is_some());
    let mut button = icon_control(icon, message, false, CONTROL_SIZE);
    if selected {
        button = button.style(|theme, status| navigation_selection_style(theme, status, true));
    }
    Tooltip::new(
        button,
        container(text(i18n.__(label)).size(12)).padding([6, 8]).style(tooltip_dark_style),
        Position::Right,
    )
    .gap(8)
    .into()
}

fn more_control(app: &ViewInput<'_>, i18n: I18n) -> Element<'static, Message> {
    let icon = navigation_icon_enabled(Icon::DotsThreeVertical, true)
        .rotation(Radians(std::f32::consts::FRAC_PI_2));
    let open = Message::View(ViewMessage::WorkSidebarMoreOpened);
    let close = Message::View(ViewMessage::WorkSidebarMoreClosed);
    let more_open = app.work_sidebar_more_open;
    let selected = matches!(
        app.navigation_page,
        Some(NavigationPage::Projects | NavigationPage::ShijuApps | NavigationPage::ShijuSkills
            | NavigationPage::ExpertHub | NavigationPage::Knowledge)
    );
    let trigger = mouse_area(icon_control(
        icon,
        Some(open.clone()),
        app.work_sidebar_more_open,
        CONTROL_SIZE,
    ).style(move |theme, status| {
        if selected { navigation_selection_style(theme, status, true) }
        else { super::header_control_style(more_open)(theme, status) }
    }))
    .on_enter(open);
    SideOverlay::new(trigger, more_menu(i18n))
        .show(app.work_sidebar_more_open)
        .gap(12.0)
        .on_close(close.clone())
        .on_mouse_exit(close)
        .into()
}

fn more_menu(i18n: I18n) -> Element<'static, Message> {
    let items = column![
        Element::new(MenuWidth(more_menu_rows(i18n, Length::Shrink))),
        more_menu_rows(i18n, Length::Fill),
    ]
    .width(Length::Shrink)
    .padding([0, 14]);
    let scroll = scrollable(items).direction(Direction::Vertical(
        Scrollbar::new()
            .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .margin(3),
    ));

    container(scroll).padding([12, 0]).style(more_menu_style).into()
}

fn more_menu_rows(i18n: I18n, width: Length) -> Column<'static, Message> {
    let specs = navigation_specs();
    let content = column![
        more_menu_action(i18n, specs[2].0, specs[2].1, project_navigation_message(), width),
        more_menu_action(i18n, "新建项目", Icon::Plus, project_create_message(), width),
    ];
    #[cfg(not(target_arch = "wasm32"))]
    let content = content
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| more_menu_action(
            i18n,
            specs[3].0,
            specs[3].1,
            Message::ShijuApps(ShijuAppsMessage::Open),
            width,
        )))
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| more_menu_action(
            i18n,
            specs[4].0,
            specs[4].1,
            Message::SkillHub(SkillHubMessage::OpenShijuSkills),
            width,
        )))
        .push(more_menu_action(
            i18n,
            specs[5].0,
            specs[5].1,
            Message::SkillHub(SkillHubMessage::Open),
            width,
        ))
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| more_menu_action(
            i18n,
            specs[7].0,
            specs[7].1,
            expert_hub_message(ExpertHubSection::Knowledge),
            width,
        )));

    content.push(more_menu_divider()).push(more_menu_items(i18n, width)).spacing(3).width(width)
}

struct MenuWidth(Column<'static, Message>);

impl Widget<Message, Theme, Renderer> for MenuWidth {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn children(&self) -> Vec<widget::Tree> {
        self.0.children()
    }

    fn diff(&self, tree: &mut widget::Tree) {
        self.0.diff(tree);
    }

    fn layout(
        &mut self,
        tree: &mut widget::Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let rows = self.0.layout(tree, renderer, limits);
        layout::Node::new(Size::new(rows.size().width, 0.0))
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}
