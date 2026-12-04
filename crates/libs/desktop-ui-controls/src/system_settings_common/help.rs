use super::icons::{icon_btn, icon_btn_tooltip_style, icon_svg};
use super::theme::is_dark_theme;
use crate::overlays::SideOverlay;
use crate::selectable_text::markdown_selection::{SelectionMessage, selectable_readonly_text};
use desktop_assets::assets::Icon;
use iced::widget::{Row, Text, button, container, mouse_area, row, svg};
use iced::{Alignment, Border, Color, Element, Font, Length, Shadow, Vector, mouse};
use std::borrow::Cow;
use std::hash::{Hash, Hasher};
pub fn settings_close_button<Message: Clone + 'static>(
    on_press: Message,
) -> Element<'static, Message> {
    button(
        container(icon_svg(Icon::X, 12.0).style(settings_close_icon_style))
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(Length::Fixed(28.0))
    .height(Length::Fixed(28.0))
    .padding(0)
    .style(settings_close_button_style)
    .on_press(on_press)
    .into()
}
pub fn settings_close_icon_style(theme: &iced::Theme, _status: svg::Status) -> svg::Style {
    svg::Style {
        color: Some(if is_dark_theme(theme) {
            theme.palette().text.scale_alpha(0.72)
        } else {
            theme.palette().text.scale_alpha(0.82)
        }),
    }
}
pub fn settings_close_button_style(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let background = match status {
        iced::widget::button::Status::Hovered => {
            Some(palette.background.weak.color.scale_alpha(0.72).into())
        }
        iced::widget::button::Status::Pressed => {
            Some(palette.background.strong.color.scale_alpha(0.82).into())
        }
        _ => None,
    };

    iced::widget::button::Style {
        background,
        text_color: theme.palette().text,
        border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
        ..Default::default()
    }
}
pub fn settings_help_button<Message: Clone + 'static>(
    on_press: Message,
) -> Element<'static, Message> {
    settings_help_button_with_locale(config_ui::DesktopLocale::SimplifiedChinese, on_press)
}
pub fn settings_help_button_with_locale<Message: Clone + 'static>(
    locale: config_ui::DesktopLocale,
    on_press: Message,
) -> Element<'static, Message> {
    settings_help_button_with_tooltip(desktop_i18n::I18n::new(locale).__("帮助"), on_press)
}
pub fn settings_help_button_with_tooltip<Message: Clone + 'static>(
    tooltip: &'static str,
    on_press: Message,
) -> Element<'static, Message> {
    icon_btn(Icon::QuestionCircle, tooltip, Some(on_press))
}
pub fn settings_help_copy_state(
    last_copied_code_hash: Option<u64>,
    help_text: &str,
) -> (Icon, &'static str) {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    help_text.hash(&mut hasher);
    let help_text_hash = hasher.finish();

    if last_copied_code_hash == Some(help_text_hash) {
        (Icon::Check, "已复制")
    } else {
        (Icon::Copy, "复制帮助")
    }
}
pub fn settings_hover_help<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    settings_help_popover(content, None).hover_and_click().into()
}

pub fn settings_interactive_hover_help<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    settings_help_popover(content, None).interactive_hover().into()
}

pub fn settings_click_help<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    settings_help_popover(content, None).click_only().into()
}

/// Keep the full guide available alongside the selectable tab summary.
pub fn settings_help_with_details<'a, Message: Clone + 'static>(
    summary: Element<'a, Message>,
    i18n: desktop_i18n::I18n,
    open_details: Message,
) -> Element<'a, Message> {
    let details = button(iced::widget::text(i18n.__("查看详情")).size(12))
        .padding([4, 8])
        .style(super::rounded_action_btn_style)
        .on_press(open_details);
    settings_click_help(iced::widget::column![summary, details].spacing(8).into())
}

fn settings_help_popover<'a, Message: Clone + 'static>(
    content: Element<'a, Message>,
    icon_color: Option<Color>,
) -> SideOverlay<'a, Message> {
    let icon = icon_svg(Icon::QuestionCircle, 14.0).style(move |theme, status| {
        icon_color.map_or_else(|| settings_close_icon_style(theme, status), |color| svg::Style {
            color: Some(color),
        })
    });
    let icon = mouse_area(
        container(icon).center_x(22).center_y(22),
    )
    .interaction(mouse::Interaction::Pointer);
    let card = container(content).width(300).padding([10, 12]).style(|theme| container::Style {
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.22),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..icon_btn_tooltip_style(theme)
    });
    SideOverlay::new(icon, card).gap(4.0).min_y(8.0)
}

pub fn settings_hover_help_label<'a, Message: Clone + 'static>(
    label: Text<'a>,
    content: Element<'a, Message>,
) -> Row<'a, Message> {
    row![label, settings_hover_help(content)].spacing(4).align_y(Alignment::Center)
}

pub fn settings_click_help_label<'a, Message: Clone + 'static>(
    label: Text<'a>,
    content: Element<'a, Message>,
) -> Row<'a, Message> {
    row![label, settings_click_help(content)].spacing(4).align_y(Alignment::Center)
}

pub fn settings_click_help_label_with_icon_color<'a, Message: Clone + 'static>(
    label: Text<'a>,
    content: Element<'a, Message>,
    icon_color: Color,
) -> Row<'a, Message> {
    row![label, settings_help_popover(content, Some(icon_color)).click_only()]
        .spacing(4)
        .align_y(Alignment::Center)
}
pub fn with_settings_help_modal<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    title: String,
    help_text: String,
    copy_icon: Icon,
    copy_tip: &'static str,
    copy_message: Message,
    close_message: Message,
) -> Element<'a, Message> {
    let body = iced::widget::text(help_text)
        .size(13)
        .style(super::styles::settings_muted_text_style);
    help_modal(base, title, body.into(), copy_icon, copy_tip, copy_message, close_message)
}

/// Allow text selection in the help body while keeping the full-text copy action.
pub fn selectable_settings_help_modal<'a, Message: SelectionMessage + 'static>(
    locale: config_ui::DesktopLocale,
    copied_hash: Option<u64>,
    base: Element<'a, Message>,
    title: &'static str,
    help_text: &'static str,
    close_message: Message,
) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(locale);
    localized_selectable_settings_help_modal(
        i18n,
        copied_hash,
        base,
        title,
        i18n.__(help_text),
        close_message,
    )
}

/// Render an already localized help body with the settings text selection menu.
pub fn localized_selectable_settings_help_modal<'a, Message: SelectionMessage + 'static>(
    i18n: desktop_i18n::I18n,
    copied_hash: Option<u64>,
    base: Element<'a, Message>,
    title: &str,
    help_text: impl Into<Cow<'a, str>>,
    close_message: Message,
) -> Element<'a, Message> {
    let help_text = help_text.into();
    let (copy_icon, copy_tip) = settings_help_copy_state(copied_hash, &help_text);
    let copy_tip = if copy_icon == Icon::Copy { "复制全部" } else { copy_tip };
    let copy_message = Message::copy(help_text.to_string());
    let body = selectable_readonly_text(help_text, Length::Fill, Font::DEFAULT, &[], i18n);
    help_modal(
        base,
        i18n.__(title).to_owned(),
        body,
        copy_icon,
        i18n.__(copy_tip),
        copy_message,
        close_message,
    )
}

fn help_modal<'a, Message: Clone + 'static>(
    base: Element<'a, Message>,
    title: String,
    body: Element<'a, Message>,
    copy_icon: Icon,
    copy_tip: &'static str,
    copy_message: Message,
    close_message: Message,
) -> Element<'a, Message> {
    let close_btn = settings_close_button(close_message.clone());
    let copy_btn = icon_btn(copy_icon, copy_tip, Some(copy_message));
    let header = super::panels::settings_modal_header(
        iced::widget::text(title).size(16),
        row![copy_btn, close_btn].spacing(10).align_y(Alignment::Center),
    );
    let card = super::panels::settings_modal_layout(header, body, None).width(720).height(560);

    super::panels::settings_modal_overlay(Some(base), close_message, card)
}
/// Render selectable contextual help without borrowing a desktop application.
pub fn settings_selectable_help_label<'a, 'theme, Message>(
    i18n: desktop_i18n::I18n,
    theme: impl Into<Option<&'theme iced::Theme>>,
    title: &'a str,
    label: Text<'a>,
    description: impl Into<std::borrow::Cow<'a, str>>,
) -> Row<'a, Message>
where
    Message: crate::selectable_text::markdown_selection::SelectionMessage + 'static,
{
    let color = theme.into().map(|theme| theme.palette().text);
    settings_hover_help_label(
        label,
        crate::selectable_text::markdown_selection::selectable_titled_text(
            title,
            description,
            color,
            i18n,
        ),
    )
}

pub fn settings_selectable_click_help_label<'a, 'theme, Message>(
    i18n: desktop_i18n::I18n,
    theme: impl Into<Option<&'theme iced::Theme>>,
    title: &'a str,
    label: Text<'a>,
    description: impl Into<Cow<'a, str>>,
) -> Row<'a, Message>
where
    Message: SelectionMessage + 'static,
{
    let color = theme.into().map(|theme| theme.palette().text);
    let content =
        crate::selectable_text::markdown_selection::selectable_titled_text(title, description, color, i18n);
    settings_click_help_label(label, content)
}

/// Localize the help and map its copy action at the application boundary.
pub fn localized_settings_help_modal<'a, Message: Clone + 'static>(
    locale: config_ui::DesktopLocale,
    last_copied_code_hash: Option<u64>,
    base: Element<'a, Message>,
    title: &str,
    help_text: impl Into<String>,
    copy: impl FnOnce(String) -> Message,
    close: Message,
) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(locale);
    let help_text = help_text.into();
    let help_text = i18n.__(&help_text).to_string();
    let (icon, tip) = settings_help_copy_state(last_copied_code_hash, &help_text);
    let tip = desktop_i18n::settings_runtime::text(locale, tip);
    let copy = copy(help_text.clone());
    with_settings_help_modal(base, i18n.__(title).to_string(), help_text, icon, tip, copy, close)
}
