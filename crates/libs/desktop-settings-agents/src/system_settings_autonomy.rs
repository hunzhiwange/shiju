use super::autonomy_help::*;
// 系统执行权限设置界面组件
//
// 本模块提供执行权限（Autonomy Settings）的可视化编辑界面，
// 用于配置代理运行时的权限边界和审批策略。
//
// # 主要功能
//
// - **权限级别设置**：配置代理的自治级别（只读/监督/完全）
// - **安全策略**：配置中风险审批、高风险阻断、重定向策略等
// - **路径与命令控制**：管理允许的命令、禁止的路径、允许的根目录等
// - **审批流程**：配置自动审批工具、始终询问工具
//
// # 配置持久化
//
// 所有配置项会通过 Gateway 保存到共享数据库的 `autonomy` 字段中。

use desktop_ui_controls::system_settings_common::{
    help::settings_help_with_details, tabs::settings_tab_button_with_active_help,
};
use desktop_ui_controls::system_settings_common::{
    settings_checkbox_style, settings_divider, settings_error_banner, settings_field_label,
    settings_group_card, settings_muted_text_style, settings_row_with_flexible_control,
    settings_segment_button_style, settings_tab_row,
};
use desktop_settings_security::SettingsTabDescriptor;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::tag_editor::{TagEditor, settings_tag_suggestions};
use desktop_settings_security::app_init::state::{
    AutonomyListKind, AutonomySettingsState, AutonomySettingsTab,
};
use super::autonomy_message::{Message};
use super::autonomy_inputs::View;
use iced::widget::{button, checkbox, column, row, text};
use iced::{Alignment, Element, Length};
use config_security::{AutonomyLevel, ShellRedirectPolicy};

const CONTROL_WIDTH: f32 = 240.0;

pub const AUTONOMY_TABS: &[SettingsTabDescriptor<AutonomySettingsTab>] = &[
    SettingsTabDescriptor::new(
        AutonomySettingsTab::Permissions,
        "权限与审批",
        &["approval", "执行级别", "审批阈值", "重定向"],
    ),
    SettingsTabDescriptor::new(
        AutonomySettingsTab::ToolsAndPaths,
        "工具与路径",
        &["shell", "命令", "禁止路径", "自动审批", "允许根目录"],
    ),
];

/// 构建表单中切换枚举值的分段按钮。
fn segment_button<'a>(
    label: &'static str,
    is_active: bool,
    message: Message,
) -> iced::widget::Button<'a, Message> {
    button(text(label)).on_press(message).padding([8, 14]).style(
        move |theme: &iced::Theme, status| settings_segment_button_style(theme, status, is_active),
    )
}

fn field_row<'a>(
    label: &'static str,
    description: &'static str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    settings_row_with_flexible_control(label, description, CONTROL_WIDTH, control)
}

fn list_editor<'a>(
    i18n: I18n,
    settings: &'a AutonomySettingsState,
    kind: AutonomyListKind,
    label: Element<'a, Message>,
    hint: Option<&'static str>,
    available_tools: &[String],
) -> Element<'a, Message> {
    let state = &settings.list_editor;
    let values = settings.list(kind);
    let draft = state.draft(kind);
    let placeholder = match kind {
        AutonomyListKind::AllowedCommands => "搜索或输入命令",
        AutonomyListKind::AutoApprove | AutonomyListKind::AlwaysAsk => "搜索工具",
        AutonomyListKind::ForbiddenPaths | AutonomyListKind::AllowedRoots => "输入路径",
        AutonomyListKind::ShellEnvPassthrough => "输入环境变量名",
    };
    let mut editor = TagEditor::new(i18n, values, draft, i18n.__(placeholder));
    editor.add = if kind.is_tool_list() {
        available_tools.iter().find(|tool| tool.as_str() == draft.trim() && !values.iter().any(|value| value == *tool))
            .map(|tool| Message::AutonomySuggestedItemAdded(kind, tool.clone()))
    } else {
        Some(Message::AutonomyListAdd(kind))
    };
    editor.confirm_remove = state.pending_remove_index(kind).map(|index| (
        index,
        Message::AutonomyListRemoveCanceled,
        Message::AutonomyListRemoveConfirmed(kind, index),
    ));

    if kind.has_suggestions() {
        let is_open = state.suggestions_open == Some(kind);
        let (show, hide, empty) = if kind.is_tool_list() {
            ("选择工具", "收起工具", "没有匹配的工具")
        } else {
            ("常用命令", "收起命令", "没有匹配的常用命令")
        };
        editor.suggestions_toggle = Some((
            i18n.__(if is_open { hide } else { show }),
            Message::AutonomyListSuggestionsToggled(kind),
        ));
        if is_open {
            let mut candidates = if kind.is_tool_list() {
                available_tools.to_vec()
            } else {
                config_security::AutonomyConfig::default().allowed_commands
            };
            candidates.sort_unstable();
            candidates.dedup();
            let query = draft.trim().to_ascii_lowercase();
            let options = candidates.into_iter()
                .filter(|candidate| candidate.to_ascii_lowercase().contains(&query))
                .map(|candidate| {
                    let index = values.iter().position(|value| value == &candidate);
                    let message = match index {
                        Some(index) => Message::AutonomyListRemoveRequested(kind, index),
                        None => Message::AutonomySuggestedItemAdded(kind, candidate.clone()),
                    };
                    (candidate, index.is_some(), message)
                });
            editor.suggestions = Some(settings_tag_suggestions(options, i18n.__(empty)));
        }
    }

    let mut field = column![label].spacing(8);
    if let Some(hint) = hint {
        field = field.push(text(hint).size(13).style(settings_muted_text_style));
    }
    field.push(editor.view(
        move |value| Message::AutonomyListDraftChanged(kind, value),
        move |index| Message::AutonomyListRemoveRequested(kind, index),
    )).padding([14, 0]).width(Length::Fill).into()
}

fn bool_row<'a>(
    label: &'static str,
    description: &'static str,
    checked: bool,
    checkbox_label: &'static str,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    field_row(
        label,
        description,
        checkbox(checked).label(checkbox_label).on_toggle(on_toggle).style(settings_checkbox_style),
    )
}

/// 渲染当前自治设置标签及其权限和列表控件。
pub fn view<'a>(app: &View<'a>) -> Element<'a, Message> {
    let s = app.autonomy_settings;
    let i18n = I18n::new(app.desktop_locale);
    let theme = app.app_theme;
    let available_tools = app.available_tools;
    let level_row = || {
        settings_flexible_row_with_help(app.help_text,
            i18n,
            theme,
            i18n.__("级别"),
            i18n.__("决定代理默认可执行的动作范围。"),
            CONTROL_WIDTH,
            row![
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("只读"),
                    s.level == AutonomyLevel::ReadOnly,
                    Message::AutonomyLevelChanged(
                        AutonomyLevel::ReadOnly,
                    ),
                ),
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("监督"),
                    s.level == AutonomyLevel::Supervised,
                    Message::AutonomyLevelChanged(
                        AutonomyLevel::Supervised,
                    ),
                ),
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("完全"),
                    s.level == AutonomyLevel::Full,
                    Message::AutonomyLevelChanged(
                        AutonomyLevel::Full,
                    ),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap(),
        )
    };

    let workspace_only_row = || {
        bool_row(
            desktop_i18n::I18n::new(app.desktop_locale).__("工作区限制"),
            desktop_i18n::I18n::new(app.desktop_locale)
                .__("仅允许在工作区路径内操作，除非显式加入 allowed_roots。"),
            s.workspace_only,
            desktop_i18n::I18n::new(app.desktop_locale).__("仅限工作区"),
            Message::AutonomyWorkspaceOnlyToggled,
        )
    };

    let approve_medium_row = || {
        bool_row(
            desktop_i18n::I18n::new(app.desktop_locale).__("中风险审批"),
            desktop_i18n::I18n::new(app.desktop_locale)
                .__("对中风险动作触发审批，而不是直接执行。"),
            s.require_approval_for_medium_risk,
            desktop_i18n::I18n::new(app.desktop_locale).__("中风险需审批"),
            |v| {
                Message::AutonomyRequireApprovalForMediumRiskToggled(v)
            },
        )
    };

    let block_high_row = || {
        bool_row(
            desktop_i18n::I18n::new(app.desktop_locale).__("高风险阻断"),
            desktop_i18n::I18n::new(app.desktop_locale)
                .__("对高风险命令直接阻断，不进入执行链路。"),
            s.block_high_risk_commands,
            desktop_i18n::I18n::new(app.desktop_locale).__("阻断高风险"),
            |v| {
                Message::AutonomyBlockHighRiskCommandsToggled(v)
            },
        )
    };

    let redirect_row = || {
        settings_flexible_row_with_help(app.help_text,
            i18n,
            theme,
            i18n.__("重定向策略"),
            i18n.__("控制 shell 命令中的输出重定向如何处理。"),
            CONTROL_WIDTH,
            row![
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("阻断"),
                    s.shell_redirect_policy == ShellRedirectPolicy::Block,
                    Message::AutonomyShellRedirectPolicyChanged(
                            ShellRedirectPolicy::Block,
                        ),
                ),
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("移除"),
                    s.shell_redirect_policy == ShellRedirectPolicy::Strip,
                    Message::AutonomyShellRedirectPolicyChanged(
                            ShellRedirectPolicy::Strip,
                        ),
                ),
                segment_button(
                    desktop_i18n::I18n::new(app.desktop_locale).__("直接执行"),
                    s.shell_redirect_policy == ShellRedirectPolicy::Allow,
                    Message::AutonomyShellRedirectPolicyChanged(
                            ShellRedirectPolicy::Allow,
                        ),
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .wrap(),
        )
    };

    let list_help = |label, help| {
        let label = i18n.__(label);
        settings_hover_help_label(app.help_text, i18n, theme, label, settings_field_label(label), i18n.__(help))
            .wrap()
            .into()
    };
    let tool_picker_help = "搜索并勾选现有工具。";

    let allowed_commands_row = || list_editor(
        i18n, s, AutonomyListKind::AllowedCommands,
        list_help("允许命令", "Shell 白名单，每次添加一个命令。"), None, available_tools,
    );
    let forbidden_paths_row = || list_editor(
        i18n, s, AutonomyListKind::ForbiddenPaths,
        settings_field_label(i18n.__("禁止路径")).into(),
        Some(i18n.__("限制代理访问这些路径，即使在工作区外也保持拒绝。")),
        available_tools,
    );
    let shell_env_row = || list_editor(
        i18n, s, AutonomyListKind::ShellEnvPassthrough,
        list_help("环境变量透传", "允许透传到 shell 的环境变量名，每次添加一个。"),
        None, available_tools,
    );
    let auto_approve_row = || list_editor(
        i18n, s, AutonomyListKind::AutoApprove,
        list_help("自动审批", tool_picker_help),
        Some(i18n.__("这些工具无需额外审批即可执行。")), available_tools,
    );
    let always_ask_row = || list_editor(
        i18n, s, AutonomyListKind::AlwaysAsk,
        list_help("始终询问", tool_picker_help),
        Some(i18n.__("这些工具始终要求确认。")), available_tools,
    );
    let roots_row = || list_editor(
        i18n, s, AutonomyListKind::AllowedRoots,
        list_help("允许根目录", "额外允许访问的目录，每次添加一个。"),
        None, available_tools,
    );

    let tabs = settings_tab_row(AUTONOMY_TABS.iter().map(|descriptor| {
        let label = i18n.__(descriptor.label);
        settings_tab_button_with_active_help(
            label,
            s.active_tab == descriptor.tab,
            Message::AutonomyTabSelected(descriptor.tab),
            || {
                let description = match descriptor.tab {
                    AutonomySettingsTab::Permissions => "核心执行级别、审批阈值与重定向策略。",
                    AutonomySettingsTab::ToolsAndPaths => "为 shell 命令、路径访问和自动审批设置边界。",
                };
                let summary = desktop_ui_controls::selectable_text::markdown_selection::selectable_titled_text(
                    label,
                    i18n.__(description),
                    Some(theme.palette().text),
                    i18n,
                );
                settings_help_with_details(summary, i18n, Message::AutonomyHelpOpen)
            },
        )
        .into()
    }))
    .wrap();

    let panel: Element<'_, Message> = match s.active_tab {
        AutonomySettingsTab::Permissions =>
            settings_group_card(
                column![
                    level_row(),
                    settings_divider(),
                    workspace_only_row(),
                    settings_divider(),
                    approve_medium_row(),
                    settings_divider(),
                    block_high_row(),
                    settings_divider(),
                    redirect_row(),
                ]
                .spacing(0),
            )
            .into(),
        AutonomySettingsTab::ToolsAndPaths =>
            settings_group_card(
                column![
                    allowed_commands_row(),
                    settings_divider(),
                    forbidden_paths_row(),
                    settings_divider(),
                    shell_env_row(),
                    settings_divider(),
                    auto_approve_row(),
                    settings_divider(),
                    always_ask_row(),
                    settings_divider(),
                    roots_row(),
                ]
                .spacing(0),
            )
            .into(),
    };

    let mut col = column![tabs]
    .spacing(16)
    .width(Length::Fill);

    if let Some(error) = s.save_error.as_deref() {
        col = col.push(settings_error_banner(
            s.save_error_translation
                .as_ref()
                .map(|message| {
                    message
                        .render(desktop_i18n::I18n::new(app.desktop_locale))
                        .expect("valid autonomy error template")
                })
                .unwrap_or_else(|| i18n.__(error).to_string()),
        ));
    }

    col.push(panel).into()
}

pub fn view_overlays<'a, M: Clone + 'static>(app: &View<'_>, dialog: Element<'a, M>, map: fn(Message) -> M) -> Element<'a, M> {
    let s = app.autonomy_settings;
    if !s.show_help_modal {
        return dialog;
    }

    let help_text = r#"执行权限说明

一、作用
- autonomy 控制代理执行权限边界与审批策略。
- 该配置影响 shell、路径访问与审批流程。

二、字段说明（常用）
1) level
- read_only | supervised | full。

2) workspace_only
- true 时仅允许工作区路径（除 allowed_roots）。

3) allowed_commands / forbidden_paths
- shell 命令白名单与路径黑名单。

4) require_approval_for_medium_risk / block_high_risk_commands
- 中风险需要审批；高风险命令可直接阻断。

- 默认 false；开启后把 Shell 引号内的换行符视为注入并阻断。

5) shell_redirect_policy
- block、strip 或 allow（默认，原样直接执行）。

三、示例
{
  "autonomy": {
    "level": "full",
    "workspace_only": false,
    "allowed_commands": [
      "git",
      "npm",
      "cargo",
      "ls",
      "cat",
      "grep",
      "find",
      "echo",
      "pwd",
      "wc",
      "head",
      "tail",
      "date"
    ],
    "forbidden_paths": [
      "/etc",
      "/root",
      "/home",
      "/usr",
      "/bin",
      "/sbin",
      "/lib",
      "/opt",
      "/boot",
      "/dev",
      "/proc",
      "/sys",
      "/var",
      "/tmp",
      "~/.ssh",
      "~/.gnupg",
      "~/.aws",
      "~/.config"
    ],
    "require_approval_for_medium_risk": false,
    "block_high_risk_commands": false,
    "shell_redirect_policy": "allow",
    "shell_env_passthrough": [],
    "auto_approve": [
      "file_read",
      "memory_recall"
    ],
    "always_ask": [],
    "allowed_roots": []
  }
}
"#;

    super::autonomy_help::with_settings_help_modal(
        app,
        dialog,
        desktop_i18n::I18n::new(app.desktop_locale).__("执行权限帮助"),
        desktop_i18n::I18n::new(app.desktop_locale).__(help_text),
        Message::AutonomyHelpClose, map,
    )
}

#[cfg(test)]
#[path="system_settings_autonomy_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "host_split_3_tests.rs"]
mod host_split_3_tests;
