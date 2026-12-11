use super::*;
use app_lifecycle::manual_commands::native_cli_documentation;
use iced::widget::{Column, column};

pub(super) fn installation_labels(
    i18n: I18n,
    status: &NativeCliStatus,
    inst: &AppInstallation,
) -> String {
    let mut labels = vec![
        inst.version.as_deref().unwrap_or(i18n.__("版本待确认")),
        source_label(i18n, inst.source),
    ];
    if status.managed_installation.as_ref() == Some(&inst.id) {
        labels.push(i18n.__("识矩安装"));
    } else if status.entry.id != AppId::ShiJu {
        labels.push(i18n.__("外部安装，只读"));
    }
    labels.push(if inst.runtime_status == AppInstallationRuntimeStatus::Runnable {
        i18n.__("可运行")
    } else {
        i18n.__("需要检查")
    });
    if inst.is_path_default {
        labels.push(i18n.__("PATH 默认"));
    }
    if status.workbench_installation.as_ref() == Some(&inst.id) {
        labels.push(i18n.__("工作台使用"));
    }
    labels.join(" · ")
}

fn installations(i18n: I18n, status: &NativeCliStatus) -> Column<'_, Message> {
    let platform = match &status.environment {
        AppInstallationEnvironment::Macos => "macOS".to_owned(),
        AppInstallationEnvironment::Linux => "Linux".to_owned(),
        AppInstallationEnvironment::Windows => "Windows".to_owned(),
        AppInstallationEnvironment::Wsl { distribution } => format!("WSL · {distribution}"),
    };
    let mut content =
        column![text(format!("{} · {platform} · {HOST_ID}", status.entry.name)).size(16),]
            .spacing(8);
    if let Some(command) = &status.entry.cli_command {
        content = content.push(text(command).size(13).wrapping(Wrapping::WordOrGlyph));
    }
    content = content.push(settings_field_label(i18n.__("安装详情")));
    if status.installations.is_empty() {
        content = content.push(text(i18n.__("未安装")));
    }
    for inst in &status.installations {
        let mut details = column![
            text(installation_labels(i18n, status, inst)).size(13),
            text(&inst.path).size(13).wrapping(Wrapping::WordOrGlyph),
        ]
        .spacing(4);
        if let Some(path) = inst.real_path.as_deref().filter(|path| *path != inst.path.as_str()) {
            details = details.push(
                text(path)
                    .size(12)
                    .wrapping(Wrapping::WordOrGlyph)
                    .style(settings_muted_text_style),
            );
        }
        content = content
            .push(container(details).padding(9).width(Length::Fill).style(settings_panel_style));
    }
    let reason = if status.entry.id == AppId::ShiJu {
        Some(i18n.__("员工使用网关主机上的 ShiJu CLI。请通过官方更新器或原安装渠道升级。"))
    } else if status.version_mode == Mode::Unavailable {
        Some(i18n.__("当前网关平台没有可用的 CLI 发行版。"))
    } else if !status.can_install && !status.can_update {
        Some(i18n.__("只读。网关未授予操作权限，或当前安装不满足自动变更条件。"))
    } else if status.version_mode == Mode::InPlace {
        Some(i18n.__("版本由官方安装器决定。"))
    } else {
        None
    };
    if let Some(reason) = reason {
        content = content.push(text(reason).size(13).style(settings_muted_text_style));
    }
    content
}

fn manual_guidance(i18n: I18n, status: &NativeCliStatus) -> Column<'_, Message> {
    let mut body = column![
        settings_divider(),
        text(i18n.__("请在网关主机上安装。手工安装的 CLI 请沿用原安装方式升级。")).size(13),
    ]
    .spacing(8);
    for guidance in &status.manual_guidance {
        let Some(command) = &guidance.command else { continue };
        if let Some(id) = &guidance.installation_id {
            let Some(inst) = status.installations.iter().find(|inst| &inst.id == id) else {
                continue;
            };
            body = body.push(
                text(&inst.path)
                    .size(12)
                    .style(settings_muted_text_style)
                    .wrapping(Wrapping::WordOrGlyph),
            );
        }
        body = body.push(text(command).size(13).wrapping(Wrapping::WordOrGlyph)).push(
            button(text(i18n.__("复制命令")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press(Message::CopyCode(command.clone())),
        );
    }
    if let Some(url) = native_cli_documentation(status.entry.id) {
        body = body.push(
            button(text(i18n.__("官方文档与发行版")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press(Message::View(ViewMessage::OpenUrlExternal(url.into()))),
        );
    }
    body
}

fn releases<'a>(i18n: I18n, dialog: &'a Dialog, key: ReadKey) -> Element<'a, Message> {
    match &dialog.releases {
        None => text(i18n.__("正在读取 CLI 版本…")).size(13).into(),
        Some(Err(error)) => settings_error_banner(format!(
            "{} {}",
            i18n.__("无法读取 CLI 版本，请重新检测。"),
            i18n.__(error.label())
        )),
        Some(Ok(list)) if list.is_empty() => {
            text(i18n.__("当前网关平台没有可用的 CLI 发行版。")).size(13).into()
        }
        Some(Ok(list)) if key.product == AppId::ShiJu => {
            text(i18n.sprintf("官方最新版本：%s", &[list[0].clone().into()])).size(13).into()
        }
        Some(Ok(list)) => {
            let mut fields = column![
                settings_field_label(i18n.__("CLI 版本")),
                settings_select(list.iter().cloned(), dialog.version.clone(), move |version| {
                    message(Event::Select(key, version))
                })
                .width(Length::Fill),
            ]
            .spacing(6);
            if dialog.status.as_ref().is_some_and(|s| s.can_update) && dialog.request().is_none() {
                fields = fields.push(
                    text(i18n.__("请选择比当前安装更新的版本。"))
                        .size(13)
                        .style(settings_muted_text_style),
                );
            }
            fields.into()
        }
    }
}

pub(crate) fn overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let state = &app.native_cli;
    let Some(dialog) = &state.dialog else { return base };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = message(Event::Close);
    let header = settings_modal_header(
        settings_page_heading(
            i18n.__("管理原生 CLI"),
            i18n.__("在网关主机上检测、安装和升级 CLI。"),
        ),
        settings_close_button(close.clone()),
    );
    let mut body = column![].spacing(10);
    if dialog.chooser {
        let products: Vec<_> = native_cli_products().collect();
        let selected = products.iter().position(|entry| Some(entry.id) == dialog.product);
        let ids: Vec<_> = products.iter().map(|entry| entry.id).collect();
        body =
            body.push(text(i18n.__("请选择已审核的应用。此选择仅用于本次管理。")).size(13)).push(
                settings_select(0..products.len(), selected, move |index| {
                    message(Event::Choose(ids[index]))
                })
                .format_labels(|index| products[*index].name.clone())
                .placeholder(i18n.__("选择原生 CLI"))
                .width(Length::Fill),
            );
    }
    let mut footer = row![].spacing(8);
    let flow = state.key().and_then(|key| {
        let flow = state.operations.get(&key.product)?;
        let generation = flow.generation;
        let control = move |action| {
            let event = match action {
                Action::LifecycleConfirm => LifecycleMessage::Confirm,
                Action::LifecycleClose => LifecycleMessage::Close,
                Action::LifecycleRefresh => LifecycleMessage::Refresh,
                Action::LifecycleCancel => LifecycleMessage::Cancel,
                _ => return Message::None,
            };
            message(Event::Control(key, generation, event))
        };
        Some((key, flow, control))
    });
    if let Some((key, lifecycle, control)) = flow {
        let loading = dialog.status.is_none() && dialog.error.is_none();
        footer = footer.push(
            button(text(i18n.__("重新检测")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(
                    (!loading && !dialog.previewing).then_some(message(Event::Refresh)),
                ),
        );
        if let Some(error) = dialog.error {
            body = body.push(settings_error_banner(i18n.__(error.label()).to_owned()));
        } else if let Some(status) = &dialog.status {
            body = body.push(installations(i18n, status));
            if needs_releases(status) {
                body = body.push(releases(i18n, dialog, key));
            }
            let manual_only = !status.can_install && !status.can_update;
            if manual_only || dialog.manual {
                body = body.push(manual_guidance(i18n, status));
            }
            if !manual_only {
                footer = footer.push(
                    button(text(i18n.__("手动安装 / 升级")).size(13))
                        .padding([7, 12])
                        .style(rounded_action_btn_style)
                        .on_press(message(Event::Manual)),
                );
            }
            if let Some(request) = dialog.request() {
                let label = match request.action {
                    AppLifecycleAction::Install => i18n.__("安装 CLI"),
                    _ => i18n.__("升级 CLI"),
                };
                footer = footer.push(
                    button(text(label).size(13))
                        .padding([7, 12])
                        .style(primary_action_btn_style)
                        .on_press_maybe(
                            (!lifecycle.active() && !dialog.previewing)
                                .then_some(message(Event::Start(key))),
                        ),
                );
            }
        } else {
            body = body.push(text(i18n.__("正在检查安装状态和版本，请稍候。")).size(13));
        }
        body = body.push(lifecycle_view::progress(i18n, lifecycle, control));
    }
    let card = settings_modal_layout(header, body, flow.map(|_| footer.wrap().into()))
        .width(Length::Fill)
        .max_width(590.0)
        .max_height(620.0);
    let panel = settings_modal_overlay(Some(base), close, card);
    if let Some((_, lifecycle, control)) = flow {
        lifecycle_view::overlay(i18n, lifecycle, HOST_ID, panel, "", control)
    } else {
        panel
    }
}
