use iced::advanced::{Layout, Widget, layout, mouse, renderer, widget};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::tooltip::{Position, Tooltip};
use iced::widget::{Column, column, container, mouse_area, scrollable, text};
use iced::{Border, Element, Length, Radians, Rectangle, Renderer, Size, Theme};

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::glass::ResolvedGlassTokens;
use desktop_ui_controls::overlays::SideOverlay;
use desktop_ui_controls::tooltip::{tooltip_glass_style, tooltip_style};

use super::events::*;
use super::presentation::WORK_SIDEBAR_RAIL_WIDTH;
use super::{
    NavigationPage, ViewInput, WORK_SIDEBAR_SCROLLBAR_WIDTH,
    agent_settings_message, filter_control_with_tokens, header_control_style,
    header_control_style_with_tokens, icon_control_with_tokens, more_menu_action_with_tokens,
    more_menu_divider_with_tokens, more_menu_items_with_tokens, more_menu_style,
    more_menu_style_with_tokens, navigation_icon_enabled_with_tokens, navigation_selection_style,
    navigation_selection_style_with_tokens, navigation_specs, project_create_message,
    project_navigation_message, refresh_all_control_at_with_tokens, search_control_with_tokens,
    sidebar_style, sidebar_style_with_tokens, sidebar_toggle_control_with_tokens,
    task_pool_control_at_with_tokens,
};

#[cfg(not(target_arch = "wasm32"))]
use super::expert_hub_message;

const CONTROL_SIZE: f32 = 36.0;

pub(super) fn view_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let navigation = column![control(
        i18n,
        "聊天",
        Icon::ChatTextFill,
        Some(Message::View(ViewMessage::WorkProjectHome)),
        app.navigation_page == Some(NavigationPage::Home),
        tokens,
    )];
    let (label, icon, _) = navigation_specs()[1];
    let navigation = navigation.push(control(
        i18n,
        label,
        icon,
        Some(agent_settings_message()),
        app.navigation_page == Some(NavigationPage::Agents),
        tokens,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let navigation = navigation.extend(desktop_ui_controls::shiju_cloud_enabled().then(|| {
        control(
            i18n,
            "数字员工",
            Icon::Person,
            Some(Message::DigitalEmployees),
            app.navigation_page == Some(NavigationPage::DigitalEmployees),
            tokens,
        )
    }));
    let controls = navigation
        .push(control(
            i18n,
            "定时任务",
            Icon::Clock,
            Some(Message::View(ViewMessage::OpenCron)),
            app.navigation_page == Some(NavigationPage::Cron),
            tokens,
        ))
        .push(more_control(app, i18n, tokens))
        .push(container(more_menu_divider_with_tokens(tokens)).width(Length::Fixed(24.0)))
        .push(refresh_all_control_at_with_tokens(app, Position::Right, tokens))
        .push(task_pool_control_at_with_tokens(app, Position::Right, tokens))
        .push(search_control_with_tokens(i18n, Position::Right, tokens))
        .push(filter_control_with_tokens(app, Position::Right, tokens))
        .push(sidebar_toggle_control_with_tokens(app, Position::Right, tokens))
        .spacing(6)
        .align_x(iced::Alignment::Center)
        .width(Length::Fill);

    let rail_tokens = tokens.cloned();
    container(controls)
        .width(Length::Fixed(WORK_SIDEBAR_RAIL_WIDTH))
        .height(Length::Fill)
        .padding([10, 9])
        .style(move |theme| {
            let style = if let Some(tokens) = rail_tokens.as_ref() {
                sidebar_style_with_tokens(tokens)
            } else {
                sidebar_style(theme)
            };
            container::Style { border: Border::default(), ..style }
        })
        .into()
}

fn control(
    i18n: I18n,
    label: &'static str,
    icon: Icon,
    message: Option<Message>,
    selected: bool,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let icon = navigation_icon_enabled_with_tokens(icon, message.is_some(), tokens);
    let mut button = icon_control_with_tokens(icon, message, false, CONTROL_SIZE, tokens);
    if selected {
        let sel_tokens = tokens.cloned();
        button = button.style(move |theme, status| {
            if let Some(tokens) = sel_tokens.as_ref() {
                navigation_selection_style_with_tokens(tokens, status, true)
            } else {
                navigation_selection_style(theme, status, true)
            }
        });
    }
    let tip_tokens = tokens.cloned();
    Tooltip::new(
        button,
        container(text(i18n.__(label)).size(12)).padding([6, 8]).style(move |theme: &Theme| {
            if let Some(tokens) = tip_tokens.as_ref() {
                tooltip_glass_style(tokens)
            } else {
                tooltip_style(theme)
            }
        }),
        Position::Right,
    )
    .gap(8)
    .into()
}

fn more_control(
    app: &ViewInput<'_>,
    i18n: I18n,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let icon = navigation_icon_enabled_with_tokens(Icon::DotsThreeVertical, true, tokens)
        .rotation(Radians(std::f32::consts::FRAC_PI_2));
    let open = Message::View(ViewMessage::WorkSidebarMoreOpened);
    let close = Message::View(ViewMessage::WorkSidebarMoreClosed);
    let more_open = app.work_sidebar_more_open;
    let selected = matches!(
        app.navigation_page,
        Some(
            NavigationPage::Projects
                | NavigationPage::ShijuApps
                | NavigationPage::ShijuSkills
                | NavigationPage::ExpertHub
                | NavigationPage::Knowledge
        )
    );
    let trigger_tokens = tokens.cloned();
    let trigger = mouse_area(
        icon_control_with_tokens(
            icon,
            Some(open.clone()),
            app.work_sidebar_more_open,
            CONTROL_SIZE,
            tokens,
        )
        .style(move |theme, status| match (selected, trigger_tokens.as_ref()) {
            (true, Some(tokens)) => navigation_selection_style_with_tokens(tokens, status, true),
            (true, None) => navigation_selection_style(theme, status, true),
            (false, Some(tokens)) => header_control_style_with_tokens(tokens, more_open, status),
            (false, None) => header_control_style(more_open)(theme, status),
        }),
    )
    .on_enter(open);
    SideOverlay::new(trigger, more_menu(i18n, tokens))
        .show(app.work_sidebar_more_open)
        .gap(12.0)
        .on_close(close.clone())
        .on_mouse_exit(close)
        .into()
}

fn more_menu(i18n: I18n, tokens: Option<&ResolvedGlassTokens>) -> Element<'static, Message> {
    let items = column![
        Element::new(MenuWidth(more_menu_rows(i18n, Length::Shrink, tokens))),
        more_menu_rows(i18n, Length::Fill, tokens),
    ]
    .width(Length::Shrink)
    .padding([0, 14]);
    let scroll = scrollable(items).direction(Direction::Vertical(
        Scrollbar::new()
            .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
            .margin(3),
    ));

    let menu_tokens = tokens.cloned();
    container(scroll)
        .padding([12, 0])
        .style(move |theme| {
            if let Some(tokens) = menu_tokens.as_ref() {
                more_menu_style_with_tokens(tokens)
            } else {
                more_menu_style(theme)
            }
        })
        .into()
}

fn more_menu_rows(
    i18n: I18n,
    width: Length,
    tokens: Option<&ResolvedGlassTokens>,
) -> Column<'static, Message> {
    let specs = navigation_specs();
    let content = column![
        more_menu_action_with_tokens(
            i18n,
            specs[2].0,
            specs[2].1,
            project_navigation_message(),
            width,
            tokens,
        ),
        more_menu_action_with_tokens(
            i18n,
            "新建项目",
            Icon::Plus,
            project_create_message(),
            width,
            tokens,
        ),
    ];
    #[cfg(not(target_arch = "wasm32"))]
    let content = content
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| {
            more_menu_action_with_tokens(
                i18n,
                specs[3].0,
                specs[3].1,
                Message::ShijuApps(ShijuAppsMessage::Open),
                width,
                tokens,
            )
        }))
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| {
            more_menu_action_with_tokens(
                i18n,
                specs[4].0,
                specs[4].1,
                Message::SkillHub(SkillHubMessage::OpenShijuSkills),
                width,
                tokens,
            )
        }))
        .push(more_menu_action_with_tokens(
            i18n,
            specs[5].0,
            specs[5].1,
            Message::SkillHub(SkillHubMessage::Open),
            width,
            tokens,
        ))
        .extend(desktop_ui_controls::shiju_cloud_enabled().then(|| {
            more_menu_action_with_tokens(
                i18n,
                specs[7].0,
                specs[7].1,
                expert_hub_message(ExpertHubSection::Knowledge),
                width,
                tokens,
            )
        }));

    content
        .push(more_menu_divider_with_tokens(tokens))
        .push(more_menu_items_with_tokens(i18n, width, tokens))
        .spacing(3)
        .width(width)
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
