//! 系统安全设置界面组件
//!
//! 本模块提供安全配置的可视化界面，允许用户通过图形界面配置 VibeWindow 的各项安全参数。
//! 所有配置项都对应共享数据库中的 `security` 字段，并统一通过 Gateway 读写。
//!
//! # 主要功能
//!
//! - **沙箱配置**：启用或关闭 Docker 沙箱
//! - **资源限制**：设置 Docker 沙箱的内存上限与 CPU 配额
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
use iced::widget::{Checkbox, checkbox, column, row, slider};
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
            security_text(locale, "危险 Shell 结构"),
            security_text(locale, "未允许危险 Shell 结构时，echo $HOME 这样的未加引号变量展开会被拒绝，因为实际参数要到执行时才能确定。"),
            s.bash.policy.unsafe_shell_patterns,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::UnsafeShellPatterns, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "命令规则"),
            security_text(locale, "对照允许命令和权限规则检查命令。例如允许列表只有 echo 时，pwd 会被拒绝。"),
            s.bash.policy.command_rules,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::CommandRules, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "工作区路径"),
            security_text(locale, "启用仅限工作区后，命令访问许可范围外的路径会被拒绝，例如 cat ../notes.txt 指向未授权的上级目录时。"),
            s.bash.policy.workspace_paths,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::WorkspacePaths, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "禁止路径"),
            security_text(locale, "命令参数指向禁止路径时会被拒绝。例如禁止列表含 /etc 时，cat /etc/hosts 会被拦截。"),
            s.bash.policy.forbidden_paths,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::ForbiddenPaths, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "风险等级"),
            security_text(locale, "git push 属于中风险，在监督模式开启中风险审批时需批准。rm 属于高风险，开启高风险阻断时会被拒绝。"),
            s.bash.policy.risk,
            policy_items_active,
            |v| Message::SecurityBashPolicyCheckToggled(P::Risk, v)
        ),
        settings_divider(),
        bash_bool_row(
            app,
            security_text(locale, "重定向"),
            security_text(locale, "按重定向策略处理命令。例如 echo ok 2>&1 在阻止模式下被拒绝，剥离模式会移除支持的重定向，允许模式会保留它。"),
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
            security_text(locale, "命令为空或只有空格时会被拒绝。例如 Shell 工具收到三个空格时，没有可执行的程序。"),
            empty_command,
            EmptyCommand
        ),
        settings_divider(),
        validator_row!("Heredoc", security_text(locale, "未加引号的结束标记（如 cat <<EOF）允许正文展开变量，因而会被阻止。cat <<'EOF' 使用字面正文。"), heredoc, Heredoc),
        settings_divider(),
        validator_row!(
            "Git commit",
            security_text(locale, "检查 git commit -m 的提交说明。例如 git commit -m \"$(date)\" 会被拦截。普通提交说明可通过此项。git push 的审批由风险策略控制。"),
            git_commit,
            GitCommit
        ),
        settings_divider(),
        validator_row!("jq", security_text(locale, "jq 命令含 import、def 或 modulemeta 时会被拒绝，例如 jq 'def f: .; f'。普通字段查询如 jq '.name' 可通过此项。"), jq, Jq),
        settings_divider(),
        validator_row!(
            security_text(locale, "Shell 元字符"),
            security_text(locale, "拒绝以 eval、exec、source 或点命令开头的调用，例如 eval 'echo ok'。出现 ;; 等 case 分隔符也会触发。"),
            metacharacters,
            Metacharacters
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "危险变量"),
            security_text(locale, "引用 $ENV 或修改 IFS 会被阻止。读取 $SHLVL 或 $SECONDS 会产生警告，因为它们可用于探测 Shell 环境。"),
            dangerous_vars,
            DangerousVars
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "命令替换"),
            security_text(locale, "echo $(date) 会先执行内层命令。此项也检查反引号和进程替换，严格检查时阻止，宽松检查时警告。"),
            substitution,
            Substitution
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "语法重定向"),
            security_text(locale, "重定向指向 /etc/ 等敏感目录时会被阻止。普通覆盖写入如 > out.txt 或文件描述符复制如 2>&1 会产生警告。"),
            redirection,
            Redirection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "换行注入"),
            security_text(locale, "引号外的实际换行或回车会被阻止。例如一次调用分两行提交 pwd 和 date 时会触发，可拆成两次调用。"),
            newline_injection,
            NewlineInjection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "IFS 注入"),
            security_text(locale, "命令中出现 IFS=、$IFS 或 ${IFS} 会被阻止。这些写法可修改或引用 Shell 用来拆分参数的分隔符。"),
            ifs_injection,
            IfsInjection
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "进程环境"),
            security_text(locale, "命令中出现 /proc/self/environ 或 /proc/数字/environ 等进程环境路径时会被阻止，因为这些文件可能包含凭据。"),
            proc_environ,
            ProcEnviron
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "异常命令"),
            security_text(locale, "解析器只能识别部分命令，或无法拆出任何参数时会拒绝执行。例如 echo 后的引号没有闭合。"),
            malformed,
            Malformed
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "混淆参数"),
            security_text(locale, "用引号拼接来隐藏选项时会被阻止。例如 echo ''-n 会把空引号与选项连在一起。"),
            obfuscated_flags,
            ObfuscatedFlags
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "反斜杠"),
            security_text(locale, "反斜杠转义空格、制表符、换行或某些操作符时会被阻止。例如 echo a\\ b 中的空格被转义。"),
            backslash,
            Backslash
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "花括号扩展"),
            security_text(locale, "echo {a,b} 或 echo {1..3} 会展开成多个参数。开启后，检测到这类列表或数字范围就会阻止执行。"),
            brace_expansion,
            BraceExpansion
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "Unicode 空白"),
            security_text(locale, "从网页复制命令时，参数之间可能混入不换行空格（U+00A0）或全角空格（U+3000）。检测到这些字符会拒绝执行。"),
            unicode_whitespace,
            UnicodeWhitespace
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "哈希注释"),
            security_text(locale, "单词中间出现未加引号的井号会被阻止，例如 echo a#b。引号内的井号如 echo '#tag' 可通过此项。"),
            hash_comment,
            HashComment
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "注释引号同步"),
            security_text(locale, "同一命令既含井号又有未配对的引号时会被阻止。例如注释文字中只有一个双引号，可能让解析器误判命令边界。"),
            comment_quote_desync,
            CommentQuoteDesync
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "引号内换行"),
            security_text(locale, "引号中的文字跨行时会被阻止，例如把 git commit -m 的提交说明写成两行。默认关闭，以支持多行说明。"),
            quoted_newline,
            QuotedNewline
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "Zsh 危险结构"),
            security_text(locale, "检测到 Zsh 特有的扩展写法时会阻止执行，例如 echo =ls 中的 =ls 会被 Zsh 展开为命令路径。"),
            zsh_dangerous,
            ZshDangerous
        ),
        settings_divider(),
        validator_row!(
            security_text(locale, "控制字符"),
            security_text(locale, "命令文本含隐藏控制字符时会被阻止，例如粘贴时带入的 DEL（U+007F）。删除该字符后可重新提交。"),
            control_chars,
            ControlChars
        ),
    ]
    .spacing(0);
    let sandbox_enabled_row = bool_row(
        "Docker",
        "",
        s.sandbox_enabled,
        security_text(locale, "开启"),
        Message::SecuritySandboxEnabledChanged,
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
                    "执行 Shell 工具前，只有总开关、分组和单项都开启的检查才生效。普通命令如 pwd 可通过检查。完全访问会绕过这些检查，关闭父级会保留子项设置。"
                )
            ),
            settings_group_card(bash_security_row),
            settings_group_heading_with_help(
                app,
                security_text(locale, "策略检查"),
                security_text(locale, "执行前检查命令权限、路径、风险和重定向。例如 git push 属于中风险，监督模式开启中风险审批时需要批准。关闭本组会停用下列策略。")
            ),
            settings_group_card(policy_rows),
            settings_group_heading_with_help(
                app,
                security_text(locale, "Shell 语法检测"),
                security_text(locale, "逐项检查命令文本。例如花括号扩展检查会阻止 echo {a,b}。阻断会停止执行，警告提示风险，同一命令可能触发多项检查。")
            ),
            settings_group_card(validator_rows),
        ]
        .spacing(16)
        .into(),
        SecuritySettingsTab::SandboxAndResources => {
            let mut section = column![
                settings_group_heading_with_help(
                    app,
                    security_text(locale, "沙箱"),
                    security_text(locale, "在 Docker 容器中执行 Shell 命令。Docker 不可用时，命令会报错。"),
                ),
                settings_group_card(sandbox_enabled_row),
            ].spacing(16);
            if s.sandbox_enabled {
                let roots = SecurityListKind::DockerWorkspaceRoots;
                section = section.push(settings_group_heading_with_help(
                    app, security_text(locale, "Docker 配置"),
                    security_text(locale, "Shell 沙箱容器禁用网络。"),
                )).push(settings_group_card(column![
                    text_row(app, security_text(locale, "镜像 (image)"), security_text(locale, "默认执行镜像。"),
                        "alpine:3.20", &s.docker.image, Message::DockerImageChanged),
                    settings_divider(),
                    bool_row(security_text(locale, "只读根文件系统 (read_only_rootfs)"), "",
                        s.docker.read_only_rootfs, security_text(locale, "启用"), Message::DockerReadOnlyChanged),
                    settings_divider(),
                    bool_row(security_text(locale, "挂载工作区 (mount_workspace)"), "",
                        s.docker.mount_workspace, security_text(locale, "启用"), Message::DockerMountChanged),
                    settings_divider(),
                    list_editor(app, roots, security_text(locale, "允许的工作区根目录 (allowed_workspace_roots)"),
                        security_text(locale, "仅放行明确需要挂载的根目录。"), security_text(locale, "输入路径"),
                        s.list(roots), s.list_editor.draft(roots), s.list_editor.pending_remove_index(roots)),
                ].spacing(0)));
                section = section.push(settings_group_heading_with_help(
                    app,
                    security_text(locale, "资源限制"),
                    security_text(locale, "内存上限和 CPU 配额适用于每个 Shell 沙箱容器。"),
                )).push(settings_group_card(column![
                    text_row(
                        app, security_text(locale, "内存上限（MB）"),
                        security_text(locale, "留空表示不限制。"), security_text(locale, "留空表示不限制"),
                        &s.docker_memory_mb, Message::DockerMemoryLimitChanged,
                    ),
                    settings_divider(),
                    text_row(
                        app, security_text(locale, "CPU 配额（核）"),
                        security_text(locale, "例如 1 / 1.5 / 2。"), security_text(locale, "留空表示不限制"),
                        &s.docker_cpu_limit, Message::DockerCpuLimitChanged,
                    ),
                ].spacing(0)));
            }
            section.into()
        }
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
