use crate::app::components::top_bar::ChatLayout;
use crate::app::components::{chat_panel, input_panel, top_bar};
use crate::app::{App, Message};
use config_ui::DesktopLocale;
use desktop_chat_view::panel::PanelPhase;
use iced::widget::{Space, column, container, responsive, row, svg, text};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, Size, gradient};

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let dark = app.appearance.app_theme.extended_palette().is_dark;
    let rgb = Color::from_rgb8;
    let layout = top_bar::chat_layout(app);
    let (amber, standby, armor, edge) = match layout {
        ChatLayout::CounterStrike => {
            (rgb(255, 188, 71), rgb(142, 194, 255), rgb(35, 41, 31), rgb(123, 80, 33))
        }
        ChatLayout::AvaWarfare => {
            (rgb(255, 213, 121), rgb(134, 227, 177), rgb(22, 40, 34), rgb(65, 114, 89))
        }
        _ => (rgb(255, 197, 101), rgb(133, 215, 236), rgb(23, 29, 36), rgb(166, 78, 17)),
    };
    let paper = match (layout, dark) {
        (ChatLayout::CounterStrike, true) => rgb(22, 27, 18),
        (ChatLayout::CounterStrike, false) => rgb(248, 245, 236),
        (ChatLayout::AvaWarfare, true) => rgb(17, 25, 22),
        (ChatLayout::AvaWarfare, false) => rgb(246, 248, 245),
        (_, true) => rgb(15, 20, 27),
        (_, false) => rgb(251, 248, 240),
    };
    let panorama = top_bar::is_panoramic_theme(app);
    let alpha = if !panorama {
        1.0
    } else if pane.phase == PanelPhase::Empty {
        if layout == ChatLayout::Tactical { 0.18 } else { 0.10 }
    } else if dark {
        0.76
    } else {
        0.84
    };
    let lifecycle = pane.runtime.map(|runtime| &runtime.request_lifecycle);
    let running = lifecycle.is_some_and(|state| state.is_requesting);
    let loading = pane.phase == PanelPhase::Loading;
    let signal = if running { amber } else { standby };
    let mut content = column![].width(Length::Fill).height(Length::Fill);
    if size.height >= 320.0 && size.width >= 280.0 {
        let locale = app.general_settings.desktop_locale;
        let map = match (layout, locale) {
            (ChatLayout::CounterStrike, DesktopLocale::SimplifiedChinese) => "沙城决胜局",
            (ChatLayout::CounterStrike, DesktopLocale::TraditionalChinese) => "沙城決勝局",
            (ChatLayout::CounterStrike, DesktopLocale::English) => "SANDSTONE FINAL",
            (ChatLayout::AvaWarfare, DesktopLocale::SimplifiedChinese) => "广场战车护送",
            (ChatLayout::AvaWarfare, DesktopLocale::TraditionalChinese) => "廣場戰車護送",
            (ChatLayout::AvaWarfare, DesktopLocale::English) => "PLAZA ESCORT",
            (_, DesktopLocale::SimplifiedChinese) => "运输船",
            (_, DesktopLocale::TraditionalChinese) => "運輸船",
            (_, DesktopLocale::English) => "TRANSPORT SHIP",
        };
        let (loading_label, ready, busy, queue) = match locale {
            DesktopLocale::SimplifiedChinese => ("载入中", "待命", "执行中", "排队"),
            DesktopLocale::TraditionalChinese => ("載入中", "待命", "執行中", "排隊"),
            DesktopLocale::English => ("LOADING", "READY", "ACTIVE", "QUEUE"),
        };
        let state = if running {
            busy
        } else if loading {
            loading_label
        } else {
            ready
        };
        let scope = svg::Handle::from_memory(include_bytes!("scope.svg").as_slice());
        let mut hud = row![
            svg(scope).width(30).height(30),
            text(map).size(14).color(Color::WHITE),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(iced::Center);
        if size.width >= 460.0 {
            let count = lifecycle.map_or(0, |state| state.queue.len());
            hud = hud.push(text(format!("{queue}  {count:02}")).size(13).color(Color::WHITE));
        }
        if layout == ChatLayout::Tactical || size.width >= 400.0 {
            let meter = match layout {
                ChatLayout::CounterStrike => row![
                    indicator(23, 4, standby),
                    indicator(5, 12, signal),
                    indicator(23, 4, amber.scale_alpha(if running { 1.0 } else { 0.35 })),
                ]
                .spacing(4),
                ChatLayout::AvaWarfare => {
                    let stage = if running {
                        2
                    } else if loading {
                        0
                    } else {
                        1
                    };
                    row![
                        indicator(8, 8, if stage == 0 { signal } else { standby }),
                        indicator(12, 2, standby.scale_alpha(0.55)),
                        indicator(
                            8,
                            8,
                            if stage >= 1 { signal } else { standby.scale_alpha(0.25) }
                        ),
                        indicator(12, 2, standby.scale_alpha(0.55)),
                        indicator(
                            8,
                            8,
                            if stage == 2 { signal } else { standby.scale_alpha(0.25) }
                        ),
                    ]
                }
                _ => row![
                    indicator(4, 6, signal),
                    indicator(4, 10, signal),
                    indicator(4, 14, signal)
                ]
                .spacing(10),
            };
            hud = hud.push(meter.align_y(iced::Center));
        }
        hud = hud.push(text(state).size(13).color(signal));
        content =
            content.push(container(hud).padding([4, 12]).width(Length::Fill).style(move |_| {
                container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(
                        gradient::Linear::new(Degrees(105.0))
                            .add_stop(0.0, rgb(64, 76, 86))
                            .add_stop(0.38, armor)
                            .add_stop(0.76, rgb(13, 18, 23))
                            .add_stop(
                                1.0,
                                if layout == ChatLayout::Tactical { rgb(68, 48, 28) } else { edge },
                            ),
                    ))),
                    border: Border {
                        color: if layout == ChatLayout::Tactical { amber } else { signal }
                            .scale_alpha(0.65),
                        width: 1.0,
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }));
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
    let transcript_bg =
        if panorama && pane.phase == PanelPhase::Empty && layout != ChatLayout::Tactical {
            Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0))
                    .add_stop(0.0, paper.scale_alpha(0.32))
                    .add_stop(0.22, paper.scale_alpha(alpha))
                    .add_stop(0.76, paper.scale_alpha(alpha))
                    .add_stop(1.0, paper.scale_alpha(0.30)),
            ))
        } else {
            paper.scale_alpha(alpha).into()
        };
    let transcript =
        container(body).padding([4, 7]).width(Length::Fill).height(Length::Fill).style(move |_| {
            container::Style { background: Some(transcript_bg), ..Default::default() }
        });
    let input = responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
        .height(Length::Shrink);
    let dock_bg = if dark && layout != ChatLayout::Tactical {
        armor
    } else {
        app.appearance.app_theme.palette().background
    };
    let dock_edge = if running && layout != ChatLayout::Tactical {
        signal
    } else if dark {
        amber
    } else {
        edge
    };
    let dock =
        container(input).width(Length::Fill).padding([6, 8]).style(move |_| container::Style {
            background: Some(dock_bg.into()),
            border: Border {
                width: 1.0,
                color: if pane.focused { dock_edge } else { dock_bg },
                ..Default::default()
            },
            ..Default::default()
        });
    content.push(transcript).push(dock).into()
}

fn indicator<'a>(width: u32, height: u32, color: Color) -> Element<'a, Message> {
    container(Space::new().width(width).height(height))
        .style(move |_| container::Style { background: Some(color.into()), ..Default::default() })
        .into()
}
