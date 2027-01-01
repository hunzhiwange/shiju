use super::ClassicThemeChrome;
use crate::app::components::{chat_panel, input_panel};
use crate::app::message::{ChatMessage, ProjectMessage, ViewMessage};
use crate::app::{App, Message};
use desktop_chat_view::panel::PanelPhase;
use desktop_navigation::components::top_bar::Sections;
use desktop_workspace::views::project::components::session_actions::Action;
use iced::widget::{button, column, container, responsive, row, text, themer};
use iced::{Alignment, Color, Element, Length, Padding, Size};

pub(super) const MENU_HEIGHT: f32 = 28.0;
const FACE: Color = Color::from_rgb8(212, 208, 200);
const SHADE: Color = Color::from_rgb8(128, 128, 128);
const EDGE: Color = Color::from_rgb8(64, 64, 64);

fn surface(color: Color) -> container::Style {
    container::Style {
        background: Some(color.into()),
        text_color: Some(Color::BLACK),
        ..Default::default()
    }
}

// Each layer reserves its own pixel so adjacent controls never obscure the bevel.
fn bevel<'a>(content: Element<'a, Message>, inset: bool, height: Length) -> Element<'a, Message> {
    let layers = if inset {
        [(EDGE, FACE), (SHADE, Color::WHITE)]
    } else {
        [(Color::WHITE, SHADE), (FACE, EDGE)]
    };
    layers.into_iter().fold(content, |inner, (light, dark)| {
        let upper = container(inner)
            .width(Length::Fill)
            .height(height)
            .padding(Padding::ZERO.top(1.0).left(1.0))
            .style(move |_| surface(light));
        container(upper)
            .width(Length::Fill)
            .height(height)
            .padding(Padding::ZERO.bottom(1.0).right(1.0))
            .style(move |_| surface(dark))
            .into()
    })
}

pub(super) fn toolbar<'a>(
    app: &'a App,
    parts: Sections<'a, Message>,
    height: f32,
    insets: Padding,
) -> Element<'a, Message> {
    let caption = container(
        row![
            parts.traffic_light_spacer,
            parts.workspace_mode,
            parts.left_drag_spacer,
            parts.page_history,
            parts.right_drag_spacer,
            parts.settings,
        ]
        .align_y(Alignment::Center)
        .spacing(3),
    )
    .width(Length::Fill)
    .height(height)
    .padding(Padding::ZERO.left(5.0).top(insets.top).right(insets.right + 5.0))
    .style(|_| ClassicThemeChrome::WindowsXpClassicLight.titlebar_style());
    let menu = container(
        row![
            parts.file_menu,
            parts.edit_menu,
            parts.view_menu,
            parts.help_menu,
            iced::widget::Space::new().width(Length::Fill),
            parts.open_external_module,
            parts.gateway_services,
            parts.project_view_tools,
        ]
        .align_y(Alignment::Center)
        .spacing(2),
    )
    .width(Length::Fill)
    .center_y(MENU_HEIGHT - 4.0)
    .padding([0, 4])
    .style(|_| surface(FACE));
    let menu =
        themer(Some(app.appearance.app_theme.clone()), bevel(menu.into(), false, Length::Shrink));
    column![caption, menu].into()
}

fn tool<'a>(label: String, action: Message) -> Element<'a, Message> {
    button(text(label).size(12))
        .padding([3, 9])
        .style(|_, status| {
            let pressed = status == button::Status::Pressed;
            let hovered = status == button::Status::Hovered;
            button::Style {
                background: Some(
                    if hovered { Color::from_rgb8(228, 224, 216) } else { FACE }.into(),
                ),
                text_color: Color::BLACK,
                border: iced::Border {
                    color: if pressed { EDGE } else { Color::WHITE },
                    width: 1.0,
                    ..Default::default()
                },
                shadow: iced::Shadow {
                    color: if pressed { Color::WHITE } else { EDGE },
                    offset: iced::Vector::new(1.0, 1.0),
                    blur_radius: 0.0,
                },
                ..Default::default()
            }
        })
        .on_press(action)
        .into()
}

pub(crate) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let mut content = column![].width(Length::Fill).height(Length::Fill).spacing(4);
    if pane.focused && pane.phase == PanelPhase::Started {
        content = content.push(chat_panel::header::chat_header_view(app));
    }
    let document = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([2, 5])
        .style(|_| surface(Color::WHITE));
    content = content.push(bevel(document.into(), true, Length::Fill));
    if pane.focused && size.height >= 320.0 {
        let mut tools = row![tool(
            i18n.__("文件").into(),
            Message::Project(Box::new(ProjectMessage::AttachmentFilesPick)),
        )]
        .spacing(5);
        if let Some(id) = pane.session.filter(|_| pane.phase == PanelPhase::Started) {
            tools = tools.push(tool(
                i18n.__("消息记录").into(),
                Message::View(Box::new(ViewMessage::SessionAction(Action::Find(id.to_owned())))),
            ));
        }
        if size.width >= 360.0 && app.main_tabs.active_chat.is_none() {
            tools = tools.push(tool(
                i18n.__("全屏").into(),
                Message::Chat(Box::new(ChatMessage::ToggleFullscreen)),
            ));
        }
        content = content.push(container(tools.wrap()).padding([1, 3]));
    }
    let input = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    // The shortcuts are transparent. Keep the dark inset edge behind its one-pixel rim.
    let input = container(input).width(Length::Fill).style(|_| surface(FACE));
    let window = container(content.push(bevel(input.into(), true, Length::Shrink)))
        .padding(4)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| surface(FACE));
    // Tool summaries and composer counters use secondary text on white.
    let theme = &app.appearance.app_theme;
    let chat_theme = iced::Theme::custom_with_fn(theme.to_string(), theme.palette(), |_| {
        let mut colors = *theme.extended_palette();
        colors.secondary.base.color = FACE;
        colors.secondary.base.text = Color::BLACK;
        colors
    });
    themer(Some(chat_theme), bevel(window.into(), false, Length::Fill)).into()
}
