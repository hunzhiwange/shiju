use crate::{
    form_field,
    management_form::{Draft, FormMessage as M, FormTab},
    toolbar_button,
};
use desktop_settings_apps::system_settings_apps::list::brand_icon;
use desktop_ui_controls::system_settings_common::*;
use iced::{
    Alignment, Element, Length,
    widget::{Space, button, checkbox, column, container, row, text},
};
use vw_api_app_identity::AppId;
use vw_api_mcp_management::{McpConfigValue, McpFailureCode};

pub fn connection_form_panel(i18n: desktop_i18n::I18n, draft: &Draft) -> Element<'_, M> {
    let editable = !draft.saving && draft.retry.is_empty() && draft.deliveries.is_empty();
    let mut body = column![].spacing(14).width(Length::Fill);
    if let Some(error) = &draft.error {
        body = body
            .push(settings_error_banner(desktop_i18n::settings_extensions::feedback(i18n, error)));
    }
    body = if draft.sync_only {
        body.push(text(draft.id.as_str()).size(16)).push(sync_panel(i18n, draft, editable))
    } else {
        body.push(match draft.tab {
            FormTab::Basic => basic_panel(i18n, draft, editable),
            FormTab::Values => values_panel(i18n, draft, editable),
            FormTab::Import => import_panel(i18n, draft, editable),
            FormTab::Sync => sync_panel(i18n, draft, editable),
        })
    };

    let title = if draft.sync_only {
        "同步到第三方"
    } else if draft.editing() {
        "编辑 MCP"
    } else {
        "添加 MCP"
    };
    let close: Element<'_, M> = if draft.saving {
        Space::new().width(32).into()
    } else {
        settings_close_button(M::Close).into()
    };
    let heading = settings_modal_header(text(i18n.__(title)).size(SETTINGS_PAGE_TITLE_SIZE), close);
    let mut header = column![heading].spacing(12);
    if !draft.sync_only {
        let values_label = if draft.transport == "stdio" { "环境变量" } else { "请求头" };
        let tabs = [
            (FormTab::Basic, "基础"),
            (FormTab::Values, values_label),
            (FormTab::Import, "粘贴配置"),
            (FormTab::Sync, "同步"),
        ];
        header = header.push(
            settings_tab_row(
                tabs.into_iter().filter(|(tab, _)| !draft.json || *tab != FormTab::Values).map(
                    |(tab, label)| {
                        settings_tab_button(
                            i18n.__(label),
                            draft.tab == tab,
                            Some(M::TabSelected(tab)),
                        )
                        .into()
                    },
                ),
            )
            .wrap(),
        );
    }
    let action = if draft.saving {
        if draft.sync_only { "同步中…" } else { "保存中…" }
    } else if draft.sync_only {
        "同步到第三方"
    } else if draft.editing() {
        "保存"
    } else {
        "添加 MCP"
    };
    let footer = row![
        Space::new().width(Length::Fill),
        toolbar_button(
            i18n.__(if draft.sync_only { "关闭" } else { "取消" }),
            (!draft.saving).then_some(M::Close)
        ),
        button(text(i18n.__(action)).size(13))
            .padding([8, 16])
            .style(primary_action_btn_style)
            .on_press_maybe(
                (editable
                    && (!draft.sync_only || draft.targets.iter().any(|(_, selected)| *selected)))
                .then_some(M::Save)
            ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    settings_modal_layout(header, body, Some(footer.into()))
        .width(if draft.sync_only { 590 } else { 720 })
        .height(if draft.sync_only { 540 } else { 620 })
        .into()
}

fn basic_panel<'a>(i18n: desktop_i18n::I18n, draft: &'a Draft, editable: bool) -> Element<'a, M> {
    let input = |label, field, value: &str| {
        form_field(
            label,
            settings_text_input("", value)
                .on_input_maybe(editable.then_some(move |value| M::Field(field, value))),
        )
    };
    let identity = row![
        form_field(
            i18n.__("服务器名称"),
            settings_text_input(i18n.__("例如 context7"), &draft.id)
                .on_input_maybe((editable && !draft.editing()).then_some(|id| M::Field("id", id))),
        ),
        input(i18n.__("超时（秒）"), "timeout", &draft.global.timeout),
    ]
    .spacing(12)
    .align_y(Alignment::Start);
    let options = row![
        checkbox(draft.global.enabled)
            .label(i18n.__("启用"))
            .style(settings_checkbox_style)
            .on_toggle_maybe(editable.then_some(M::GlobalEnabled)),
        checkbox(draft.global.required)
            .label(i18n.__("必需"))
            .style(settings_checkbox_style)
            .on_toggle_maybe(editable.then_some(M::GlobalRequired)),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .wrap();
    let mode = row![
        settings_field_label(i18n.__("连接配置")),
        Space::new().width(Length::Fill),
        segment(i18n.__("表单"), !draft.json, (editable && draft.json).then_some(M::Json(false))),
        segment("JSON", draft.json, (editable && !draft.json).then_some(M::Json(true))),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut body = column![identity, options, mode].spacing(14).width(Length::Fill);
    if draft.json {
        let editor = settings_text_editor(&draft.editor).height(300);
        let editor = if editable { editor.on_action(M::Editor) } else { editor };
        return body.push(desktop_ui_controls::selectable_text::with_config_editor_menu(
            i18n, &draft.editor, editor,
        )).into();
    }

    let transports =
        [("stdio", i18n.__("本地命令（stdio）")), ("streamable_http", "HTTP"), ("sse", "SSE")];
    let selected = transports.iter().position(|(kind, _)| *kind == draft.transport);
    let transport = settings_select(0..transports.len(), selected, move |index| {
        M::Field("transport", transports[index].0.into())
    })
    .format_labels(move |index| transports[*index].1.to_owned())
    .width(Length::Fill)
    .disabled(!editable);
    let stdio = draft.transport == "stdio";
    body = body.push(
        row![
            form_field(i18n.__("连接方式"), transport),
            if stdio {
                input(i18n.__("命令"), "command", &draft.command)
            } else {
                input("URL", "url", &draft.url)
            },
        ]
        .spacing(12)
        .align_y(Alignment::Start),
    );
    if stdio {
        let args: Vec<String> = serde_json::from_str(&draft.args).unwrap_or_default();
        let mut arguments = column![settings_field_label(i18n.__("参数"))].spacing(6);
        for (index, arg) in args.iter().enumerate() {
            arguments = arguments.push(
                row![
                    settings_text_input(i18n.__("独立参数（保留空格）"), arg)
                        .width(Length::Fill)
                        .on_input_maybe(editable.then_some(move |value| M::ArgSet(index, value))),
                    toolbar_button("×", editable.then_some(M::ArgRemove(index))),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        body = body.push(
            arguments.push(toolbar_button(i18n.__("+ 添加参数"), editable.then_some(M::ArgAdd))),
        );
    }
    body.into()
}

fn values_panel<'a>(i18n: desktop_i18n::I18n, draft: &'a Draft, editable: bool) -> Element<'a, M> {
    let stdio = draft.transport == "stdio";
    let values: std::collections::BTreeMap<String, McpConfigValue> =
        serde_json::from_str(&draft.values).unwrap_or_default();
    let mut body = column![].spacing(8).width(Length::Fill);
    for (name, field) in values {
        let key = name.clone();
        let value_key = name.clone();
        let value = match field {
            McpConfigValue::Literal { value } => value,
            McpConfigValue::Credential { .. } => String::new(),
        };
        body = body.push(
            row![
                settings_text_input(i18n.__("字段名"), &name)
                    .width(Length::FillPortion(1))
                    .on_input_maybe(
                        editable.then_some(move |value| M::ValueName(key.clone(), value))
                    ),
                settings_text_input(i18n.__("值"), &value)
                    .width(Length::FillPortion(2))
                    .on_input_maybe(
                        editable.then_some(move |value| M::ValueText(value_key.clone(), value))
                    ),
                toolbar_button("×", editable.then_some(M::ValueRemove(name))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    body.push(toolbar_button(
        i18n.__(if stdio { "+ 添加环境变量" } else { "+ 添加请求头" }),
        editable.then_some(M::ValueAdd),
    ))
    .into()
}

fn import_panel<'a>(i18n: desktop_i18n::I18n, draft: &'a Draft, editable: bool) -> Element<'a, M> {
    let mut body = column![].spacing(14).width(Length::Fill);
    if !draft.presets.is_empty() {
        let presets = row(draft.presets.iter().enumerate().map(|(index, preset)| {
            button(text(preset.name.as_str()).size(13))
                .padding([6, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe(editable.then_some(M::Preset(index)))
                .into()
        }))
        .spacing(7)
        .wrap();
        body = body.push(form_field(i18n.__("从模板开始"), presets));
    }
    let paste = settings_text_editor(&draft.paste)
        .placeholder(i18n.__("粘贴 JSON、Codex TOML 或 OpenCode 配置"))
        .height(78);
    body = body.push(
        column![
            desktop_ui_controls::selectable_text::with_config_editor_menu(
                i18n, &draft.paste, if editable { paste.on_action(M::PasteEditor) } else { paste },
            ),
            toolbar_button(
                i18n.__("解析配置"),
                (editable && !draft.paste.text().trim().is_empty()).then_some(M::ParsePaste)
            ),
        ]
        .spacing(6),
    );
    for (index, candidate) in draft.candidates.iter().enumerate() {
        body = body.push(
            row![
                text(candidate.id.as_str())
                    .width(Length::Fill)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                toolbar_button(
                    i18n.__("填入草稿"),
                    (editable && candidate.connection.is_ok()).then_some(M::ChoosePaste(index))
                ),
                toolbar_button(i18n.__("跳过"), editable.then_some(M::SkipPaste(index))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    body.into()
}

fn sync_panel<'a>(i18n: desktop_i18n::I18n, draft: &'a Draft, editable: bool) -> Element<'a, M> {
    let mut body = column![sync_targets(i18n, draft, editable)].spacing(14).width(Length::Fill);
    if !draft.retry.is_empty() {
        body =
            body.push(toolbar_button(i18n.__("重试失败目标"), (!draft.saving).then_some(M::Retry)));
    }
    body.into()
}

fn sync_targets<'a>(i18n: desktop_i18n::I18n, draft: &'a Draft, editable: bool) -> Element<'a, M> {
    let mut body = column![settings_group_header(settings_field_label(i18n.__("同步到")))]
        .spacing(10)
        .width(Length::Fill);
    if draft.targets.is_empty() {
        let hint = if draft.loading {
            "正在读取可同步的应用…"
        } else {
            "未发现可同步的应用"
        };
        return body.push(text(i18n.__(hint)).size(12).style(settings_muted_text_style)).into();
    }
    let mut choices = column![].spacing(10);
    for pair in draft.targets.chunks(2) {
        let mut line = row![].spacing(12);
        for (info, selected) in pair {
            let app = info.app_id;
            let Some(label) = app_label(app) else {
                continue;
            };
            let supported = draft.target_supported(info);
            let choice = checkbox(*selected)
                .label(label)
                .text_size(13)
                .style(settings_checkbox_style)
                .on_toggle_maybe(
                    (editable && (supported || *selected))
                        .then_some(move |value| M::Target(app, value)),
                );
            let mut item =
                column![row![brand_icon(app, 17.0), choice].spacing(8).align_y(Alignment::Center)]
                    .spacing(4)
                    .width(Length::FillPortion(1));
            let status = match draft.deliveries.iter().find(|delivery| delivery.app_id == app) {
                Some(delivery) => Some(match delivery.failure {
                    None => "已应用",
                    Some(McpFailureCode::Conflict) => "应用中已有同名 MCP 配置",
                    Some(McpFailureCode::TargetUnavailable) => "目标不可用",
                    Some(_) => "同步失败",
                }),
                None if !supported => Some("当前传输不可用"),
                None => None,
            };
            if let Some(status) = status {
                item = item.push(text(i18n.__(status)).size(12).style(settings_muted_text_style));
            }
            line = line.push(item);
        }
        if pair.len() == 1 {
            line = line.push(Space::new().width(Length::FillPortion(1)));
        }
        choices = choices.push(line);
    }
    body = body.push(settings_group_card(container(choices).padding([12, 0])));
    body.into()
}

fn segment(
    label: &'static str,
    active: bool,
    message: Option<M>,
) -> iced::widget::Button<'static, M> {
    button(text(label).size(13))
        .padding([7, 12])
        .style(move |theme, status| settings_segment_button_style(theme, status, active))
        .on_press_maybe(message)
}

fn app_label(app: AppId) -> Option<&'static str> {
    Some(match app {
        AppId::Claude => "Claude Code",
        AppId::Codex => "Codex",
        AppId::Gemini => "Gemini CLI",
        AppId::GrokBuild => "Grok Build",
        AppId::OpenCode => "OpenCode",
        AppId::Hermes => "Hermes",
        AppId::Pi => "Pi",
        AppId::Mcode => "MiniMax Code",
        AppId::Kimi => "Kimi Code",
        AppId::Dsh => "DeepSeek Harness",
        AppId::Agy => "Antigravity",
        AppId::Omp => "Oh My Pi",
        AppId::ClaudeDesktop => "Claude Desktop",
        AppId::OpenClaw => "OpenClaw",
        _ => return None,
    })
}
