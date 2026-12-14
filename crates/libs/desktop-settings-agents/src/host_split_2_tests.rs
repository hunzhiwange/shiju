#![cfg(not(target_arch = "wasm32"))]
use crate::autonomy_message::Message;
use crate::autonomy_test_support::*;
use crate::system_settings_autonomy::{command_settings, view};
use config_security::{AutonomyLevel, ShellRedirectPolicy};
use desktop_i18n::I18n;
use desktop_settings_security::app_init::state::{AutonomySettingsState, AutonomySettingsTab};
use iced::Size;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn settings_help_gap_11_permissions_explanations() {
    if !isolated(module_path!(), "settings_help_gap_11_permissions_explanations") {
        return;
    }
    let mut state = AutonomySettingsState::default();
    let tools: Vec<String> = (0..28).map(|index| format!("fixture_tool_{index:02}")).collect();
    state.active_tab = AutonomySettingsTab::Permissions;
    state.require_approval_for_medium_risk = false;
    state.block_high_risk_commands = false;
    let mut renderer = renderer().await;
    for (locale, theme) in HELP_LOCALE_THEMES {
        let app = inputs(&state, &tools, locale, &theme);
        let t = |key| I18n::new(locale).__(key);
        for width in [420, 760] {
            let size = Size::new(width, 1100);
            let mut ui = scene(view(&app), &mut renderer, size);
            for (title, description) in [
                ("允许根目录", "额外允许访问的目录，每次添加一个。"),
                ("级别", "决定代理默认可执行的动作范围。"),
            ] {
                assert_help_card(
                    &app,
                    &mut ui,
                    &mut renderer,
                    size,
                    t(title),
                    t(description),
                    t(description),
                );
            }
            let positions = geometry(&mut ui, &renderer);
            for hint in [
                "对中风险动作触发审批，而不是直接执行。",
                "对高风险命令直接阻断，不进入执行链路。",
                "仅允许在工作区路径内操作，除非显式加入 allowed_roots。",
            ] {
                positions.label(t(hint));
            }
            for (label, level) in [
                ("只读", AutonomyLevel::ReadOnly),
                ("监督", AutonomyLevel::Supervised),
                ("完全", AutonomyLevel::Full),
            ] {
                assert!(matches!(
                    click(&mut ui, &mut renderer, positions.label(t(label)).center()).as_slice(),
                    [Message::AutonomyLevelChanged(value)]
                        if *value == level
                ));
            }
            let mut click_label =
                |label| click(&mut ui, &mut renderer, positions.label(t(label)).center());
            assert!(matches!(
                click_label("中风险需审批").as_slice(),
                [Message::AutonomyRequireApprovalForMediumRiskToggled(true)]
            ));
            assert!(matches!(
                click_label("阻断高风险").as_slice(),
                [Message::AutonomyBlockHighRiskCommandsToggled(true)]
            ));
            let mut ui = scene(command_settings(&app), &mut renderer, size);
            let description = t("控制 shell 命令中的输出重定向如何处理。");
            assert_help_card(&app, &mut ui, &mut renderer, size, t("重定向策略"), description, description);
            let positions = geometry(&mut ui, &renderer);
            assert!(matches!(
                click(&mut ui, &mut renderer, positions.label(t("移除")).center()).as_slice(),
                [Message::AutonomyShellRedirectPolicyChanged(ShellRedirectPolicy::Strip)]
            ));
        }
    }
}
