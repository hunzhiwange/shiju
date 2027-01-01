pub mod actions;
pub use actions::{Menu, Message};
pub mod controls;
pub mod drag;
pub mod external;
pub mod gateway;
pub mod types;

pub mod widgets;

use desktop_ui_controls::glass::{GlassElevation, ResolvedGlassTokens, glass_container_style};
use iced::widget::{container, row};
use iced::{Element, Length, Padding, Theme};

pub const TOP_BAR_HEIGHT: f32 = 28.0;

pub struct Sections<'a, M> {
    pub traffic_light_spacer: Element<'a, M>,
    pub workspace_mode: Element<'a, M>,
    pub file_menu: Element<'a, M>,
    pub edit_menu: Element<'a, M>,
    pub view_menu: Element<'a, M>,
    pub help_menu: Element<'a, M>,
    pub left_drag_spacer: Element<'a, M>,
    pub page_history: Element<'a, M>,
    pub right_drag_spacer: Element<'a, M>,
    pub open_external_module: Element<'a, M>,
    pub gateway_services: Element<'a, M>,
    pub project_view_tools: Element<'a, M>,
    pub settings: Element<'a, M>,
}

pub fn toolbar<'a, M: 'a>(
    sections: Sections<'a, M>,
    height: f32,
    caption_insets: Padding,
) -> Element<'a, M> {
    toolbar_with_glass(sections, height, caption_insets, None)
}

pub fn toolbar_with_glass<'a, M: 'a>(
    sections: Sections<'a, M>,
    height: f32,
    caption_insets: Padding,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'a, M> {
    if let Some(tokens) = tokens {
        let style = top_bar_glass_style(tokens);
        toolbar_with_container_style(sections, height, caption_insets, move |_| style)
    } else {
        toolbar_with_container_style(sections, height, caption_insets, top_bar_style)
    }
}

pub fn toolbar_with_container_style<'a, M: 'a>(
    sections: Sections<'a, M>,
    height: f32,
    caption_insets: Padding,
    style: impl Fn(&Theme) -> container::Style + 'a,
) -> Element<'a, M> {
    let left = row![
        sections.traffic_light_spacer,
        sections.workspace_mode,
        sections.file_menu,
        sections.edit_menu,
        sections.view_menu,
        sections.help_menu,
        sections.left_drag_spacer,
    ]
    .width(Length::Fill)
    .spacing(2)
    .align_y(iced::Alignment::Center);
    let right = row![
        sections.right_drag_spacer,
        sections.open_external_module,
        sections.gateway_services,
        sections.project_view_tools,
        sections.settings,
    ]
    .width(Length::Fill)
    .spacing(2)
    .padding(Padding::ZERO.right(caption_insets.right))
    .align_y(iced::Alignment::Center);
    container(
        row![left, sections.page_history, right].spacing(2).align_y(iced::Alignment::Center),
    )
    .padding(Padding::ZERO.horizontal(6.0).top(caption_insets.top))
    .height(Length::Fixed(height))
    .style(style)
    .into()
}

pub fn top_bar_glass_style(tokens: &ResolvedGlassTokens) -> container::Style {
    let mut style = glass_container_style(tokens, GlassElevation::Chrome, 0.0);
    style.border = iced::Border::default();
    style
}

pub fn top_bar_style(theme: &Theme) -> container::Style {
    top_bar_glass_style(&widgets::default_glass_tokens(theme))
}

#[cfg(test)]
mod drag_tests;
#[cfg(test)]
mod external_tests;

#[cfg(test)]
mod controls_tests;

pub mod menus;
pub mod workspace_mode;

#[cfg(test)]
mod menus_tests;

#[cfg(test)]
mod workspace_mode_tests;

#[cfg(test)]
mod widgets_tests;
