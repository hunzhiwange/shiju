use crate::system_settings_common::settings_divider;
use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use iced::widget::{button, column, container, row, svg, text};
use iced::{Background, Border, Element, Length, Theme};

#[derive(Debug, Clone, Copy)]
pub enum TabCloseScope {
    Left,
    Right,
    All,
}

impl TabCloseScope {
    pub fn targets(self, tabs: &[u64], anchor: u64) -> &[u64] {
        let Some(index) = tabs.iter().position(|&id| id == anchor) else {
            return &[];
        };
        match self {
            Self::Left => &tabs[..index],
            Self::Right => &tabs[index + 1..],
            Self::All => tabs,
        }
    }
}

fn tab_neighbors(tabs: &[u64], anchor: u64) -> [Option<u64>; 2] {
    let Some(index) = tabs.iter().position(|&id| id == anchor) else {
        return [None, None];
    };
    [index.checked_sub(1).map(|i| tabs[i]), tabs.get(index + 1).copied()]
}

pub fn context_menu<'a, M: Clone + 'a>(
    locale: config_ui::DesktopLocale,
    rename: M,
    duplicate: Option<M>,
    close: Option<M>,
    tab_ids: &[u64],
    anchor: u64,
    move_to: Option<&dyn Fn(u64) -> M>,
    close_tabs: impl Fn(TabCloseScope) -> M,
    promote: Option<M>,
) -> Element<'a, M> {
    let i18n = I18n::new(locale);
    let menu_item = |icon: Icon, label: &'static str, action: Option<M>, danger| {
        let enabled = action.is_some();
        let icon = svg::Svg::new(assets::get_icon(icon)).width(12).height(12).style(
            move |theme: &Theme, _| svg::Style {
                color: Some(theme.palette().text.scale_alpha(if enabled { 1.0 } else { 0.4 })),
            },
        );
        button(row![icon, text(label).size(13)].spacing(6).align_y(iced::Alignment::Center))
            .on_press_maybe(action)
            .padding([6, 12])
            .width(Length::Fill)
            .style(move |theme: &Theme, status| {
                let palette = theme.extended_palette();
                let hover = if danger {
                    palette.danger.base.color
                } else {
                    palette.background.strong.color
                };
                button::Style {
                    background: (status == button::Status::Hovered)
                        .then(|| Background::Color(hover.scale_alpha(0.12))),
                    text_color: theme.palette().text.scale_alpha(if enabled { 1.0 } else { 0.4 }),
                    border: Border::default().rounded(4),
                    ..Default::default()
                }
            })
    };
    let bulk_item = |icon, label: &'static str, scope: TabCloseScope| {
        let action = (!scope.targets(tab_ids, anchor).is_empty()).then(|| close_tabs(scope));
        menu_item(icon, i18n.__(label), action, true)
    };
    let mut items = column![
        menu_item(Icon::Pencil, i18n.__("重命名"), Some(rename), false),
        menu_item(Icon::Copy, i18n.__("复制"), duplicate, false),
    ];
    if let Some(move_to) = move_to {
        let [left, right] = tab_neighbors(tab_ids, anchor);
        items = items
            .push(menu_item(Icon::ChevronLeft, i18n.__("左移"), left.map(move_to), false))
            .push(menu_item(Icon::ChevronRight, i18n.__("右移"), right.map(move_to), false))
            .push(settings_divider());
    }
    let items = items
        .push(menu_item(Icon::Trash, i18n.__("关闭"), close, true))
        .push(settings_divider())
        .push(bulk_item(Icon::ArrowLeft, "关闭左侧", TabCloseScope::Left))
        .push(bulk_item(Icon::ArrowRight, "关闭右侧", TabCloseScope::Right))
        .push(settings_divider())
        .push(bulk_item(Icon::XCircle, "关闭所有", TabCloseScope::All));
    let width = if promote.is_some() { 210.0 } else { 150.0 };
    let items = if let Some(promote) = promote {
        items.push(settings_divider()).push(menu_item(
            Icon::ArrowUp,
            i18n.__("移到顶部标签栏"),
            Some(promote),
            false,
        ))
    } else {
        items
    };
    container(items.spacing(2))
        .width(Length::Fixed(width))
        .padding(6)
        .style(|theme: &Theme| {
            let palette = theme.extended_palette();
            container::Style {
                background: Some(Background::Color(palette.background.base.color)),
                border: Border::default()
                    .width(1)
                    .rounded(8)
                    .color(palette.background.strong.color.scale_alpha(0.6)),
                ..Default::default()
            }
        })
        .into()
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
