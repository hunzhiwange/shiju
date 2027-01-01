mod stage;

use crate::app::components::{chat_panel, input_panel};
use crate::app::message::{ProjectMessage, ViewMessage};
use crate::app::{App, Message};
use desktop_chat_view::panel::PanelPhase;
use desktop_workspace::views::project::components::session_actions::Action;
use iced::widget::{Space, button, column, container, image, responsive, row, svg, text};
use iced::{
    Alignment, Background, Border, Color, Degrees, Element, Gradient, Length, Size, gradient,
};
use std::sync::OnceLock;

fn portrait() -> image::Handle {
    static PEER: OnceLock<image::Handle> = OnceLock::new();
    PEER.get_or_init(|| image::Handle::from_bytes(include_bytes!("peer.jpg").as_slice())).clone()
}

fn band(top: Color, bottom: Color, edge: Color) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
        ))),
        border: Border { color: edge, width: 1.0, radius: 2.0.into() },
        ..Default::default()
    }
}

fn tool<'a>(
    icon: &'static [u8],
    label: String,
    action: Message,
    large: bool,
) -> Element<'a, Message> {
    let side: u32 = if large { 26 } else { 18 };
    button(
        row![svg(svg::Handle::from_memory(icon)).width(side).height(side), text(label).size(12)]
            .align_y(Alignment::Center)
            .spacing(4),
    )
    .padding([2, 5])
    .style(|theme: &iced::Theme, status| button::Style {
        text_color: theme.palette().text,
        background: match status {
            button::Status::Hovered => Some(Color::WHITE.scale_alpha(0.26).into()),
            button::Status::Pressed => Some(Color::BLACK.scale_alpha(0.12).into()),
            _ => None,
        },
        border: Border { radius: 3.0.into(), ..Default::default() },
        ..desktop_ui_controls::system_settings_common::styles::rounded_action_btn_style(
            theme, status,
        )
    })
    .on_press(action)
    .into()
}

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let dark = app.appearance.app_theme.extended_palette().is_dark;
    let rgb = Color::from_rgb8;
    let (sky, sea, ice, base, paper, edge) = if dark {
        (
            rgb(37, 91, 143),
            rgb(16, 53, 93),
            rgb(39, 70, 103),
            rgb(19, 42, 69),
            rgb(12, 27, 46),
            rgb(61, 110, 148),
        )
    } else {
        (
            rgb(99, 230, 254),
            rgb(13, 161, 232),
            rgb(247, 253, 255),
            rgb(193, 219, 242),
            rgb(252, 253, 255),
            rgb(121, 174, 208),
        )
    };
    let i18n = desktop_i18n::I18n::new(app.general_settings.desktop_locale);
    let view = |action| Message::View(Box::new(action));
    let title: Element<'a, Message> = if pane.focused && pane.phase == PanelPhase::Started {
        chat_panel::header::chat_header_view(app)
    } else {
        text(i18n.__("对话").to_owned()).size(15).into()
    };
    let avatar =
        container(image(portrait()).width(32).height(38).content_fit(iced::ContentFit::Cover))
            .padding(2)
            .style(move |_| band(ice, base, edge));
    let mut header = column![
        row![avatar, container(title).width(Length::Fill)].align_y(Alignment::Center).spacing(7)
    ]
    .spacing(3);
    if pane.focused && size.width >= 440.0 {
        let mut tools = row![].spacing(8);
        if app.main_tabs.active_chat.is_none() {
            tools = tools.push(tool(
                include_bytes!("screen.svg"),
                i18n.__("全屏").into(),
                Message::Chat(Box::new(crate::app::message::ChatMessage::ToggleFullscreen)),
                true,
            ));
        }
        tools = tools.push(tool(
            include_bytes!("chart.svg"),
            i18n.__("用量").into(),
            view(ViewMessage::OpenUsage),
            true,
        ));
        if pane.runtime.is_some() {
            tools = tools
                .push(tool(
                    include_bytes!("monitor.svg"),
                    i18n.__("模型").into(),
                    view(ViewMessage::ToggleModelPopover),
                    true,
                ))
                .push(tool(
                    include_bytes!("star.svg"),
                    i18n.__("模式").into(),
                    view(ViewMessage::ToggleModePopover),
                    true,
                ));
        }
        header = header.push(tools.wrap());
    }
    let header =
        container(header).width(Length::Fill).padding([5, 8]).style(move |_| band(sky, sea, edge));
    let mut strip = row![].spacing(5).align_y(Alignment::Center);
    if pane.focused {
        strip = strip.push(tool(
            include_bytes!("folder.svg"),
            i18n.__("文件").into(),
            Message::Project(Box::new(ProjectMessage::AttachmentFilesPick)),
            false,
        ));
        if let Some(id) = pane.session.filter(|_| pane.phase == PanelPhase::Started) {
            strip = strip.push(tool(
                include_bytes!("history.svg"),
                i18n.__("消息记录").into(),
                view(ViewMessage::SessionAction(Action::Find(id.to_owned()))),
                false,
            ));
        }
    }
    let transcript = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([2, 7])
        .style(move |_| band(paper, paper, edge));
    let input = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    let mut left = column![transcript].width(Length::Fill).height(Length::Fill);
    if pane.focused {
        left = left.push(
            container(strip.wrap())
                .padding([2, 5])
                .width(Length::Fill)
                .style(move |_| band(ice, base, edge)),
        );
    }
    let mut panes = row![left.push(input)].spacing(8).height(Length::Fill);
    if size.width >= 740.0 && size.height >= 480.0 {
        let width = (size.width * 0.225).min((size.height - 120.0) / 3.0).min(245.0);
        let card = |peer| {
            container(stage::view(peer))
                .padding(2)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| band(if dark { ice } else { rgb(170, 243, 254) }, paper, edge))
        };
        panes = panes.push(
            column![card(true), Space::new().height(14), card(false)]
                .width(width)
                .height(Length::Fill),
        );
    }
    container(column![header, container(panes).padding([4, 5]).height(Length::Fill)])
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(1)
        .style(move |_| band(sea, base, edge))
        .into()
}
