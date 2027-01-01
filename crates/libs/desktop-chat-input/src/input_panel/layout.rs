use iced::widget::{Container, Space, Stack, column, container, row};
use iced::{Alignment, Element, Length, Padding};

use super::composer::{COMPOSER_HORIZONTAL_PADDING, Composer, Toolbar};
pub const COMPOSER_TOOLBAR_PADDING: Padding = Padding {
    top: 3.0,
    right: COMPOSER_HORIZONTAL_PADDING,
    bottom: 6.0,
    left: COMPOSER_HORIZONTAL_PADDING,
};

pub fn composer_toolbar<Message>(bar: iced::widget::Row<'_, Message>) -> iced::widget::Row<'_, Message> {
    bar.spacing(4).align_y(iced::Alignment::Center).padding(COMPOSER_TOOLBAR_PADDING)
}

pub fn composer_card<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    hovered: bool,
    chrome: Option<desktop_theme::ChromeStyleOverrides>,
) -> Container<'a, Message> {
    container(content)
        .style(move |theme| super::surface_styles::input_card_style(theme, hovered, chrome.as_ref()))
        .padding(0)
        .width(Length::Fill)
}

pub use super::composer::{Content, composer_surface, content};

pub struct Surface<'a, Message> {
    pub file_search: Element<'a, Message>,
    pub slash_palette: Element<'a, Message>,
    pub show_file_search: bool,
    pub picking_mention_model: bool,
    pub show_slash_palette: bool,
    pub dragging: bool,
    pub input_drop_hovered: bool,
    pub voice: Option<Element<'a, Message>>,
    pub quick_messages: Element<'a, Message>,
    pub companion: Option<Element<'a, Message>>,
    pub subagent_summary: Option<Element<'a, Message>>,
}

pub struct SurfaceMessages<Message> {
    pub close_file_search: Message,
    pub close_slash_palette: Message,
    pub drop: Message,
    pub hover: (Message, Message),
    pub native_drop: fn(std::path::PathBuf) -> Message,
}

pub fn view<'a, Message: Clone + 'a>(
    mut composer: Composer<'a, Message>,
    parts: Surface<'a, Message>,
    messages: SurfaceMessages<Message>,
) -> Element<'a, Message> {
    use desktop_ui_controls::overlays::AboveOverlay;
    composer.appearance.hovered = parts.input_drop_hovered && parts.dragging;
    let ambient_glow = composer
        .appearance
        .glass
        .as_ref()
        .filter(|tokens| super::composer::composer_has_ambient_glow(tokens))
        .map(|tokens| (tokens.clone(), composer.appearance.ambient_phase));
    let composer = composer.view_with_body_glow(ambient_glow.is_none(), |body| {
        let body = AboveOverlay::new(body, parts.file_search)
            .show(parts.show_file_search)
            .block_background_events(parts.picking_mention_model)
            .gap(6.0)
            .on_close(messages.close_file_search);
        let body = AboveOverlay::new(body, parts.slash_palette)
            .show(parts.show_slash_palette)
            .gap(6.0)
            .on_close(messages.close_slash_palette);
        Element::new(
            super::drop_area::DropArea::new(
                body.into(),
                messages.drop,
                Some(messages.hover),
                parts.dragging,
            )
            .on_native_drop(messages.native_drop),
        )
    });

    let companion_visible = parts.companion.is_some();
    let shortcuts = container(parts.quick_messages).width(Length::Fill).padding(Padding {
        bottom: if companion_visible { 6.0 } else { 0.0 },
        ..Padding::ZERO
    });
    let mut header = row![shortcuts]
        .spacing(12)
        .padding(Padding::ZERO.right(8))
        .align_y(Alignment::End);
    if let Some(companion) = parts.companion {
        header = header.push(companion);
    }
    let subagent_summary: Element<'_, Message> = match parts.subagent_summary {
        Some(summary) => container(summary).padding(Padding::ZERO.bottom(8)).into(),
        None => Space::new().into(),
    };

    let composer_group: Element<'_, Message> = {
        let content = column![header, composer]
            .spacing(if companion_visible { 0 } else { 6 })
            .width(Length::Fill);
        if let Some((tokens, ambient_phase)) = ambient_glow {
            let glow_layer = super::composer::ambient_glow_overlay(&tokens, ambient_phase);
            Stack::new().push(content).push_under(glow_layer).into()
        } else {
            content.into()
        }
    };

    let mut panel = column![].spacing(8).width(Length::Fill);
    if let Some(voice) = parts.voice {
        panel = panel.push(voice);
    }
    panel = panel.push(column![subagent_summary, composer_group].width(Length::Fill));
    desktop_chat_view::panel::conversation_reading_column(
        panel,
        desktop_chat_view::panel::CONVERSATION_GUTTER,
    )
    .into()
}

pub struct Controls<'a, Message> {
    pub compact: bool,
    pub skills_tab_btn: Element<'a, Message>,
    pub workflow_btn: Option<Element<'a, Message>>,
    pub model_btn: Element<'a, Message>,
    pub usage_btn: Element<'a, Message>,
    pub attach_btn: Element<'a, Message>,
    pub voice_btn: Option<Element<'a, Message>>,
    pub send: Element<'a, Message>,
    pub tools_tab_btn: Option<Element<'a, Message>>,
    pub change_employee_btn: Option<Element<'a, Message>>,
    pub pool_btn: Option<Element<'a, Message>>,
    pub cancel: Option<Element<'a, Message>>,
    pub mobile_model_content: Element<'a, Message>,
}
pub fn controls<'a, Message: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    parts: Controls<'a, Message>,
    mobile: bool,
    expanded: bool,
    task_mode_enabled: bool,
    toggle_model: Message,
    close_popovers: Message,
) -> Toolbar<'a, Message> {
    use desktop_ui_controls::overlays::AboveOverlay;
    use iced::widget::container;
    let Controls {
        compact,
        skills_tab_btn,
        workflow_btn,
        model_btn,
        usage_btn,
        attach_btn,
        voice_btn,
        send,
        tools_tab_btn,
        change_employee_btn,
        pool_btn,
        cancel,
        mobile_model_content,
    } = parts;
    if mobile {
        let mut options =
            iced::widget::row![skills_tab_btn].spacing(8).align_y(iced::Alignment::Center);
        for control in [tools_tab_btn, change_employee_btn, workflow_btn].into_iter().flatten() {
            options = options.push(control);
        }
        options = options.push(usage_btn);
        let menu =
            container(column![options.wrap(), mobile_model_content].spacing(8).width(Length::Fill))
                .padding(7)
                .width(Length::Fixed(554.0))
                .style(super::surface_styles::popover_style);
        let icon = super::icons::icon_svg(desktop_assets::assets::Icon::Sliders, 14.0)
            .style(|theme: &iced::Theme, _| iced::widget::svg::Style {
                color: Some(theme.palette().text),
            });
        let toggle = super::panel::bottom_bar_round_toggle(icon.into(), i18n.__("模型与工具"), toggle_model);
        let toggle: Element<'_, Message> = AboveOverlay::new(toggle, menu)
            .show(expanded)
            .block_background_events(true)
            .flip_if_clipped()
            .gap(6.0)
            .on_close(close_popovers)
            .into();
        let attachment = if let Some(voice_btn) = voice_btn {
            row![attach_btn, voice_btn].spacing(3).align_y(Alignment::Center).into()
        } else {
            attach_btn
        };
        Toolbar::Mobile(super::panel::mobile_controls(toggle, attachment, pool_btn, cancel, send))
    } else {
        let toolbar = super::send_controls::bottom_bar(
            None,
            tools_tab_btn,
            Some(skills_tab_btn),
            change_employee_btn,
            workflow_btn,
            model_btn,
            usage_btn,
            attach_btn,
            voice_btn,
            pool_btn,
            cancel,
            Some(send),
            task_mode_enabled,
        );
        if compact { toolbar.compact() } else { toolbar }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Supplement { Todo, Queue, None }
pub fn supplement(has_todos: bool, todos_at_input: bool, has_queue: bool, task_mode: bool) -> Supplement {
    if has_todos && todos_at_input { Supplement::Todo }
    else if has_queue && !task_mode { Supplement::Queue }
    else { Supplement::None }
}
