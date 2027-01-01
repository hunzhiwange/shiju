use super::styles::{
    settings_modal_backdrop_style, settings_modal_card_style, settings_muted_text_style,
    settings_panel_style,
};
use super::theme::is_dark_theme;
use super::utils::settings_field_label;
use iced::advanced::{Layout, Widget, layout, renderer, widget::Tree};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Space, column, container, mouse_area, opaque, responsive, row, scrollable, stack, text,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Rectangle, Renderer, Size,
    Theme, mouse,
};

use std::borrow::Cow;

pub const SETTINGS_PAGE_TITLE_SIZE: u32 = 18;
pub const SETTINGS_SECTION_CONTENT_PADDING: Padding = Padding::ZERO;
const HEADING_MARKER_WIDTH: f32 = 3.0;

pub fn settings_panel<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    container(content.into())
        .padding([18, 20])
        .width(Length::Fill)
        .style(settings_content_panel_style)
}

pub fn settings_content_panel_style(theme: &Theme) -> iced::widget::container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = 9.0.into();
    style
}

pub fn settings_section_content<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    container(content.into())
        .padding(SETTINGS_SECTION_CONTENT_PADDING)
        .width(Length::Fill)
        .style(settings_section_content_style)
}

pub fn settings_section_content_style(_theme: &Theme) -> iced::widget::container::Style {
    iced::widget::container::Style::default()
}

pub fn settings_page_heading<'a, Message: Clone + 'a>(
    title: &'a str,
    description: &'a str,
) -> Element<'a, Message> {
    column![
        text(title).size(SETTINGS_PAGE_TITLE_SIZE),
        text(description).size(13).style(settings_muted_text_style),
    ]
    .spacing(8)
    .into()
}

pub fn settings_group_header<'a, Message: Clone + 'a>(
    heading: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_group_header_with_description(heading.into(), "")
}

pub fn settings_group_heading<'a, Message: Clone + 'a>(
    title: &'a str,
    description: &'a str,
) -> Element<'a, Message> {
    settings_group_header_with_description(text(title).size(17).into(), description)
}

pub fn settings_heading_marker<'a, Message: 'a>(
    height: u32,
) -> iced::widget::Container<'a, Message> {
    let marker = container(Space::new())
        .width(HEADING_MARKER_WIDTH)
        .height(height)
        .style(|theme: &Theme| container::Style::default().background(theme.palette().primary));

    // Shift the marker down 1 px from the line box center to match the visible title glyphs.
    container(marker).padding(Padding::ZERO.top(2))
}

fn settings_group_header_with_description<'a, Message: Clone + 'a>(
    heading: Element<'a, Message>,
    description: &'a str,
) -> Element<'a, Message> {
    let marker_gap: f32 = 8.0;
    let title =
        row![settings_heading_marker(16), heading].spacing(marker_gap).align_y(Alignment::Center);
    let mut heading = column![title].spacing(6);
    if !description.is_empty() {
        heading = heading.push(
            container(text(description).size(13).style(settings_muted_text_style))
                .padding(Padding::ZERO.left(HEADING_MARKER_WIDTH + marker_gap)),
        );
    }

    container(column![heading, settings_divider()].spacing(12))
        .padding(Padding::ZERO.top(16))
        .width(Length::Fill)
        .into()
}

pub use self::settings_section_content as settings_group_card;

pub fn settings_row<'a, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
    control_width: f32,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_row_layout(label, description, container(control.into()).align_right(control_width))
        .into()
}

pub fn settings_row_with_flexible_control<'a, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
    max_control_width: f32,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_flexible_row(label, description, max_control_width, control).into()
}

pub fn settings_flexible_row<'a, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
    max_control_width: f32,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    settings_flexible_row_with_label(
        settings_row_labels(label, description).width(Length::Fill),
        max_control_width,
        control,
    )
}

pub fn settings_flexible_row_with_label<'a, Message: Clone + 'a>(
    label: impl Into<Element<'a, Message>>,
    max_control_width: f32,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    let control = container(control.into()).align_right(Length::Fill).max_width(max_control_width);
    settings_row_with_label(label, container(control).align_right(Length::Fill))
}

fn settings_row_layout<'a, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    settings_row_with_label(settings_row_labels(label, description).width(Length::Fill), control)
}

fn settings_row_with_label<'a, Message: Clone + 'a>(
    label: impl Into<Element<'a, Message>>,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    container(row![label.into(), control.into()].spacing(24).align_y(Alignment::Center))
        .padding([20, 0])
        .width(Length::Fill)
}

fn settings_row_labels<'a, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
) -> iced::widget::Column<'a, Message> {
    let labels = column![settings_field_label(label)].spacing(6);
    if description.is_empty() {
        labels
    } else {
        labels.push(text(description).size(13).style(settings_muted_text_style))
    }
}

pub fn settings_responsive_row<'a, Control, Message: Clone + 'a>(
    label: &'a str,
    description: &'a str,
    control: impl Fn() -> Control + 'a,
) -> Element<'a, Message>
where
    Control: Into<Element<'a, Message>>,
{
    responsive(move |size| {
        if size.width >= 600.0 {
            settings_flexible_row(label, description, 460.0, control()).padding([6, 0]).into()
        } else {
            column![settings_row_labels(label, description), control().into()]
                .spacing(6)
                .width(Length::Fill)
                .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

pub fn settings_modal_header<'a, Message: Clone + 'a>(
    title: impl Into<Element<'a, Message>>,
    actions: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![container(title.into()).width(Length::Fill), actions.into()]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
}

pub fn settings_modal_layout<'a, Message: Clone + 'a>(
    header: impl Into<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    footer: Option<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    settings_modal_layout_with_scroll_id(header, body, footer, None)
}

pub fn settings_modal_layout_with_scroll_id<'a, Message: Clone + 'a>(
    header: impl Into<Element<'a, Message>>,
    body: impl Into<Element<'a, Message>>,
    footer: Option<Element<'a, Message>>,
    scroll_id: Option<&'static str>,
) -> iced::widget::Container<'a, Message> {
    let gutter = [0, 7];
    let header = container(header.into()).padding(gutter).width(Length::Fill);
    let body = scrollable(container(body.into()).padding(gutter).width(Length::Fill))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .width(Length::Fill)
        .height(Length::Fill);
    let body = match scroll_id {
        Some(id) => body.id(id),
        None => body,
    };
    let mut content = column![header, body].spacing(16).width(Length::Fill);
    if let Some(footer) = footer {
        content = content.push(container(footer).padding(gutter).width(Length::Fill));
    }
    settings_modal_card(content.height(Length::Fill))
}

pub fn settings_modal_card<'a, Message: Clone + 'a>(
    content: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    container(content.into()).padding([22, 24]).style(settings_modal_card_style)
}

pub fn settings_modal_overlay<'a, Message: Clone + 'a>(
    base: Option<Element<'a, Message>>,
    close_message: Message,
    card: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    modal_overlay(base, close_message, card.into(), false)
}

pub fn settings_optional_modal_overlay<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    modal: Option<(Message, Element<'a, Message>)>,
) -> Element<'a, Message> {
    if let Some((close, card)) = modal {
        settings_modal_overlay(Some(base), close, card)
    } else {
        stack![base].into()
    }
}

pub fn settings_modal_overlay_with_escape<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    close_message: Message,
    card: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    with_settings_modal_escape(
        settings_modal_overlay(Some(base), close_message.clone(), card),
        close_message,
    )
}

pub fn with_settings_modal_escape<'a, Message: Clone + 'a>(
    modal: Element<'a, Message>,
    close_message: Message,
) -> Element<'a, Message> {
    stack![modal, Element::new(ModalEscape(close_message))].into()
}

pub fn settings_modal_overlay_with_escape_and_backdrop_dismiss<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    close_message: Message,
    card: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    stack![
        settings_modal_overlay_with_backdrop_dismiss(base, close_message.clone(), card),
        Element::new(ModalEscape(close_message)),
    ]
    .into()
}

struct ModalEscape<Message>(Message);

impl<Message: Clone> Widget<Message, Theme, Renderer> for ModalEscape<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &iced::Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        _: &Rectangle,
    ) {
        use iced::keyboard::{Event, Key, key::Named};
        if let iced::Event::Keyboard(Event::KeyPressed {
            key: Key::Named(Named::Escape),
            repeat,
            ..
        }) = event
        {
            shell.capture_event();
            if !repeat {
                shell.publish(self.0.clone());
            }
        }
    }
}

pub fn settings_modal_overlay_with_backdrop_dismiss<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    close_message: Message,
    card: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    modal_overlay(Some(base), close_message, card.into(), true)
}

pub fn settings_right_drawer_overlay<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    drawer: Option<(Message, Element<'a, Message>)>,
) -> Element<'a, Message> {
    let Some((close, drawer)) = drawer else {
        return stack![base].into();
    };
    let drawer = container(opaque(drawer)).align_right(Length::Fill).height(Length::Fill);
    stack![
        Element::new(ModalBackground(base, None)),
        stack![modal_backdrop(close.clone()), drawer],
        Element::new(ModalEscape(close)),
    ]
    .into()
}

fn modal_backdrop<'a, Message: Clone + 'a>(close_message: Message) -> Element<'a, Message> {
    opaque(
        mouse_area(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .style(settings_modal_backdrop_style),
        )
        .on_press(close_message),
    )
}

fn modal_overlay<'a, Message: Clone + 'a>(
    base: Option<Element<'a, Message>>,
    close_message: Message,
    card: Element<'a, Message>,
    dismiss_on_backdrop: bool,
) -> Element<'a, Message> {
    let card = if dismiss_on_backdrop { opaque(card) } else { card };
    let centered = container(card).padding(12).center_x(Length::Fill).center_y(Length::Fill);
    let modal_layer: Element<'_, Message> =
        if dismiss_on_backdrop { centered.into() } else { opaque(centered) };

    let modal_stack: Element<'a, Message> = stack![modal_backdrop(close_message), modal_layer].into();

    if let Some(base) = base {
        stack![Element::new(ModalBackground(base, None)), modal_stack].into()
    } else {
        modal_stack
    }
}

pub fn settings_inactive_view<'a, Message: 'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(ModalBackground(content, None))
}

/// Inactive panes can receive a context click and optionally report geometry.
/// Modal backgrounds never receive either event.
pub fn inactive_pane<'a, Message: 'a>(
    content: Element<'a, Message>,
    layout_event: Option<fn(&Message) -> bool>,
) -> Element<'a, Message> {
    Element::new(ModalBackground(content, Some(InactivePane { layout_event })))
}

struct InactivePane<M> {
    layout_event: Option<fn(&M) -> bool>,
}

struct ModalBackground<'a, Message>(Element<'a, Message>, Option<InactivePane<Message>>);

impl<Message> Widget<Message, Theme, Renderer> for ModalBackground<'_, Message> {
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        _: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let Some(pane) = &self.1 else { return };
        let cursor = match event {
            iced::Event::Window(iced::window::Event::RedrawRequested(_))
                if pane.layout_event.is_some() =>
            {
                mouse::Cursor::Unavailable
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
                if !shell.is_event_captured()
                    && cursor.is_over(layout.bounds())
                    && cursor.is_over(*viewport) =>
            {
                cursor
            }
            _ => return,
        };
        let mut messages = Vec::new();
        let mut child = iced::advanced::Shell::new(&mut messages);
        self.0.as_widget_mut().update(
            tree,
            event,
            layout,
            cursor,
            renderer,
            &mut iced::advanced::clipboard::Null,
            &mut child,
            viewport,
        );
        if cursor.position().is_some() {
            if child.is_event_captured() {
                shell.merge(child, std::convert::identity);
            }
        } else if let Some(allow) = pane.layout_event {
            for message in messages.into_iter().filter(allow) {
                shell.publish(message);
            }
        }
    }

    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> iced::advanced::widget::tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.0.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0.as_widget().draw(
            tree,
            renderer,
            theme,
            style,
            layout,
            mouse::Cursor::Unavailable,
            viewport,
        );
    }
}

pub fn settings_section_card<'a, Message: Clone + 'a>(
    title: &'a str,
    description: &'a str,
) -> iced::widget::Container<'a, Message> {
    container(
        row![text(title).size(14), text(description).size(12).style(settings_muted_text_style),]
            .spacing(10)
            .align_y(Alignment::Center),
    )
    .padding([14, 16])
    .width(Length::Fill)
    .style(settings_section_card_style)
}

pub fn settings_page_intro<'a, Message: Clone + 'a>(
    title: &'a str,
    description: &'a str,
) -> Element<'a, Message> {
    row![text(title).size(18), text(description).size(12).style(settings_muted_text_style),]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

pub fn settings_divider<'a, Message: Clone + 'a>() -> Element<'a, Message> {
    container(Space::new()).width(Length::Fill).height(1.0).style(settings_divider_style).into()
}

pub fn settings_value_badge<Message: Clone + 'static>(
    value: impl ToString,
) -> Element<'static, Message> {
    container(text(value.to_string()).size(13))
        .padding([7, 12])
        .style(settings_value_badge_style)
        .into()
}

pub fn settings_success_badge<Message: Clone + 'static>(
    value: impl ToString,
) -> Element<'static, Message> {
    container(text(value.to_string()).size(13))
        .padding([7, 12])
        .style(|theme: &Theme| {
            let success = theme.extended_palette().success.base;
            container::Style {
                text_color: Some(success.text),
                background: Some(success.color.into()),
                border: Border { radius: 999.0.into(), ..Default::default() },
                ..Default::default()
            }
        })
        .into()
}

pub fn settings_control_with_hint<'a, Message: Clone + 'a>(
    control: impl Into<Element<'a, Message>>,
    hint: &'a str,
) -> Element<'a, Message> {
    column![control.into(), text(hint).size(12).style(settings_muted_text_style)]
        .spacing(6)
        .width(Length::Fill)
        .into()
}

pub fn settings_error_banner<'a, Message: Clone + 'a>(
    message: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, Message> {
    container(text(message).size(13))
        .padding([10, 12])
        .width(Length::Fill)
        .style(settings_error_banner_style)
        .into()
}

pub fn settings_success_banner<'a, Message: Clone + 'a>(
    message: impl iced::widget::text::IntoFragment<'a>,
) -> Element<'a, Message> {
    container(text(message).size(13))
        .padding([10, 12])
        .width(Length::Fill)
        .style(settings_success_banner_style)
        .into()
}

pub fn settings_section_card_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    iced::widget::container::Style {
        background: Some(Background::Color(if is_dark {
            palette.background.weak.color.scale_alpha(0.20)
        } else {
            Color::from_rgba8(246, 248, 252, 0.96)
        })),
        border: Border {
            width: 1.0,
            color: if is_dark {
                palette.background.strong.color.scale_alpha(0.8)
            } else {
                Color::from_rgba8(15, 23, 42, 0.06)
            },
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn settings_divider_style(theme: &Theme) -> iced::widget::container::Style {
    let color = if is_dark_theme(theme) {
        theme.extended_palette().background.strong.color.scale_alpha(0.72)
    } else {
        Color::from_rgba8(15, 23, 42, 0.06)
    };
    iced::widget::container::Style {
        background: Some(Background::Color(color)),
        ..Default::default()
    }
}

pub fn settings_value_badge_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    iced::widget::container::Style {
        text_color: Some(theme.palette().text),
        background: Some(Background::Color(if is_dark {
            palette.background.weak.color.scale_alpha(0.36)
        } else {
            Color::from_rgba8(246, 248, 252, 0.96)
        })),
        border: Border {
            width: 1.0,
            color: if is_dark {
                palette.background.strong.color.scale_alpha(0.84)
            } else {
                Color::from_rgba8(15, 23, 42, 0.08)
            },
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn settings_error_banner_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    iced::widget::container::Style {
        text_color: Some(if is_dark_theme(theme) {
            palette.background.base.text
        } else {
            palette.danger.base.color
        }),
        background: Some(Background::Color(palette.danger.weak.color.scale_alpha(0.18))),
        border: Border {
            width: 1.0,
            color: palette.danger.base.color.scale_alpha(0.45),
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

pub fn settings_success_banner_style(theme: &Theme) -> iced::widget::container::Style {
    let palette = theme.extended_palette();
    iced::widget::container::Style {
        text_color: Some(if is_dark_theme(theme) {
            theme.palette().text
        } else {
            palette.success.base.color
        }),
        background: Some(Background::Color(palette.success.weak.color.scale_alpha(0.18))),
        border: Border {
            width: 1.0,
            color: palette.success.base.color.scale_alpha(0.45),
            radius: 14.0.into(),
        },
        ..Default::default()
    }
}

pub fn settings_page_heading_with_help<
    'a,
    'theme,
    Message: crate::selectable_text::markdown_selection::SelectionMessage + 'static,
>(
    i18n: desktop_i18n::I18n,
    theme: impl Into<Option<&'theme Theme>>,
    title: &'a str,
    description: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    super::help::settings_selectable_help_label(
        i18n,
        theme,
        title,
        text(title).size(SETTINGS_PAGE_TITLE_SIZE),
        description,
    )
    .wrap()
    .into()
}
pub fn settings_group_heading_with_help<
    'a,
    'theme,
    Message: crate::selectable_text::markdown_selection::SelectionMessage + 'static,
>(
    i18n: desktop_i18n::I18n,
    theme: impl Into<Option<&'theme Theme>>,
    title: &'a str,
    description: impl Into<Cow<'a, str>>,
) -> Element<'a, Message> {
    settings_group_header(
        super::help::settings_selectable_help_label(
            i18n,
            theme,
            title,
            text(title).size(17),
            description,
        )
        .wrap(),
    )
}
pub fn settings_flexible_row_with_help<
    'a,
    Message: crate::selectable_text::markdown_selection::SelectionMessage + 'static,
>(
    i18n: desktop_i18n::I18n,
    theme: &Theme,
    label: &'a str,
    description: impl Into<Cow<'a, str>>,
    max_control_width: f32,
    control: impl Into<Element<'a, Message>>,
) -> iced::widget::Container<'a, Message> {
    let label = super::help::settings_selectable_help_label(
        i18n,
        theme,
        label,
        settings_field_label(label),
        description,
    )
    .width(Length::Fill)
    .wrap();
    settings_flexible_row_with_label(label, max_control_width, control)
}
