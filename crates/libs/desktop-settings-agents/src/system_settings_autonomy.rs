use super::autonomy_help::*;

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
        "执行权限",
        &["权限与审批", "工具与路径", "autonomy", "agent run", "自治", "approval", "执行级别",
          "审批阈值", "自动审批", "始终询问", "工作区", "禁止路径", "允许根目录", "工具审批"],
    ),
];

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
    editor.error = state.error(kind).map(|error| i18n.__(error));
    editor.add = Some(Message::AutonomyListAdd(kind));
    editor.confirm_remove = state.pending_remove_index(kind).map(|index| (
        index,
        Message::AutonomyListRemoveCanceled,
        Message::AutonomyListRemoveConfirmed(kind, index),
    ));

    if kind.has_suggestions() {
        let is_open = state.suggestions_open == Some(kind);
        let (show, hide, empty) = ("常用命令", "收起命令", "没有匹配的常用命令");
        editor.suggestions_toggle = Some((
            i18n.__(if is_open { hide } else { show }),
            Message::AutonomyListSuggestionsToggled(kind),
        ));
        if is_open {
            let mut candidates = config_security::AutonomyConfig::default().allowed_commands;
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

pub fn view<'a>(app: &View<'a>) -> Element<'a, Message> {
    let tabs = settings_tab_row(tab_buttons(app, true)).wrap();
    column![tabs].extend(content(app)).spacing(16).width(Length::Fill).into()
}

pub fn tab_buttons<'a>(app: &View<'a>, active: bool) -> Vec<Element<'a, Message>> {
    let s = app.autonomy_settings;
    let i18n = I18n::new(app.desktop_locale);
    let theme = app.app_theme;
    AUTONOMY_TABS.iter().map(|descriptor| {
        let label = i18n.__(descriptor.label);
        settings_tab_button_with_active_help(
            label,
            active && s.active_tab == descriptor.tab,
            Message::AutonomyTabSelected(descriptor.tab),
            || {
                let description = "配置执行级别、风险审批、工作区访问和工具审批。";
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
    }).collect()
}

fn list_help<'a>(app: &View<'_>, label: &'static str, help: &'static str) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let label = i18n.__(label);
    settings_hover_help_label(
        app.help_text, i18n, app.app_theme, label, settings_field_label(label), i18n.__(help),
    ).wrap().into()
}

pub fn command_settings<'a>(app: &View<'a>) -> Element<'a, Message> {
    let s = app.autonomy_settings;
    let i18n = I18n::new(app.desktop_locale);
    let theme = app.app_theme;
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

    let allowed_commands_row = || list_editor(
        i18n, s, AutonomyListKind::AllowedCommands,
        list_help(app, "允许命令", "Shell 白名单，每次添加一个命令。"), None,
    );
    let shell_env_row = || list_editor(
        i18n, s, AutonomyListKind::ShellEnvPassthrough,
        list_help(app, "环境变量透传", "允许透传到 shell 的环境变量名，每次添加一个。"),
        None,
    );
    settings_group_card(column![
        allowed_commands_row(),
        settings_divider(),
        redirect_row(),
        settings_divider(),
        shell_env_row(),
    ]).into()
}

fn tool_approvals<'a>(
    i18n: I18n,
    settings: &'a AutonomySettingsState,
    available_tools: &'a [String],
) -> Element<'a, Message> {
    use desktop_settings_security::app_init::state::ToolApproval;
    use desktop_ui_controls::system_settings_common::{settings_select, settings_text_input};
    use iced::widget::{container, scrollable};
    use iced::widget::scrollable::{Direction, Scrollbar};

    #[derive(Clone, Copy, PartialEq)]
    struct Choice(ToolApproval, &'static str);

    impl std::fmt::Display for Choice {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.1)
        }
    }

    let choices = [
        Choice(ToolApproval::Default, i18n.__("默认策略")),
        Choice(ToolApproval::AutoApprove, i18n.__("自动审批")),
        Choice(ToolApproval::AlwaysAsk, i18n.__("始终询问")),
    ];
    let query = settings.tool_query.trim().to_lowercase();
    let mut tools: Vec<_> = available_tools.iter()
        .chain(&settings.auto_approve)
        .chain(&settings.always_ask)
        .filter(|tool| tool.to_lowercase().contains(&query))
        .collect();
    tools.sort_unstable();
    tools.dedup();

    let mut list = column![].spacing(8);
    if tools.is_empty() {
        list = list.push(text(i18n.__("没有匹配的工具")).size(13).style(settings_muted_text_style));
    }
    for tool in tools {
        let current = settings.tool_approval(tool);
        let selected = choices.into_iter().find(|choice| choice.0 == current);
        let picker = settings_select(choices, selected, move |choice| {
            Message::AutonomyToolApprovalChanged(tool.clone(), choice.0)
        })
        .width(164);
        list = list.push(row![text(tool.as_str()).size(14).width(Length::Fill), picker]
            .spacing(8).align_y(Alignment::Center));
    }
    column![
        text(i18n.__("监督模式下，始终询问优先于自动审批。")).size(13).style(settings_muted_text_style),
        settings_text_input(i18n.__("搜索工具"), &settings.tool_query)
            .on_input(Message::AutonomyToolQueryChanged),
        container(
            scrollable(container(list).padding([0, 7]).width(Length::Fill))
                .height(Length::Shrink)
                .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
        ).max_height(260).width(Length::Fill),
    ].spacing(10).into()
}

pub fn content<'a>(app: &View<'a>) -> Vec<Element<'a, Message>> {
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

    let forbidden_paths_row = || list_editor(
        i18n, s, AutonomyListKind::ForbiddenPaths,
        settings_field_label(i18n.__("禁止路径")).into(),
        Some(i18n.__("限制代理访问这些路径，即使在工作区外也保持拒绝。")),
    );
    let roots_row = || list_editor(
        i18n, s, AutonomyListKind::AllowedRoots,
        list_help(app, "允许根目录", "额外允许访问的目录，每次添加一个。"),
        None,
    );

    let heading = |title: &'static str| desktop_ui_controls::system_settings_common::settings_group_heading(i18n.__(title), "");
    let panel: Element<'a, Message> = column![
        settings_group_card(level_row()),
        heading("风险审批"),
        settings_group_card(column![approve_medium_row(), settings_divider(), block_high_row()]),
        heading("工作区访问"),
        settings_group_card(column![
            workspace_only_row(),
            settings_divider(),
            roots_row(),
            settings_divider(),
            forbidden_paths_row(),
        ]),
        heading("工具审批"),
        settings_group_card(tool_approvals(i18n, s, available_tools)),
    ]
    .spacing(12)
    .width(Length::Fill)
    .into();

    let mut rows = Vec::with_capacity(2);

    if let Some(error) = s.save_error.as_deref() {
        rows.push(settings_error_banner(i18n.__(error)));
    }

    rows.push(panel);
    rows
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
      "file_read"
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
