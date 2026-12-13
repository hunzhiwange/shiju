use crate::help::{settings_group_heading_with_help, settings_hover_help_label};
use crate::message::{AcpMessage, AgentsMessage, Event};

use config_aggregate::AcpAgentConfig;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use gateway_desktop_settings::{AcpUpgradePolicy, AcpUpstreamCheck, AcpVersionInfo};
use desktop_ui_controls::selectable_text::markdown_selection::selectable_readonly_text;
use desktop_ui_controls::system_settings_common::icons::{icon_btn_svg_style, icon_svg};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_HEIGHT, SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE,
    primary_action_btn_style, rounded_action_btn_style,
    settings_close_button, settings_divider, settings_error_banner, settings_field_label,
    settings_flexible_row, tabs::sidebar_action, settings_group_header, settings_help_copy_state,
    settings_icon_tile_style,
    settings_modal_card_style, settings_modal_header, settings_modal_layout, settings_modal_overlay,
    settings_muted_text_style, settings_panel, settings_panel_style, settings_section_content,
    settings_select, settings_success_banner, settings_success_banner_style, settings_text_input,
    settings_value_badge,
};
use iced::widget::{Space, button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Font, Length};

use crate::acp_diagnostic::diagnostic_status;
use crate::acp_state::AcpInstallFilter;
use crate::acp_update_message::PythonMessage;

use crate::acp::{
    EMPLOYEE_ACP_HINT, acp_description, acp_title, built_in_agent_display_name, command_line,
    filtered_agents, setup_hint,
};

pub fn native_cli_products() -> impl Iterator<Item = vw_api_app_identity::AppCatalogEntry> {
    app_catalog::acp_projection::catalog_with_acp()
        .into_iter()
        .map(|app| app.metadata)
        .filter(|entry| entry.runtime_kinds.contains(&vw_api_app_identity::AppRuntimeKind::AcpAdapter))
}

pub fn acp_card<'a>(input: Input<'a>, agent: String, config: &'a AcpAgentConfig) -> Element<'a, Event> {
    let employee = agent == acp_agent_registry::EMPLOYEE_ACP_BACKEND;
    let builtin = built_in_agent_display_name(&agent).is_some();
    let enabled = input.state.enabled.contains(&agent);
    let installed = !employee && input.state.installed.get(&agent) == Some(&true);
    let saving = input.state.saving_agent.as_deref() == Some(agent.as_str());
    let testing = input.state.diagnostic_agent.as_deref() == Some(agent.as_str())
        && input.state.diagnostic_id.is_some();
    let toggle_label = if saving {
        I18n::new(input.locale).__("保存中...")
    } else if enabled {
        I18n::new(input.locale).__("禁用")
    } else {
        I18n::new(input.locale).__("启用")
    };

    let locale = input.locale;
    let tr = move |label: &'static str| I18n::new(locale).__(label);

    let toggle_message = if input.state.loading || input.state.adding_agent || input.state.saving_agent.is_some() {
        None
    } else {
        Some(Event::Acp(AcpMessage::SetEnabled {
            agent: agent.clone(),
            enabled: !enabled,
        }))
    };
    let summary_agent = agent.clone();
    let icon = input.employee_icon.filter(|_| employee)
        .or_else(|| input.state.icons.get(&agent).map(String::as_str));
    let summary = responsive(move |size| {
        let title = tr(acp_title(&summary_agent));
        let labels = row![
            settings_hover_help_label(
                input.help,
                I18n::new(locale),
                input.theme,
                title,
                text(title).size(16),
                tr(acp_description(&summary_agent)),
            )
            .wrap(),
            settings_value_badge(tr(if enabled { "已启用" } else { "未启用" })),
        ];
        let labels = if builtin {
            labels.push(settings_value_badge(tr("内置 ACP")))
        } else {
            labels
        };
        let labels = if installed {
            labels.push(
                container(text(tr("已安装")).size(12))
                    .padding([3, 8])
                    .style(settings_success_banner_style),
            )
        } else {
            labels
        };
        let identity = row![
            container(desktop_ui_controls::agent_icons::acp(icon, &summary_agent, 28.0))
                .center_x(44.0)
                .center_y(44.0)
                .style(settings_icon_tile_style),
            labels.spacing(8).align_y(Alignment::Center).wrap(),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        let edit = if employee {
            Event::Agents(AgentsMessage::ProfileOpen(crate::acp::EMPLOYEE_ACP_PROFILE.into()))
        } else {
            acp_message(AcpMessage::EditAgent(summary_agent.clone()))
        };
        let actions = row![
            button(text(tr("编辑")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press(edit),
            button(text(tr(if testing { "取消测试" } else { "测试连接" })).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(if testing {
                    Some(acp_message(AcpMessage::CancelDiagnostic))
                } else {
                    input.state
                        .diagnostic_id
                        .is_none()
                        .then(|| acp_message(AcpMessage::TestAgent(summary_agent.clone())))
                }),
            button(text(toggle_label).size(13))
                .padding([7, 12])
                .style(if enabled || saving {
                    rounded_action_btn_style
                } else {
                    primary_action_btn_style
                })
                .on_press_maybe(toggle_message.clone()),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        let actions = if cfg!(not(target_arch = "wasm32")) {
            let product = app_catalog::acp_projection::native_cli_app_id(&summary_agent);
            actions.push(
                button(text(tr("管理原生 CLI")).size(13))
                    .padding([7, 12])
                    .style(rounded_action_btn_style)
                    .on_press(Event::ManageNativeCli(product)),
            )
        } else {
            actions
        }
        .wrap();
        if size.width >= 740.0 {
            row![identity, actions].spacing(12).align_y(Alignment::Center).into()
        } else {
            column![identity, actions].spacing(8).into()
        }
    })
    .height(Length::Shrink);

    let mut content = column![summary].spacing(10);
    if employee {
        content = content.push(text(tr(EMPLOYEE_ACP_HINT)).size(12).style(settings_muted_text_style));
    } else {
        let copied = input.state.copied_agent.as_deref() == Some(agent.as_str());
        let command = command_line(config);
        let guide = builtin.then(|| crate::acp_native_model_help::guide(&agent, locale)).flatten();
        content = content
            .push(settings_divider())
            .push(installation_section(input, &agent, builtin, guide.is_some()));
        if let Some(guide) = guide {
            if input.state.native_model_help_expanded.contains(&agent) {
                content = content.push(native_model_help(
                    locale,
                    guide,
                    input.last_copied_code_hash,
                ));
            }
        } else {
            content = content.push(
                text(tr(if builtin {
                    "请在网关主机完成 ACP 所需的登录或配置。"
                } else {
                    setup_hint(&agent)
                }))
                .size(12)
                .style(settings_muted_text_style),
            );
        }
        content = content
            .push(
                container(
                    row![
                        text(command.clone()).size(12).width(Length::Fill),
                        button(
                            text(if copied { "✓" } else { I18n::new(input.locale).__("复制") })
                                .size(12)
                        )
                        .padding([5, 10])
                        .on_press(Event::Acp(AcpMessage::CopyCommand {
                            agent: agent.clone(),
                            command
                        }))
                        .style(rounded_action_btn_style),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(8)
                )
                .padding([9, 12])
                .width(Length::Fill)
                .style(|theme: &iced::Theme| {
                    let palette = theme.extended_palette();
                    iced::widget::container::Style {
                        text_color: Some(theme.palette().text.scale_alpha(0.92)),
                        background: Some(iced::Background::Color(
                            palette.background.weak.color.scale_alpha(0.58),
                        )),
                        border: iced::Border {
                            radius: 8.0.into(),
                            width: 1.0,
                            color: palette.background.strong.color.scale_alpha(0.55),
                        },
                        ..Default::default()
                    }
                }),
            );
    }
    if let Some(status) = input.state.diagnostic_results.get(&agent) {
        content = content.push(diagnostic_status(*status, input.frame, locale));
    }
    container(content).padding([16, 18]).width(Length::Fill).style(settings_panel_style).into()
}

pub(crate) fn native_model_help(
    locale: config_ui::DesktopLocale,
    guide: crate::acp_native_model_help::NativeModelGuide,
    last_copied_code_hash: Option<u64>,
) -> Element<'static, Event> {
    let i18n = I18n::new(locale);
    let tr = |label: &'static str| i18n.__(label);
    let mut paragraphs = vec![tr("先在安装区确认 CLI，再在实际执行 ACP 的主机和同一运行账户下完成厂商配置；当前设置指向网关主机，桌面可能在另一台机器。").to_owned()];
    for (title, body) in [
        ("登录或配置供应商", Some(guide.auth)),
        ("选择原生模型", Some(guide.model)),
        ("验证模型请求", Some(guide.verify)),
        ("适用限制", guide.limit),
    ] {
        if let Some(body) = body {
            paragraphs.push(format!("{}\n{body}", tr(title)));
        }
    }
    paragraphs.push(tr("完成厂商配置后，在 ACP 卡片测试连接以确认握手；原生来源可用时，新建 ACP 会话选择「智能体原生模型」（工作台也称「CLI 本地模型」），发送「只回复 OK，不调用工具」验证模型请求。来源不可选时，按本条限制及现有能力界面核对执行环境。").to_owned());
    let body = paragraphs.join("\n\n");
    let (icon, copied_label) = settings_help_copy_state(last_copied_code_hash, &body);
    let copy_label = if icon == Icon::Check {
        copied_label
    } else {
        "复制全部"
    };
    let copy = button(text(tr(copy_label)).size(12))
        .padding([7, 12])
        .style(rounded_action_btn_style)
        .on_press(Event::CopyText(body.clone()));
    let mut section = column![
        copy,
        selectable_readonly_text(body, Length::Fill, Font::DEFAULT, &[], i18n),
    ]
    .spacing(8)
    .width(Length::Fill);
    if let Some(url) = guide.doc_url {
        section = section.push(
            button(text(tr("查看官方说明")).size(12))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press(Event::OpenUrlExternal(url.to_owned())),
        );
    }
    settings_panel(section).into()
}

fn installation_section<'a>(
    input: Input<'a>,
    agent: &str,
    builtin: bool,
    has_native_model_help: bool,
) -> Element<'a, Event> {
    let i18n = I18n::new(input.locale);
    let tr = |label: &'static str| i18n.__(label);
    if !builtin {
        return text(tr("请在网关主机自行安装或升级自定义 ACP。"))
            .size(12)
            .style(settings_muted_text_style)
            .into();
    }
    let state = input.state;
    let expanded = state.install_expanded.contains(agent);
    let instructions = state.install_instructions.get(agent).and_then(Option::as_ref);
    let version = instructions.and_then(|result| result.as_ref().ok())
        .and_then(|info| info.version_info.as_ref());
    let managed = version.is_some_and(|info| info.policy == AcpUpgradePolicy::Managed);
    let pinned = version.filter(|_| managed).and_then(|info| info.pinned.as_ref());
    let pinned_installed = version.and_then(|info| info.pinned_installed);
    let installing = state.installing_agent.as_deref() == Some(agent);
    let supported = state.install_supported(agent);
    let availability = match instructions {
        Some(Ok(info)) => desktop_i18n::apps::acp_install_availability(
            info.supported,
            info.unavailable_reason.as_deref(),
        ),
        Some(Err(_)) => "无法读取网关安装命令",
        None => "正在读取网关安装命令…",
    };
    let mut actions = row![
        button(text(tr(if expanded { "收起安装详情" } else { "展开安装详情" })).size(13))
            .padding([7, 14])
            .style(rounded_action_btn_style)
            .on_press(acp_message(AcpMessage::ToggleInstallDetails(agent.to_owned()))),
    ].spacing(8);
    if installing || (supported && pinned_installed != Some(true)) {
        let label = if installing {
            tr("安装中…").to_owned()
        } else if state.install_reports.get(agent).is_some_and(|report| !report.succeeded()) {
            tr("重试安装").to_owned()
        } else if let Some(pinned) = pinned {
            let label = if pinned_installed == Some(false) && state.installed.get(agent) == Some(&true) {
                "升级至 %s"
            } else {
                "安装或升级至 %s"
            };
            i18n.sprintf(label, &[pinned.version.as_str().into()])
        } else if managed {
            tr("安装或升级").to_owned()
        } else {
            tr("一键安装").to_owned()
        };
        actions = actions.push(
            button(text(label).size(13))
                .padding([7, 14])
                .style(rounded_action_btn_style)
                .on_press_maybe((state.installing_agent.is_none() && !state.python.installing)
                    .then(|| acp_message(AcpMessage::InstallAgent(agent.to_owned())))),
        );
    }
    if has_native_model_help {
        let chevron = if state.native_model_help_expanded.contains(agent) {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        actions = actions.push(
            button(
                row![
                    icon_svg(chevron, 12.0).style(icon_btn_svg_style),
                    text(tr("原生模型配置帮助")).size(13),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(rounded_action_btn_style)
            .on_press(acp_message(AcpMessage::ToggleNativeModelHelp(agent.to_owned()))),
        );
    }
    if installing {
        actions = actions.push(
            button(text(tr(if state.cancelling_install { "正在取消…" } else { "取消安装" })).size(13))
                .padding([7, 14])
                .style(rounded_action_btn_style)
                .on_press_maybe((!state.cancelling_install)
                    .then(|| acp_message(AcpMessage::CancelInstall))),
        );
    }
    let title = tr("官方安装包 / 安装器");
    let mut section = column![
        settings_hover_help_label(
            input.help,
            I18n::new(input.locale),
            input.theme,
            title,
            text(title).size(12),
            tr("网关按操作系统选择并执行安装程序，无需复制命令。"),
        ).wrap(),
        text(i18n.__(availability))
            .size(12).style(settings_muted_text_style),
        actions.align_y(Alignment::Center).wrap(),
    ].spacing(8).width(Length::Fill);
    if let Some(version) = version {
        section = section.push(version_section(i18n, agent, version, state.checking_upstream.contains(agent)));
    } else if matches!(instructions, Some(Ok(_))) {
        section = section.push(text(tr("当前网关未提供 ACP 版本信息。"))
            .size(12).style(settings_muted_text_style));
    }
    if !expanded {
        return section.into();
    }

    if let Some(Ok(info)) = instructions
        && let Some(note) = info.note.as_deref()
    {
        section = section.push(
            text(i18n.__(note))
                .size(12)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        );
    }

    if installing {
        let stage = state.install_progress.as_ref()
            .filter(|progress| !progress.stage.is_empty())
            .map_or_else(
                || tr("正在网关主机安装，完成后可查看输出。").to_string(),
                |progress| i18n.__(&progress.stage).to_owned(),
            );
        section = section.push(text(stage).size(12).style(settings_muted_text_style));
        if let Some(progress) = &state.install_progress
            && let Some(compiled_units) = progress.compiled_units
        {
            let summary = if let Some(elapsed) = progress.build_elapsed_seconds {
                i18n.sprintf(
                    "已完成 %u 个编译任务 · 已用时 %u 分 %u 秒",
                    &[compiled_units.into(), (elapsed / 60).into(), (elapsed % 60).into()],
                )
            } else {
                i18n.sprintf("已完成 %u 个编译任务", &[compiled_units.into()])
            };
            section = section.push(
                text(summary)
                    .size(12)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .style(settings_muted_text_style),
            );
            if let Some(package) = progress.latest_build_package.as_deref() {
                section = section.push(
                    text(i18n.sprintf("最近开始编译 %s", &[package.into()]))
                        .size(12)
                        .wrapping(text::Wrapping::WordOrGlyph)
                        .style(settings_muted_text_style),
                );
            }
        }
        if let Some(download) = state.install_progress.as_ref().and_then(|progress| progress.download.as_ref()) {
            let mib = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
            let rate = format!("{:.1} KiB/s", download.bytes_per_second as f64 / 1024.0);
            let amount = if let Some(total) = download.total.filter(|total| *total > 0) {
                let fraction = (download.downloaded as f64 / total as f64).clamp(0.0, 1.0);
                section = section.push(container(iced::widget::progress_bar(0.0..=1.0, fraction as f32))
                    .height(Length::Fixed(8.0)));
                format!("{:.0}% · {:.1} / {:.1} MiB", fraction * 100.0, mib(download.downloaded), mib(total))
            } else {
                format!("{:.1} MiB", mib(download.downloaded))
            };
            section = section.push(text(format!("{} · {amount} · {rate}", tr("下载中")))
                .size(12).style(settings_muted_text_style));
        }
    }
    if let Some(report) = state.install_reports.get(agent) {
        let mut transcript = report.steps.join("\n\n");
        if !transcript.is_empty() {
            transcript.push_str("\n\n");
        }
        transcript.push_str(&report.message);
        let status = if report.cancelled() {
            "ACP 安装已取消"
        } else if report.succeeded() {
            "安装完成"
        } else {
            "安装失败"
        };
        let copy = if report.succeeded() || report.cancelled() { "复制安装输出" } else { "复制安装错误" };
        let copy_label = if state.copied_install_reports.contains_key(agent) {
            tr("已复制")
        } else {
            tr(copy)
        };
        section = section.push(install_text_block(tr(status), copy_label, transcript, |content| {
            Event::Acp(AcpMessage::CopyInstallReport { agent: agent.into(), content })
        }));
    }
    match instructions {
        Some(Ok(info)) if !managed && !info.commands.is_empty() => {
            let hint = if info.commands.len() > 1 {
                "在网关主机上执行。已有 uv 可跳过第一条，否则安装 uv 后重新打开终端再执行下一条。"
            } else {
                "在网关主机的终端执行，完成后刷新并测试连接。"
            };
            section = section
                .push(text(tr(hint)).size(12).style(settings_muted_text_style))
                .push(text(format!("{} · {}", tr("手动安装命令"), info.shell)).size(13));
            for command in &info.commands {
                section = section.push(install_text_block(
                    tr("官方 CLI 安装"),
                    tr("复制安装命令"),
                    command.clone(),
                    Event::CopyText,
                ));
            }
        }
        Some(Ok(info)) if info.supported => {
            section = section.push(text(tr("该 ACP 由网关准备安装资源并校验，暂无独立手动命令。"))
                .size(12).style(settings_muted_text_style));
        }
        Some(Err(error)) => {
            section = section.push(text(error.as_str()).size(12).style(settings_muted_text_style));
        }
        _ => {}
    }
    section.into()
}

fn version_section(
    i18n: I18n,
    agent: &str,
    info: &AcpVersionInfo,
    checking: bool,
) -> Element<'static, Event> {
    let tr = |label: &'static str| i18n.__(label);
    let (policy, hint) = match info.policy {
        AcpUpgradePolicy::Managed => (
            "识矩受控",
            Some("识矩发布适配版本后，更新网关，再在此安装网关锁定的版本。"),
        ),
        AcpUpgradePolicy::ReviewedNative => (
            "原生安装 · 会话模型版本受控",
            Some("原生模式可按原安装方式升级。会话模型使用识矩审查的版本，升级前请确认兼容性。"),
        ),
        AcpUpgradePolicy::Native => (
            "自行升级",
            Some("在网关主机按原安装方式升级，完成后测试连接。"),
        ),
        AcpUpgradePolicy::Unavailable => ("当前平台暂无识矩安装版本", None),
    };
    let mut section = column![text(tr(policy)).size(13)].spacing(6);
    if let Some(pinned) = &info.pinned {
        let label = if info.policy == AcpUpgradePolicy::ReviewedNative {
            "会话模型审查版本 %s"
        } else if info.pinned_installed == Some(true) {
            "已安装网关锁定版本 %s"
        } else {
            "网关锁定版本 %s"
        };
        section = section.push(text(i18n.sprintf(label, &[pinned.version.as_str().into()])).size(13));
        if let Some(revision) = &pinned.revision {
            section = section.push(text(i18n.sprintf("受控制品 %s", &[revision.as_str().into()]))
                .size(12).wrapping(text::Wrapping::WordOrGlyph).style(settings_muted_text_style));
        }
        if let Some(engine_version) = &pinned.engine_version {
            section = section.push(text(i18n.sprintf("随附引擎版本 %s", &[engine_version.as_str().into()]))
                .size(12).style(settings_muted_text_style));
        }
    } else if info.policy == AcpUpgradePolicy::Managed {
        section = section.push(text(tr("网关未报告锁定版本。")).size(12).style(settings_muted_text_style));
    }
    match &info.upstream {
        Some(AcpUpstreamCheck::Latest { version, newer_than_pinned }) => {
            section = section.push(text(i18n.sprintf("上游最新稳定版 %s", &[version.as_str().into()])).size(13));
            if *newer_than_pinned == Some(true) {
                section = section.push(text(tr("发现上游新版，受控版本等待识矩适配与发布。"))
                    .size(12).style(settings_muted_text_style));
            }
        }
        Some(AcpUpstreamCheck::Failed) => {
            section = section.push(text(tr("未能获取上游稳定版，请稍后重试。"))
                .size(12).style(settings_muted_text_style));
        }
        None => {}
    }
    if let Some(hint) = hint {
        section = section.push(text(tr(hint)).size(12).style(settings_muted_text_style));
    }
    if let Some(url) = &info.upstream_url {
        section = section.push(row![
            button(text(tr(if checking { "正在检查上游版本…" } else { "检查上游版本" })).size(12))
                .padding([5, 10])
                .style(rounded_action_btn_style)
                .on_press_maybe((!checking).then(|| acp_message(AcpMessage::CheckUpstream(agent.to_owned())))),
            button(text(tr("查看上游发布")).size(12))
                .padding([5, 10])
                .style(rounded_action_btn_style)
                .on_press(Event::OpenUrlExternal(url.clone())),
        ].spacing(8).wrap());
    } else {
        section = section.push(text(tr("此组件暂无可查询的上游版本来源。"))
            .size(12).style(settings_muted_text_style));
    }
    settings_panel(section).into()
}

pub(crate) fn install_text_block<'a>(
    label: impl Into<String>,
    copy_label: &'static str,
    content: String,
    copy_event: impl FnOnce(String) -> Event,
) -> Element<'a, Event> {
    let output = scrollable(
        container(text(content.clone()).size(12).width(Length::Fill))
            .padding([0, 7])
            .width(Length::Fill),
    )
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(4).scroller_width(4),
    ))
    .height(Length::Shrink)
    .width(Length::Fill);
    settings_panel(column![
        row![
            text(label.into()).size(13).width(Length::Fill),
            button(text(copy_label).size(12))
                .padding([5, 10])
                .style(rounded_action_btn_style)
                .on_press(copy_event(content)),
        ].spacing(8).align_y(Alignment::Center),
        container(output).max_height(220).width(Length::Fill),
    ].spacing(8)).into()
}

fn form_field<'a>(
    label: &'static str,
    control: impl Into<Element<'a, Event>>,
) -> Element<'a, Event> {
    column![settings_field_label(label), control.into()].spacing(6).width(Length::Fill).into()
}

fn acp_message(message: AcpMessage) -> Event {
    Event::Acp(message)
}

pub fn new_agent_form(input: Input<'_>) -> Element<'_, Event> {
    let state = input.state;
    let locale = input.locale;
    let tr = |label: &'static str| I18n::new(locale).__(label);
    let mut name = settings_text_input(tr("名称"), &state.new_agent_name_input);
    if state.editing_agent.is_none() && !state.adding_agent {
        name = name.on_input(|v| acp_message(AcpMessage::NewAgentNameChanged(v)));
    }
    let command = settings_text_input(tr("启动命令"), &state.new_agent_command_input)
        .on_input(|v| acp_message(AcpMessage::NewAgentCommandChanged(v)));
    let can_restore = !state.adding_agent
        && state.editing_agent.as_ref().is_some_and(|agent| state.defaults.contains_key(agent));
    let mut arguments = column![settings_group_heading_with_help(input.help,
        I18n::new(locale),
        input.theme,
        tr("参数"),
        tr("每项独立保存，保留空格与逗号。"),
    )]
    .spacing(10);
    for (i, arg) in state.editor_args.iter().enumerate() {
        arguments = arguments.push(
            row![
                settings_text_input(tr("参数"), arg)
                    .on_input(move |v| acp_message(AcpMessage::ArgumentChanged(i, v))),
                button(text(tr("删除")).size(13))
                    .padding([8, 12])
                    .style(rounded_action_btn_style)
                    .on_press(acp_message(AcpMessage::RemoveArgument(i)))
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    arguments = arguments.push(
        row![
            button(text(tr("添加参数")).size(13))
                .padding([8, 12])
                .style(rounded_action_btn_style)
                .on_press(acp_message(AcpMessage::AddArgument)),
            button(text(tr("恢复默认参数")).size(13))
                .padding([8, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(
                    can_restore.then(|| acp_message(AcpMessage::RestoreDefaultArguments))
                ),
        ]
        .spacing(8)
        .wrap(),
    );
    let mut environment = column![settings_group_header(settings_field_label(tr("环境变量")))]
        .spacing(10);
    for (i, (key, value)) in state.editor_env.iter().enumerate() {
        environment = environment.push(
            row![
                settings_text_input(tr("名称"), key)
                    .on_input(move |v| acp_message(AcpMessage::EnvironmentChanged(i, true, v))),
                settings_text_input(tr("值"), value)
                    .secure(true)
                    .on_input(move |v| acp_message(AcpMessage::EnvironmentChanged(i, false, v))),
                button(text(tr("删除")).size(13))
                    .padding([8, 12])
                    .style(rounded_action_btn_style)
                    .on_press(acp_message(AcpMessage::RemoveEnvironment(i)))
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    environment = environment.push(
        row![
            button(text(tr("添加环境变量")).size(13))
                .padding([8, 12])
                .style(rounded_action_btn_style)
                .on_press(acp_message(AcpMessage::AddEnvironment)),
            button(text(tr("恢复默认环境变量")).size(13))
                .padding([8, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(
                    can_restore.then(|| acp_message(AcpMessage::RestoreDefaultEnvironment))
                ),
        ]
        .spacing(8)
        .wrap(),
    );
    let icon = crate::icon_picker::view(
        I18n::new(locale),
        state.editor_icon.as_deref(),
        || desktop_ui_controls::agent_icons::acp(None, &state.new_agent_name_input, 18.0),
        None,
        !state.adding_agent && state.icon_picker,
        (!state.adding_agent).then_some(acp_message(AcpMessage::IconPicker(!state.icon_picker))),
        acp_message(AcpMessage::IconPicker(false)),
        |icon| acp_message(AcpMessage::IconChanged(icon)),
    );
    let mut body = column![].spacing(12);
    if let Some(status) = state.diagnostic_status {
        body = body.push(diagnostic_status(status, input.frame, locale));
    }
    if let Some(error) = save_error(input) {
        body = body.push(settings_error_banner(error));
    }
    body = body
        .push(settings_section_content(
            column![
                form_field(tr("名称（已有名称不可修改）"), name),
                settings_flexible_row(tr("图标"), "", 180.0, icon).padding([6, 0]),
                form_field(tr("启动命令"), command),
            ]
            .spacing(12),
        ))
        .push(settings_section_content(arguments))
        .push(settings_section_content(environment));
    let title = tr(if state.editing_agent.is_some() { "编辑 ACP" } else { "新增 ACP" });
    let header = settings_modal_header(
        column![
            settings_hover_help_label(input.help,
                I18n::new(locale),
                input.theme,
                title,
                text(title).size(20),
                tr("诊断使用当前草稿进行连接测试，不发送消息或自动认证。"),
            )
            .wrap(),
            text(tr("诊断在网关主机执行。")).size(13).style(settings_muted_text_style),
        ]
        .spacing(4),
        settings_close_button(acp_message(AcpMessage::CancelEditor)),
    );
    let testing = state.diagnostic_id.is_some();
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(tr(if testing { "取消诊断" } else { "测试连接 / 重试" })).size(13))
            .padding([8, 12])
            .style(rounded_action_btn_style)
            .on_press(acp_message(if testing {
                AcpMessage::CancelDiagnostic
            } else {
                AcpMessage::StartDiagnostic
            })),
        button(text(tr("取消")).size(13))
            .padding([8, 12])
            .style(rounded_action_btn_style)
            .on_press(acp_message(AcpMessage::CancelEditor)),
        button(text(tr(if state.adding_agent { "保存中..." } else { "保存" })).size(13))
            .padding([8, 14])
            .style(primary_action_btn_style)
            .on_press_maybe(
                (!state.adding_agent && !state.loading && state.saving_agent.is_none())
                    .then(|| acp_message(AcpMessage::AddAgent)),
            ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    settings_modal_layout(header, body, Some(footer.into()))
        .style(|theme| {
            let mut style = settings_modal_card_style(theme);
            if let Some(iced::Background::Color(color)) = &mut style.background {
                color.a = 1.0;
            }
            style
        })
        .width(720)
        .height(580)
        .into()
}

fn save_error(input: Input<'_>) -> Option<String> {
    let state = input.state;
    state.save_error.as_ref().map(|error| {
        state
            .error_translation
            .as_ref()
            .map(|message| {
                message.render(I18n::new(input.locale)).expect("valid ACP error template")
            })
            .unwrap_or_else(|| {
                desktop_i18n::settings_extensions::feedback(I18n::new(input.locale), error)
            })
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct InstallFilterChoice(AcpInstallFilter, &'static str);

impl std::fmt::Display for InstallFilterChoice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.1)
    }
}

fn catalog_filters(input: Input<'_>) -> Element<'_, Event> {
    let i18n = I18n::new(input.locale);
    let choices = [
        InstallFilterChoice(AcpInstallFilter::All, i18n.__("全部")),
        InstallFilterChoice(AcpInstallFilter::Installed, i18n.__("已安装")),
        InstallFilterChoice(AcpInstallFilter::NotInstalled, i18n.__("未安装")),
    ];
    let selected = choices.iter().copied().find(|choice| choice.0 == input.state.install_filter);
    column![
        settings_text_input(i18n.__("搜索名称或标识"), &input.state.catalog_query)
            .on_input(|query| acp_message(AcpMessage::CatalogQueryChanged(query)))
            .width(Length::Fill),
        settings_select(choices, selected, |choice| {
            acp_message(AcpMessage::InstallFilterChanged(choice.0))
        })
        .width(Length::Fill),
    ]
    .spacing(8)
    .into()
}

fn catalog_scroll<'a>(content: impl Into<Element<'a, Event>>) -> Element<'a, Event> {
    scrollable(container(content).padding([0, 7]).width(Length::Fill))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn catalog_sidebar<'a>(
    input: Input<'a>,
    agents: &[String],
    selected: Option<&String>,
    width: f32,
) -> Element<'a, Event> {
    let i18n = I18n::new(input.locale);
    let title = i18n.__("可用 ACP");
    let header = settings_hover_help_label(
        input.help,
        i18n,
        input.theme,
        title,
        text(title).size(15),
        i18n.__("启用后会出现在聊天、任务和设计生成的 ACP 后端选择中。"),
    ).wrap();
    let mut tabs = column![].spacing(2);
    for agent in agents {
        let icon = input.employee_icon
            .filter(|_| agent == acp_agent_registry::EMPLOYEE_ACP_BACKEND)
            .or_else(|| input.state.icons.get(agent).map(String::as_str));
        let label = built_in_agent_display_name(agent)
            .map(|name| i18n.__(name))
            .unwrap_or(agent.as_str());
        tabs = tabs.push(sidebar_action(
            desktop_ui_controls::agent_icons::acp(icon, agent, 18.0),
            label,
            (input.state.installation(agent) == Some(true)).then(|| i18n.__("已安装").to_owned()),
            Some(agent) == selected,
            acp_message(AcpMessage::SelectAgent(agent.clone())),
        ));
    }
    container(column![
        container(column![header, catalog_filters(input)].spacing(10)).padding([0, 7]),
        catalog_scroll(tabs),
    ].spacing(8))
    .padding([10, 8])
    .height(Length::Fill)
    .width(width)
    .style(|theme: &iced::Theme| {
        container::Style::default().background(theme.palette().text.scale_alpha(0.035))
    })
    .into()
}

pub fn view(input: Input<'_>) -> Element<'_, Event> {
    let i18n = I18n::new(input.locale);
    if input.state.show_catalog_loading() {
        let loading = crate::shared::configuration_loading(i18n, input.theme, input.frame);
        return container(loading)
            .center(Length::Fill)
            .padding([0, 7])
            .into();
    }

    let content = responsive(move |size| catalog_view(input, (size.width / 3.0).min(214.0))).into();
    if input.state.new_agent_expanded {
        settings_modal_overlay(
            Some(content),
            acp_message(AcpMessage::CancelEditor),
            container(new_agent_form(input)).padding(12),
        )
    } else {
        content
    }
}

fn catalog_view(input: Input<'_>, sidebar_width: f32) -> Element<'_, Event> {
    let i18n = I18n::new(input.locale);
    let python_chevron = if input.state.python.visible {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let python_btn = button(
        row![
            icon_svg(python_chevron, 12.0).style(icon_btn_svg_style),
            text(i18n.__("Python 环境")).size(SETTINGS_CONTROL_TEXT_SIZE),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .height(SETTINGS_CONTROL_HEIGHT)
    .padding(SETTINGS_CONTROL_PADDING)
    .on_press(acp_message(AcpMessage::Python(PythonMessage::TogglePanel)))
    .style(rounded_action_btn_style);
    let refresh_label = if input.state.loading { "刷新中..." } else { "刷新" };
    let refresh_btn = button(text(i18n.__(refresh_label)).size(SETTINGS_CONTROL_TEXT_SIZE))
        .height(SETTINGS_CONTROL_HEIGHT)
        .padding(SETTINGS_CONTROL_PADDING)
        .on_press_maybe(
            (!input.state.loading && !input.state.adding_agent && input.state.saving_agent.is_none())
                .then_some(Event::Acp(AcpMessage::Refresh)),
        )
        .style(rounded_action_btn_style);
    let add_btn = button(
        text(i18n.__(if input.state.new_agent_expanded { "收起新增" } else { "新增 ACP" }))
            .size(SETTINGS_CONTROL_TEXT_SIZE),
    )
    .height(SETTINGS_CONTROL_HEIGHT)
    .padding(SETTINGS_CONTROL_PADDING)
    .on_press(Event::Acp(AcpMessage::NewAgentPanelToggled))
    .style(rounded_action_btn_style);

    let toolbar = container(
        row![python_btn, refresh_btn, add_btn]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap()
            .align_x(iced::alignment::Horizontal::Right),
    )
    .align_right(Length::Fill);
    let mut catalog_controls = column![toolbar].spacing(8);
    if input.state.python.visible {
        catalog_controls = catalog_controls.push(crate::acp_python::view(input));
    }

    let mut content = column![catalog_controls].spacing(16).width(Length::Fill);

    if let Some(message) = &input.state.status_message {
        content = content.push(settings_success_banner(
            input.state
                .status_translation
                .as_ref()
                .map(|m| {
                    m.render(I18n::new(input.locale)).expect("valid ACP status template")
                })
                .unwrap_or_else(|| message.clone()),
        ));
    }
    if !input.state.new_agent_expanded
        && let Some(error) = save_error(input)
    {
        content = content.push(settings_error_banner(error));
    }

    let agents = filtered_agents(input.state, input.locale);
    let selected = input.state.visible_agent(&agents);
    let sidebar = catalog_sidebar(input, &agents, selected, sidebar_width);
    if let Some(agent) = selected {
        content = content.push(acp_card(input, agent.clone(), &input.state.catalog[agent]));
    } else {
        let message = if input.state.catalog.is_empty() {
            "暂未从网关加载到 ACP 目录，点击刷新后会重新读取。"
        } else if input.state.install_status_loading && input.state.install_filter != AcpInstallFilter::All {
            "检查中…"
        } else {
            "没有匹配的智能体"
        };
        content = content.push(settings_panel(
            text(i18n.__(message)).size(12).style(settings_muted_text_style),
        ));
    }

    let key = selected.and_then(|agent| input.state.catalog.keys().position(|key| key == agent));
    row![
        sidebar,
        iced::widget::rule::vertical(1),
        iced::widget::keyed::Column::with_children([(key, catalog_scroll(content))])
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[derive(Clone, Copy)]
pub struct Input<'a> {
    pub help: crate::help::Renderer,
    pub state: &'a crate::acp_state::AcpSettingsState,
    pub locale: config_ui::DesktopLocale,
    pub theme: &'a iced::Theme,
    pub frame: usize,
    pub employee_icon: Option<&'a str>,
    pub last_copied_code_hash: Option<u64>,
}
