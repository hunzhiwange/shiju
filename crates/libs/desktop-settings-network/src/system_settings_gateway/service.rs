use super::*;
use desktop_ui_controls::animated_switch::with_border_beam;
use iced::widget::column;

pub(super) fn service_action_button(
    label: &'static str,
    command: &'static str,
    running_command: Option<&str>,
) -> Element<'static, Message> {
    let is_running = running_command == Some(command);
    let text_label = if is_running { format!("{label}...") } else { label.to_string() };
    let icon = match command {
        "install" => Icon::Download,
        "start" => Icon::Play,
        "stop" => Icon::Square,
        "restart" => Icon::ArrowRepeat,
        "uninstall" => Icon::Trash,
        _ => Icon::BarChartFill,
    };
    let danger = is_danger_service_command(command);
    let disabled = running_command.is_some();
    let face = column![
        icon_svg(icon, 36.0).style(move |theme: &iced::Theme, _| {
            let color = if disabled {
                theme.palette().text.scale_alpha(if is_running { 1.0 } else { 0.45 })
            } else if danger || command == "start" {
                iced::Color::WHITE
            } else {
                theme.extended_palette().primary.strong.color
            };
            iced::widget::svg::Style { color: Some(color) }
        }),
        text(text_label).size(14).center(),
    ]
    .spacing(9)
    .align_x(Alignment::Center);
    let btn = button(container(face).center_x(Length::Fill).center_y(Length::Fill))
        .padding(8)
        .width(132)
        .height(132)
        .style(move |theme: &iced::Theme, status| {
            let mut style = if danger {
                danger_action_btn_style(theme, status)
            } else if command == "start" {
                primary_action_btn_style(theme, status)
            } else {
                rounded_action_btn_style(theme, status)
            };
            let accent = if danger { theme.palette().danger } else { theme.palette().primary };
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            style.border.radius = 66.0.into();
            if is_running || (!danger && command != "start") {
                style.background = Some(
                    accent.scale_alpha(if hovered || is_running { 0.20 } else { 0.08 }).into(),
                );
                style.border.width = if is_running { 3.0 } else { 1.5 };
                style.border.color =
                    accent.scale_alpha(if hovered || is_running { 0.9 } else { 0.38 });
            }
            if !disabled || is_running {
                style.shadow = iced::Shadow {
                    color: accent.scale_alpha(if hovered || is_running { 0.36 } else { 0.16 }),
                    blur_radius: if hovered { 22.0 } else { 14.0 },
                    ..Default::default()
                };
            }
            style
        });

    let btn =
        btn.on_press_maybe(running_command.is_none().then(|| {
            Message::Gateway(GatewayMessage::ServiceCommandRequested(command.to_string()))
        }));
    with_border_beam(btn.into(), 66.0, !disabled || is_running, !is_running)
}

pub(super) fn service_cli_command(command: &str) -> String {
    format!("shiju server {command}")
}

pub(super) fn is_danger_service_command(command: &str) -> bool {
    matches!(command, "stop" | "uninstall")
}

pub fn service_command_copy_button(
    command: &'static str,
    copied_command: Option<&str>,
) -> Element<'static, Message> {
    let cli_command = service_cli_command(command);
    let copied = copied_command == Some(cli_command.as_str());
    let icon = if copied { Icon::Check } else { Icon::Copy };
    let icon = icon_svg(icon, 13.0).style(|theme: &iced::Theme, _| iced::widget::svg::Style {
        color: Some(theme.palette().text),
    });
    let indicator = container(icon).center_x(20).center_y(20);
    let content = row![
        text(cli_command.clone())
            .size(11)
            .height(Length::Fill)
            .align_y(iced::alignment::Vertical::Center)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        Space::new().width(Length::Fill),
        with_border_beam(indicator.into(), 10.0, copied, false),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    button(container(content).width(Length::Fill).height(Length::Fill).center_y(Length::Fill))
        .padding([4, 8])
        .width(Length::Fill)
        .height(Length::Fixed(40.0))
        .on_press(Message::Gateway(GatewayMessage::CopyServiceCommand(cli_command)))
        .style(rounded_action_btn_style)
        .into()
}

pub(super) fn service_action_cell(
    label: &'static str,
    command: &'static str,
    running_command: Option<&str>,
    copied_command: Option<&str>,
) -> Element<'static, Message> {
    column![
        service_action_button(label, command, running_command),
        container(service_command_copy_button(command, copied_command)).max_width(210),
    ]
    .align_x(Alignment::Center)
    .spacing(16)
    .width(Length::Fill)
    .into()
}

pub(super) fn service_controls_content<'a>(app: View<'a>) -> Element<'a, Message> {
    let s = app.gateway_settings;
    let running = s.service_action_running.as_deref();
    let copied_command = s.copied_service_command.as_deref();
    let actions = ["install", "start", "stop", "restart", "status", "uninstall"].map(|command| {
        service_action_cell(
            service_display_label(app.desktop_locale, command),
            command,
            running,
            copied_command,
        )
    });
    let actions = iced::widget::grid(actions).fluid(285).spacing(24).height(Length::Shrink);
    let actions = container(container(actions).max_width(880)).center_x(Length::Fill);

    let mut content = column![actions].spacing(24).width(Length::Fill);
    if let Some(output) = s.service_action_output.as_ref().filter(|value| !value.trim().is_empty())
    {
        let output = output.display(app.desktop_locale);
        let (headline, details) = output.trim().split_once('\n').unwrap_or((output.trim(), ""));
        let mut result = column![
            text(headline.trim().to_owned())
                .font(iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT })
                .size(28)
                .width(Length::Fill)
                .center()
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
        ]
        .spacing(12);
        if !details.trim().is_empty() {
            result = result.push(
                text(details.trim().to_owned())
                    .size(16)
                    .width(Length::Fill)
                    .center()
                    .style(|theme: &iced::Theme| iced::widget::text::Style {
                        color: Some(theme.palette().text.scale_alpha(0.82)),
                    })
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
            );
        }
        let panel = container(result).padding([32, 20]).width(Length::Fill).max_width(800).style(
            |theme: &iced::Theme| {
                let accent = theme.palette().primary;
                iced::widget::container::Style {
                    background: Some(accent.scale_alpha(0.07).into()),
                    border: iced::Border {
                        color: accent.scale_alpha(0.24),
                        width: 1.0,
                        radius: 16.0.into(),
                    },
                    ..Default::default()
                }
            },
        );
        content = content.push(container(panel).center_x(Length::Fill));
    }

    container(content).padding([22, 0]).width(Length::Fill).into()
}

pub fn service_display_label(locale: config_ui::DesktopLocale, command: &str) -> &'static str {
    let key = match command {
        "stop" => "停止服务",
        "uninstall" => "卸载服务",
        "install" => "安装服务",
        "start" => "启动服务",
        "restart" => "重启服务",
        "status" => "查询状态",
        _ => "服务命令",
    };
    connection_text(locale, key)
}
