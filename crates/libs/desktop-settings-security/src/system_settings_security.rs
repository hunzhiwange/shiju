//! 系统安全设置界面组件
//!
//! 本模块提供安全配置的可视化界面，允许用户通过图形界面配置 VibeWindow 的各项安全参数。
//! 所有配置项都对应共享数据库中的 `security` 字段，并统一通过 Gateway 读写。
//!
//! # 主要功能
//!
//! - **沙箱配置**：启用/禁用沙箱、选择沙箱后端（landlock/firejail/bubblewrap/docker）
//! - **资源限制**：设置进程的最大内存、CPU 时长和子进程数量
//! - **审计日志**：配置审计日志的开启、路径、大小限制和签名
//! - **系统调用异常检测**：监控系统调用行为，检测异常活动
//!
//! # 使用方式
//!
//! 通过 [`view`] 函数创建安全设置界面的 UI 元素，该函数返回一个 Iced 框架的 `Element`。

use desktop_ui_controls::system_settings_common::*;
use crate::security_help::{settings_hover_help_label, settings_group_heading_with_help, settings_flexible_row_with_help, with_settings_help_modal};
use desktop_ui_controls::system_settings_common::{
    help::settings_help_with_details, tabs::settings_tab_button_with_active_help,
};
use crate::security_state::*;
use crate::security_message::{Message};
use desktop_i18n::settings_security::text as security_text;
use crate::SecurityView;
use crate::SettingsTabDescriptor;
use iced::widget::{Checkbox, checkbox, column, container, row, slider, text};
use iced::{Element, Length};
use config_ui::DesktopLocale;

#[path = "security_controls.rs"]
mod controls;
use controls::*;
pub use controls::SECURITY_TABS;

pub fn view<'a>(app: &SecurityView<'a>) -> Element<'a, Message> {
    let locale = app.desktop_locale;
    let s = &app.security_settings;
    let bash_security_row = bool_row(
        security_text(locale, "Bash 安全检查"),
        security_text(locale, "完全访问始终绕过 Bash 安全检查。"),
        s.bash.enabled,
        security_text(locale, "开启"),
        Message::SecurityBashSecurityEnabledToggled,
    );
    use crate::security_message::{BashPolicyCheck as P, BashValidatorCheck as V};
    let policy_active = s.bash.enabled;
    let policy_items_active = policy_active && s.bash.policy.enabled;
    let validator_active = s.bash.enabled;
    let validator_items_active = validator_active && s.bash.validators.enabled;
    let policy_group_row = field_row(
        security_text(locale, "策略检查"),
        if policy_items_active {
            ""
        } else {
            security_text(locale, "命令、路径、风险和重定向策略当前不生效。")
        },
        bash_checkbox(locale, s.bash.policy.enabled, policy_active, |v| {
            Message::SecurityBashPolicyCheckToggled(P::Enabled, v)
        }),
    );
    let policy_rows = column![
        policy_group_row,
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "只读约束"),
            security_text(locale, "阻止只读会话执行写操作。"),
            s.bash.policy.read_only,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::ReadOnly, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "危险 Shell 结构"),
            security_text(locale, "检查危险的 Shell 组合结构。"),
            s.bash.policy.unsafe_shell_patterns,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::UnsafeShellPatterns, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "命令规则"),
            security_text(locale, "应用允许命令与规则引擎约束。"),
            s.bash.policy.command_rules,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::CommandRules, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "工作区路径"),
            security_text(locale, "限制命令访问工作区外路径。"),
            s.bash.policy.workspace_paths,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::WorkspacePaths, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "禁止路径"),
            security_text(locale, "检查明确禁止访问的路径。"),
            s.bash.policy.forbidden_paths,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::ForbiddenPaths, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "风险等级"),
            security_text(locale, "应用高、中风险命令策略。"),
            s.bash.policy.risk,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::Risk, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "重定向"),
            security_text(locale, "检查 Shell 输入输出重定向。"),
            s.bash.policy.redirects,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::Redirects, v)
        ),
    ]
    .spacing(0);
    let validator_group_row = field_row(
        security_text(locale, "Shell 语法检测"),
        if validator_items_active {
            ""
        } else {
            security_text(locale, "Shell 语法检测当前不生效。")
        },
        bash_checkbox(locale, s.bash.validators.enabled, validator_active, |v| {
            Message::SecurityBashValidatorCheckToggled(V::Enabled, v)
        }),
    );
    macro_rules! validator_row {
        ($label:expr, $description:expr, $field:ident, $variant:ident) => {
            bash_bool_row(
                app,
                $label,
                $description,
                s.bash.validators.$field,
                validator_items_active,
                |v| Message::SecurityBashValidatorCheckToggled(V::$variant, v),
            )
        };
    }
    let validator_rows = column![
        validator_group_row,
        settings_divider(),
        validator_row!(
            security_text(locale, "空命令"),
            security_text(locale, "拒绝空白或空命令。"),
            empty_command,
            EmptyCommand
        ),
        settings_divider(),
        validator_row!("Heredoc", security_text(locale, "检查 heredoc 结构。"), heredoc, Heredoc),
        settings_divider(),
        validator_row!(
            "Git commit",
            security_text(locale, "检查 Git 提交命令结构。"),
            git_commit,
            GitCommit
        ),
        settings_divider(),
        validator_row!("jq", security_text(locale, "检查 jq 命令结构。"), jq, Jq),
        settings_divider(),
        validator_row!(
            security_text(locale, "Shell 元字符"),
            security_text(locale, "检查敏感 Shell 元字符。"),
            metacharacters,
            Metacharacters
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "危险变量"),
            security_text(locale, "检查危险变量引用。"),
            dangerous_vars,
            DangerousVars
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "命令替换"),
            security_text(locale, "检查命令替换结构。"),
            substitution,
            Substitution
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "语法重定向"),
            security_text(locale, "检查重定向语法。"),
            redirection,
            Redirection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "换行注入"),
            security_text(locale, "检查命令换行注入。"),
            newline_injection,
            NewlineInjection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "IFS 注入"),
            security_text(locale, "检查 IFS 注入。"),
            ifs_injection,
            IfsInjection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "进程环境"),
            security_text(locale, "检查 /proc 环境访问。"),
            proc_environ,
            ProcEnviron
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "异常命令"),
            security_text(locale, "检查格式异常的命令。"),
            malformed,
            Malformed
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "混淆参数"),
            security_text(locale, "检查混淆命令参数。"),
            obfuscated_flags,
            ObfuscatedFlags
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "反斜杠"),
            security_text(locale, "检查可疑反斜杠。"),
            backslash,
            Backslash
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "花括号扩展"),
            security_text(locale, "检查花括号扩展。"),
            brace_expansion,
            BraceExpansion
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "Unicode 空白"),
            security_text(locale, "检查 Unicode 空白字符。"),
            unicode_whitespace,
            UnicodeWhitespace
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "哈希注释"),
            security_text(locale, "检查哈希注释结构。"),
            hash_comment,
            HashComment
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "注释引号同步"),
            security_text(locale, "检查注释与引号状态不同步。"),
            comment_quote_desync,
            CommentQuoteDesync
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "引号内换行"),
            security_text(locale, "拒绝引号内换行；默认关闭以支持多行提交消息。"),
            quoted_newline,
            QuotedNewline
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "Zsh 危险结构"),
            security_text(locale, "检查 Zsh 危险结构。"),
            zsh_dangerous,
            ZshDangerous
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "控制字符"),
            security_text(locale, "检查命令中的控制字符。"),
            control_chars,
            ControlChars
        ),
    ]
    .spacing(0);
    let enabled_options = sandbox_enabled_options(locale);
    let enabled_selected =
        enabled_options.iter().find(|option| option.value == s.sandbox_enabled_input).cloned();
    let backend_options = sandbox_backend_options(locale, &s.sandbox_enabled_input);
    let backend_selected =
        backend_options.iter().find(|option| option.value == s.sandbox_backend_input).cloned();
    let sandbox_enabled_row = field_row_with_help(
        app,
        security_text(locale, "沙箱启用"),
        security_text(locale, "选择自动检测、强制启用或强制禁用沙箱。"),
        settings_select(enabled_options, enabled_selected, |value| {
            Message::SecuritySandboxEnabledChanged(
                value.value.to_string(),
            )
        })
        .width(Length::Fill),
    );

    let backend_description = sandbox_backend_description(locale, &s.sandbox_backend_input);
    let sandbox_backend_row = field_row_with_help(
        app,
        security_text(locale, "沙箱后端"),
        if s.sandbox_backend_input == "none" {
            security_text(locale, "根据启用策略收窄可选值，避免互相矛盾的配置。")
        } else {
            backend_description
        },
        settings_select(backend_options, backend_selected, |value| {
            Message::SecuritySandboxBackendChanged(
                value.value.to_string(),
            )
        })
        .width(Length::Fill),
    );

    let firejail_args_row = list_editor(
        app,
        SecurityListKind::SandboxFirejailArgs,
        security_text(locale, "Firejail 参数"),
        security_text(locale, "每次添加一个参数。"),
        security_text(locale, "例如 --private"),
        &s.sandbox_firejail_args,
        s.list_editor.draft(SecurityListKind::SandboxFirejailArgs),
        s.list_editor.pending_remove_index(SecurityListKind::SandboxFirejailArgs),
    );

    let max_memory_row = slider_row(
        app,
        security_text(locale, "最大内存"),
        security_text(locale, "限制执行进程可使用的最大内存。"),
        slider(32.0..=65_536.0, s.resources_max_memory_mb as f32, |v| {
            Message::SecurityResourcesMaxMemoryMbChanged(
                v.round() as u32,
            )
        })
        .width(Length::Fill),
        format!("{} MB", s.resources_max_memory_mb),
    );

    let max_cpu_row = slider_row(
        app,
        security_text(locale, "最大 CPU 时长"),
        security_text(locale, "限制单次执行可消耗的 CPU 时间。"),
        slider(1.0..=3600.0, s.resources_max_cpu_time_seconds as f32, |v| {
            Message::SecurityResourcesMaxCpuTimeSecondsChanged(
                v.round() as u64,
            )
        })
        .width(Length::Fill),
        format!("{} s", s.resources_max_cpu_time_seconds),
    );

    let max_subprocesses_row = slider_row(
        app,
        security_text(locale, "最大子进程数"),
        security_text(locale, "限制执行过程中允许派生的子进程数量。"),
        slider(1.0..=10_000.0, s.resources_max_subprocesses as f32, |v| {
            Message::SecurityResourcesMaxSubprocessesChanged(
                v.round() as u32,
            )
        })
        .width(Length::Fill),
        s.resources_max_subprocesses,
    );

    let memory_monitoring_row = field_row_with_help(
        app,
        security_text(locale, "内存监控"),
        security_text(locale, "持续监控执行进程的内存占用。"),
        checkbox(s.resources_memory_monitoring)
            .label(security_text(locale, "开启"))
            .on_toggle(|v| {
                Message::SecurityResourcesMemoryMonitoringToggled(v)
            })
            .style(settings_checkbox_style),
    );

    let audit_enabled_row = bool_row(
        security_text(locale, "审计日志"),
        security_text(locale, "记录安全相关动作和事件。"),
        s.audit_enabled,
        security_text(locale, "开启"),
        Message::SecurityAuditEnabledToggled,
    );

    let audit_log_path_row = text_row(
        app,
        security_text(locale, "审计日志路径"),
        security_text(locale, "指定审计日志文件的写入位置。"),
        "audit.log",
        &s.audit_log_path,
        Message::SecurityAuditLogPathChanged,
    );

    let audit_size_row = slider_row(
        app,
        security_text(locale, "审计大小上限"),
        security_text(locale, "限制单个审计日志文件的最大大小。"),
        slider(1.0..=10_000.0, s.audit_max_size_mb as f32, |v| {
            Message::SecurityAuditMaxSizeMbChanged(
                v.round() as u32
            )
        })
        .width(Length::Fill),
        format!("{} MB", s.audit_max_size_mb),
    );

    let audit_sign_row = bool_row(
        security_text(locale, "审计签名"),
        security_text(locale, "为审计事件添加签名，提高完整性。"),
        s.audit_sign_events,
        security_text(locale, "签名事件"),
        Message::SecurityAuditSignEventsToggled,
    );

    let syscall_enabled_row = bool_row(
        security_text(locale, "系统调用异常检测"),
        security_text(locale, "启用系统调用层面的异常行为检测。"),
        s.syscall_anomaly_enabled,
        security_text(locale, "开启"),
        Message::SecuritySyscallAnomalyEnabledToggled,
    );

    let syscall_strict_row = bool_row(
        security_text(locale, "严格模式"),
        security_text(locale, "使用更严格的异常检测规则。"),
        s.syscall_anomaly_strict_mode,
        security_text(locale, "开启"),
        Message::SecuritySyscallAnomalyStrictModeToggled,
    );

    let syscall_alert_unknown_row = bool_row(
        security_text(locale, "未知系统调用告警"),
        security_text(locale, "遇到未知系统调用时立即告警。"),
        s.syscall_anomaly_alert_on_unknown_syscall,
        security_text(locale, "开启"),
        |v| {
            Message::SecuritySyscallAnomalyAlertOnUnknownSyscallToggled(v)
        },
    );

    let denied_row = slider_row(
        app,
        security_text(locale, "每分钟拒绝阈值"),
        security_text(locale, "单位时间内拒绝事件的上限。"),
        slider(1.0..=10_000.0, s.syscall_anomaly_max_denied_events_per_minute as f32, |v: f32| {
            Message::SecuritySyscallAnomalyMaxDeniedEventsPerMinuteChanged(
                    v.round() as u32,
                )
        })
        .width(Length::Fill),
        s.syscall_anomaly_max_denied_events_per_minute,
    );

    let total_row = slider_row(
        app,
        security_text(locale, "每分钟总事件阈值"),
        security_text(locale, "单位时间内允许的系统调用事件总数。"),
        slider(1.0..=100_000.0, s.syscall_anomaly_max_total_events_per_minute as f32, |v: f32| {
            Message::SecuritySyscallAnomalyMaxTotalEventsPerMinuteChanged(
                    v.round() as u32,
                )
        })
        .width(Length::Fill),
        s.syscall_anomaly_max_total_events_per_minute,
    );

    let alerts_row = slider_row(
        app,
        security_text(locale, "每分钟告警阈值"),
        security_text(locale, "限制单位时间内的告警触发数量。"),
        slider(1.0..=10_000.0, s.syscall_anomaly_max_alerts_per_minute as f32, |v: f32| {
            Message::SecuritySyscallAnomalyMaxAlertsPerMinuteChanged(
                    v.round() as u32,
                )
        })
        .width(Length::Fill),
        s.syscall_anomaly_max_alerts_per_minute,
    );

    let cooldown_row = slider_row(
        app,
        security_text(locale, "告警冷却"),
        security_text(locale, "两次告警之间的最小间隔。"),
        slider(1.0..=3600.0, s.syscall_anomaly_alert_cooldown_secs as f32, |v: f32| {
            Message::SecuritySyscallAnomalyAlertCooldownSecsChanged(
                    v.round() as u64
                )
        })
        .width(Length::Fill),
        format!("{} s", s.syscall_anomaly_alert_cooldown_secs),
    );

    let syscall_log_path_row = text_row(
        app,
        security_text(locale, "系统调用日志路径"),
        security_text(locale, "指定系统调用异常日志的写入位置。"),
        "syscall-anomalies.log",
        &s.syscall_anomaly_log_path,
        Message::SecuritySyscallAnomalyLogPathChanged,
    );

    let baseline_syscalls_row = list_editor(
        app,
        SecurityListKind::SyscallAnomalyBaselineSyscalls,
        security_text(locale, "系统调用基线"),
        security_text(locale, "允许的系统调用白名单基线，每次添加一个。"),
        security_text(locale, "例如 openat"),
        &s.syscall_anomaly_baseline_syscalls,
        s.list_editor.draft(SecurityListKind::SyscallAnomalyBaselineSyscalls),
        s.list_editor.pending_remove_index(SecurityListKind::SyscallAnomalyBaselineSyscalls),
    );

    let mut sandbox_rows = column![sandbox_enabled_row, settings_divider(), sandbox_backend_row]
        .spacing(0)
        .width(Length::Fill);
    let backend_policy_notice = match s.sandbox_enabled_input.as_str() {
        "true" => Some("强制启用时必须使用沙箱。"),
        "false" => Some("强制禁用时无法选择其他后端。"),
        _ => None,
    };
    if let Some(notice) = backend_policy_notice {
        sandbox_rows = sandbox_rows.push(
            container(
                text(security_text(locale, notice)).size(13).style(settings_muted_text_style),
            )
            .padding(iced::padding::bottom(10)),
        );
    }
    if s.sandbox_backend_input == "none" {
        sandbox_rows = sandbox_rows
            .push(container(text(backend_description).size(13)).padding(iced::padding::bottom(12)));
    }
    if s.sandbox_backend_input == "firejail" {
        sandbox_rows = sandbox_rows.push(settings_divider()).push(firejail_args_row).push(
            container(
                text(security_text(locale, "仅在使用 Firejail 后端时生效。"))
                    .size(13)
                    .style(settings_muted_text_style),
            )
            .padding(iced::padding::bottom(12)),
        );
    }

    let tabs = settings_tab_row(SECURITY_TABS.iter().map(|descriptor| {
        let label = security_tab_label(locale, descriptor.tab);
        settings_tab_button_with_active_help(
            label,
            s.active_tab == descriptor.tab,
            Message::SecurityTabSelected(descriptor.tab),
            || {
                let i18n = desktop_i18n::I18n::new(locale);
                let summary = (app.help_text)(
                    label,
                    security_text(locale, "配置沙箱、资源限制、审计与安全门控策略。").into(),
                    Some(app.app_theme.palette().text),
                    i18n,
                );
                settings_help_with_details(summary, i18n, Message::SecurityHelpOpen)
            },
        )
        .into()
    }))
    .wrap();

    let content: Element<'_, Message> = match s.active_tab {
        SecuritySettingsTab::Bash => column![
            settings_group_heading_with_help(
                app,
                security_text(locale, "Bash 安全检查"),
                security_text(
                    locale,
                    "优先级为总开关 → 分组开关 → 单项开关；关闭父级不会改写已保存的子项。"
                )
            ),
            settings_group_card(bash_security_row),
            settings_group_heading_with_help(
                app,
                security_text(locale, "策略检查"),
                security_text(locale, "命令、路径、风险与重定向策略。")
            ),
            settings_group_card(policy_rows),
            settings_group_heading_with_help(
                app,
                security_text(locale, "Shell 语法检测"),
                security_text(locale, "按 validator 独立控制 Shell 语法检查。")
            ),
            settings_group_card(validator_rows),
        ]
        .spacing(16)
        .into(),
        SecuritySettingsTab::SandboxAndResources => column![
            settings_group_heading_with_help(
                app,
                security_text(locale, "沙箱"),
                security_text(locale, "控制是否启用沙箱以及选择具体后端。")
            ),
            settings_group_card(sandbox_rows),
            settings_group_heading_with_help(
                app,
                security_text(locale, "资源限制"),
                security_text(locale, "约束进程的内存、CPU 与子进程数量。")
            ),
            settings_group_card(
                column![
                    max_memory_row,
                    settings_divider(),
                    max_cpu_row,
                    settings_divider(),
                    max_subprocesses_row,
                    settings_divider(),
                    memory_monitoring_row,
                ]
                .spacing(0)
            ),
        ]
        .spacing(16)
        .into(),
        SecuritySettingsTab::Audit => column![
            settings_group_heading_with_help(
                app,
                security_text(locale, "审计日志"),
                security_text(locale, "记录并限制安全事件日志。")
            ),
            settings_group_card(
                column![
                    audit_enabled_row,
                    settings_divider(),
                    audit_log_path_row,
                    settings_divider(),
                    audit_size_row,
                    settings_divider(),
                    audit_sign_row,
                ]
                .spacing(0)
            ),
        ]
        .spacing(16)
        .into(),
        SecuritySettingsTab::Syscall => column![
            settings_group_heading_with_help(
                app,
                security_text(locale, "系统调用异常检测"),
                security_text(locale, "监控系统调用行为并限制告警节奏。")
            ),
            settings_group_card(
                column![
                    syscall_enabled_row,
                    settings_divider(),
                    syscall_strict_row,
                    settings_divider(),
                    syscall_alert_unknown_row,
                    settings_divider(),
                    denied_row,
                    settings_divider(),
                    total_row,
                    settings_divider(),
                    alerts_row,
                    settings_divider(),
                    cooldown_row,
                    settings_divider(),
                    syscall_log_path_row,
                    settings_divider(),
                    baseline_syscalls_row,
                ]
                .spacing(0)
            ),
        ]
        .spacing(16)
        .into(),
    };

    let mut col = column![tabs]
    .spacing(16)
    .width(Length::Fill);

    if let Some(error) = s.save_error.as_deref() {
        col = col.push(settings_error_banner(
            desktop_i18n::settings_runtime::validation_error(locale, error),
        ));
    }

    col.push(content).into()
}

pub fn view_overlays<'a>(app: &SecurityView<'a>, dialog: Element<'a, Message>) -> Element<'a, Message> { host_overlays(app, dialog, |message| message) }

pub fn host_overlays<'a, M: Clone + 'static>(app: &SecurityView<'a>, dialog: Element<'a, M>, map: fn(Message) -> M) -> Element<'a, M> {
    let locale = app.desktop_locale;
    let s = &app.security_settings;
    if !s.show_help_modal {
        return dialog;
    }

    let help_text = desktop_i18n::settings_security::help(locale);

    with_settings_help_modal(
        app,
        dialog,
        security_text(locale, "Security 配置帮助"),
        help_text,
        Message::SecurityHelpClose,
        map,
    )
}
#[cfg(test)]
#[path = "system_settings_security_tests.rs"]
mod system_settings_security_tests;

pub fn security_tab_label(locale: DesktopLocale, tab: SecuritySettingsTab) -> &'static str {
    match tab {
        SecuritySettingsTab::Bash => security_text(locale, "命令安全"),
        SecuritySettingsTab::SandboxAndResources => security_text(locale, "沙箱与资源"),
        SecuritySettingsTab::Audit => security_text(locale, "审计"),
        SecuritySettingsTab::Syscall => security_text(locale, "系统调用"),
    }
}
