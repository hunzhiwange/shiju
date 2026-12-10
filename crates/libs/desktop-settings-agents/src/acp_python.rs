use crate::acp_update::Update;
use crate::acp_update_message::{AcpMessage, Message, PythonMessage};
use crate::acp_view::{Input, install_text_block};
use crate::help::settings_hover_help_label;
use crate::message::{AcpMessage as ViewMessage, Event};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, primary_action_btn_style, rounded_action_btn_style,
    settings_error_banner, settings_group_card, settings_group_header, settings_help_copy_state,
    settings_muted_text_style,
};
use gateway_desktop_settings::{AcpInstallReport, AcpPythonStatus, GatewayDesktopSettingsClient};
use iced::widget::{button, column, row, text};
use iced::{Alignment, Element, Length, Task};

#[derive(Debug, Clone, Default)]
pub(crate) struct State {
    pub generation: u64,
    pub installing: bool,
    pub visible: bool,
    checking: bool,
    expanded: bool,
    status: Option<Result<AcpPythonStatus, String>>,
    report: Option<Result<AcpInstallReport, String>>,
}

impl State {
    fn status(&self) -> Option<&AcpPythonStatus> {
        self.status.as_ref().and_then(|result| result.as_ref().ok())
    }

    fn can_install(&self, acp_installing: bool) -> bool {
        !self.checking
            && !self.installing
            && !acp_installing
            && self
                .status()
                .is_some_and(|status| status.interpreter.is_none() && status.install_supported)
    }
}

pub(crate) fn refresh(app: &mut Update<'_>) -> Task<Message> {
    let state = &mut app.state.python;
    if state.installing || state.checking {
        return Task::none();
    }
    state.checking = true;
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    let client = app.client.clone();
    Task::perform(
        async move {
            GatewayDesktopSettingsClient::new(client?.transport().clone()).acp_python_status().await
        },
        move |result| {
            Message::Acp(AcpMessage::Python(PythonMessage::StatusLoaded { generation, result }))
        },
    )
}

pub(crate) fn update(app: &mut Update<'_>, message: PythonMessage) -> Task<Message> {
    let state = &mut app.state.python;
    match message {
        PythonMessage::Refresh => refresh(app),
        PythonMessage::TogglePanel => {
            state.visible = !state.visible;
            Task::none()
        }
        PythonMessage::ToggleDetails => {
            state.expanded = !state.expanded;
            Task::none()
        }
        PythonMessage::StatusLoaded { generation, result } if generation == state.generation => {
            state.checking = false;
            state.status = Some(result);
            Task::none()
        }
        PythonMessage::Install if state.can_install(app.state.installing_agent.is_some()) => {
            state.installing = true;
            state.expanded = true;
            state.report = None;
            state.generation = state.generation.wrapping_add(1);
            let generation = state.generation;
            let client = app.client.clone();
            Task::perform(
                async move {
                    GatewayDesktopSettingsClient::new(client?.transport().clone())
                        .acp_python_install()
                        .await
                },
                move |result| {
                    Message::Acp(AcpMessage::Python(PythonMessage::InstallCompleted {
                        generation,
                        result,
                    }))
                },
            )
        }
        PythonMessage::InstallCompleted { generation, result }
            if generation == state.generation =>
        {
            state.installing = false;
            state.report = Some(result);
            refresh(app)
        }
        _ => Task::none(),
    }
}

pub(crate) fn view(input: Input<'_>) -> Element<'_, Event> {
    let i18n = I18n::new(input.locale);
    let state = &input.state.python;
    let acp_installing = input.state.installing_agent.is_some();
    let tr = |label: &'static str| i18n.__(label);
    let event = |message| Event::Acp(ViewMessage::Python(message));
    let status = state.status();
    let interpreter = status.and_then(|status| status.interpreter.as_ref());
    let needs_restart = status.is_some_and(|status| status.restart_required);
    let summary = if state.installing {
        tr("正在网关主机安装 Python…").to_owned()
    } else if state.checking || state.status.is_none() {
        tr("正在检测网关 Python 环境…").to_owned()
    } else if needs_restart {
        tr("Python 已安装，请重启网关后再安装 ACP").to_owned()
    } else if let Some(python) = interpreter {
        i18n.sprintf("网关 Python %s 可用", &[python.version.as_str().into()])
    } else if status.is_some() {
        tr("网关未检测到可用的 Python，部分 ACP 安装需要 Python。").to_owned()
    } else {
        tr("无法检测网关 Python 环境").to_owned()
    };

    let details_label = if state.expanded { "收起安装详情" } else { "展开安装详情" };
    let mut actions = row![].spacing(8).align_y(Alignment::Center);
    if needs_restart {
        actions = actions.push(
            button(text(tr("前往服务端网关")).size(13))
                .padding(SETTINGS_CONTROL_PADDING)
                .style(primary_action_btn_style)
                .on_press(Event::OpenGatewaySettings),
        );
    } else if state.installing
        || status.is_some_and(|status| status.interpreter.is_none() && status.install_supported)
    {
        let label = if state.installing { "安装中…" } else { "一键安装 Python" };
        actions = actions.push(
            button(text(tr(label)).size(13))
                .padding(SETTINGS_CONTROL_PADDING)
                .style(primary_action_btn_style)
                .on_press_maybe(
                    state.can_install(acp_installing).then(|| event(PythonMessage::Install)),
                ),
        );
    }
    actions = actions
        .push(
            button(text(tr("重新检测")).size(13))
                .padding(SETTINGS_CONTROL_PADDING)
                .style(rounded_action_btn_style)
                .on_press_maybe(
                    (!state.installing && !state.checking).then(|| event(PythonMessage::Refresh)),
                ),
        )
        .push(
            button(text(tr(details_label)).size(13))
                .padding(SETTINGS_CONTROL_PADDING)
                .style(rounded_action_btn_style)
                .on_press(event(PythonMessage::ToggleDetails)),
        );

    let title = tr("Python 环境");
    let mut content = column![
        settings_group_header(
            settings_hover_help_label(
                input.help,
                i18n,
                input.theme,
                title,
                text(title).size(14),
                tr("部分 ACP 在安装时需要 Python 来运行安装脚本和应用补丁。如果你不使用 ACP，可以跳过 Python 安装。"),
            )
            .wrap(),
        ),
        text(summary).size(13),
        actions.wrap(),
    ]
    .spacing(10)
    .width(Length::Fill);
    if state.expanded {
        if let Some(status) = status {
            content = content.push(
                text(format!("{} · {} / {}", tr("网关平台"), status.os, status.arch))
                    .size(12)
                    .style(settings_muted_text_style),
            );
            if let Some(python) = interpreter {
                let (icon, copied_label) =
                    settings_help_copy_state(input.last_copied_code_hash, &python.executable);
                let copy_label = if icon == Icon::Check { copied_label } else { "复制" };
                content = content.push(install_text_block(
                    tr("解释器路径"),
                    tr(copy_label),
                    python.executable.clone(),
                    Event::CopyText,
                ));
            } else if status.install_supported {
                content = content.push(
                    text(i18n.sprintf(
                        "一键安装会通过 uv 在网关账户下安装 Python %s。",
                        &[status.install_version.as_str().into()],
                    ))
                    .size(12)
                    .style(settings_muted_text_style),
                );
            } else {
                content = content.push(
                    text(tr("当前网关平台需要手动安装 Python"))
                        .size(12)
                        .style(settings_muted_text_style),
                );
            }
        } else if let Some(Err(error)) = &state.status {
            content = content.push(settings_error_banner(error.clone()));
        }
        match &state.report {
            Some(Ok(report)) => {
                let mut lines = report.steps.iter().map(|step| i18n.__(step)).collect::<Vec<_>>();
                lines.push(i18n.__(&report.message));
                content = content.push(install_text_block(
                    tr(if report.succeeded() { "安装完成" } else { "安装失败" }),
                    tr("复制安装输出"),
                    lines.join("\n"),
                    Event::CopyText,
                ));
            }
            Some(Err(error)) => content = content.push(settings_error_banner(error.clone())),
            None => {}
        }
        if interpreter.is_none() && !state.installing {
            content = content
                .push(text(tr("你可以请 WorkBuddy、识矩智能体或其他 Agent 协助安装。完成后重启对应网关，再回来重新检测。"))
                    .size(12).style(settings_muted_text_style))
                .push(install_text_block(
                    tr("Agent 协助安装"), tr("复制给 Agent"),
                    tr("请在运行识矩网关的主机上安装 Python 3.12，让网关服务账户能找到它。请验证 Python 版本和解释器路径，安装完成后告诉我如何重启这个网关。").into(),
                    Event::CopyText,
                ))
                .push(button(text(tr("前往服务端网关")).size(13))
                    .padding(SETTINGS_CONTROL_PADDING)
                    .style(rounded_action_btn_style)
                    .on_press(Event::OpenGatewaySettings));
        }
    }
    settings_group_card(content).into()
}
