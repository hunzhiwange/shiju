use crate::app::components::{chat_panel, input_panel, top_bar};
use crate::app::{App, Message};
use config_ui::DesktopLocale;
use desktop_chat_input::input_panel::usage;
use desktop_chat_view::panel::PanelPhase;
use iced::widget::{Space, column, container, responsive, row, svg, text};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, Size, gradient};

#[path = "pursuit.rs"]
mod pursuit;

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let pursuit = top_bar::chat_layout(app) == top_bar::ChatLayout::Pursuit;
    let dark = app.appearance.app_theme.extended_palette().is_dark;
    let rgb = Color::from_rgb8;
    let paper = if pursuit {
        app.appearance.app_theme.palette().background
    } else if dark {
        rgb(8, 20, 45)
    } else {
        rgb(244, 251, 255)
    };
    let edge = if pursuit {
        rgb(255, 116, 36)
    } else if dark {
        rgb(49, 212, 255)
    } else {
        rgb(11, 115, 212)
    };
    let alpha = if !top_bar::is_panoramic_theme(app) {
        1.0
    } else if pane.phase == PanelPhase::Empty {
        0.18
    } else if dark {
        0.78
    } else {
        0.86
    };
    let mut content = column![].width(Length::Fill).height(Length::Fill);
    if pursuit {
        content = content.push(pursuit::banner(app, pane, size, dark));
    }
    if pane.focused && pane.phase == PanelPhase::Started {
        content = content.push(
            container(chat_panel::header::chat_header_view(app))
                .width(Length::Fill)
                .padding([3, 8])
                .style(move |_| container::Style {
                    background: Some(paper.into()),
                    ..Default::default()
                }),
        );
    }
    content = content.push(
        container(body).width(Length::Fill).height(Length::Fill).padding([4, 7]).style(move |_| {
            container::Style {
                background: Some(paper.scale_alpha(alpha).into()),
                ..Default::default()
            }
        }),
    );
    let input = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    // Quick actions inherit the app palette and need an opaque surface above the racing gradient.
    let input = container(input).width(Length::Fill).style(move |_| container::Style {
        background: Some(paper.into()),
        border: iced::border::rounded(6),
        ..Default::default()
    });
    // Keep the editor first so resizing across the preview breakpoint preserves focus.
    let mut editor = row![input].align_y(iced::Center).spacing(8);
    if pursuit
        && size.width >= 940.0
        && size.height >= 480.0
        && let Some(path) = app
            .appearance
            .active_theme_skin
            .as_ref()
            .and_then(|skin| skin.background_path.as_deref())
    {
        let width = (size.width - 720.0).min(320.0);
        editor = editor.push(
            iced::widget::image(iced::widget::image::Handle::from_path(path.to_owned()))
                .width(width)
                .height(width * 0.625)
                .content_fit(iced::ContentFit::Contain),
        );
    }
    let mut dock = column![].spacing(4);
    if size.width >= 255.0 && size.height >= 320.0 {
        dock = dock.push(instruments(app, pane, size.width));
    }
    let base = if pursuit {
        rgb(14, 24, 36)
    } else if dark {
        rgb(11, 18, 52)
    } else {
        rgb(7, 63, 138)
    };
    let start = if pursuit { rgb(117, 43, 16) } else { rgb(15, 117, 184) };
    let end = if pursuit { rgb(23, 54, 73) } else { rgb(7, 28, 68) };
    content
        .push(container(dock.push(editor)).width(Length::Fill).padding([6, 8]).style(move |_| {
            container::Style {
                background: Some(Background::Gradient(Gradient::Linear(
                    gradient::Linear::new(Degrees(112.0))
                        .add_stop(0.0, start)
                        .add_stop(0.28, base)
                        .add_stop(0.84, end)
                        .add_stop(1.0, base),
                ))),
                border: Border {
                    color: if pane.focused { edge } else { base },
                    width: 1.0,
                    radius: if pursuit { 1.0.into() } else { 7.0.into() },
                },
                ..Default::default()
            }
        }))
        .into()
}

fn instruments(
    app: &App,
    pane: input_panel::ComposerPane<'_>,
    width: f32,
) -> Element<'static, Message> {
    let (ready, active, loading, queue, context) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => ("就绪", "执行中", "加载中", "排队", "上下文"),
        DesktopLocale::TraditionalChinese => ("就緒", "執行中", "載入中", "排隊", "上下文"),
        DesktopLocale::English => ("READY", "RUNNING", "LOADING", "QUEUE", "CONTEXT"),
    };
    let lifecycle = pane.runtime.map(|r| &r.request_lifecycle);
    let running = lifecycle.is_some_and(|r| r.is_requesting);
    let count = lifecycle.map_or(0, |r| r.queue.len());
    let state = if running {
        active
    } else if pane.phase == PanelPhase::Loading {
        loading
    } else {
        ready
    };
    let cyan = Color::from_rgb8(86, 242, 255);
    let amber = Color::from_rgb8(255, 187, 57);
    let signal = if running { amber } else { cyan };
    let label = |s| text(s).size(12).color(Color::WHITE);
    let mut hud = row![
        svg(svg::Handle::from_memory(include_bytes!("speedometer.svg").as_slice()))
            .width(44)
            .height(26),
        text(state).size(13).color(signal),
        Space::new().width(Length::Fill),
    ]
    .spacing(8)
    .align_y(iced::Center);
    // The usage provider reports only the active session.
    if pane.focused && width >= 480.0 && pane.phase == PanelPhase::Started {
        let input = input_panel::usage::input(app);
        if input.model.is_some_and(|model| model.input_limit > 0)
            && usage::latest_reported_step(input.steps).is_some()
        {
            let percent = usage::get_usage_rate_percent(input);
            let mut ticks = row![].spacing(2).align_y(iced::Bottom);
            for i in 0..20 {
                let color = if percent <= (i * 5) as f32 {
                    Color::WHITE.scale_alpha(0.22)
                } else if i >= 16 {
                    amber
                } else {
                    cyan
                };
                ticks = ticks.push(container(Space::new().width(4).height(6 + i / 2)).style(
                    move |_| container::Style {
                        background: Some(color.into()),
                        ..Default::default()
                    },
                ));
            }
            hud = hud
                .push(label(context))
                .push(ticks)
                .push(text(format!("{percent:.0}%")).size(13).color(Color::WHITE))
                .push(Space::new().width(Length::Fill));
        }
    }
    hud.push(label(queue)).push(text(format!("{count:02}")).size(15).color(signal)).into()
}
