use super::Icon;
use iced::widget::svg;
use std::collections::HashMap;

pub(super) fn register_icons(m: &mut HashMap<Icon, svg::Handle>) {
    m.insert(
        Icon::AppTrae,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/trae.svg")),
    );

    m.insert(
        Icon::AppGitHubCopilot,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/app/githubcopilot.svg"
        )),
    );

    m.insert(
        Icon::AppVSCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/vscode.svg")),
    );

    m.insert(
        Icon::AppCursor,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/cursor.svg")),
    );

    m.insert(
        Icon::AppAuggie,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/auggie.svg")),
    );

    m.insert(
        Icon::AppClaudeCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/claude-code.svg")),
    );

    m.insert(
        Icon::AppCodex,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/codex.svg")),
    );

    m.insert(
        Icon::AppFactoryDroid,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/app/factory-droid.svg"
        )),
    );

    m.insert(
        Icon::AppGeminiCli,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/gemini-cli.svg")),
    );

    m.insert(
        Icon::AppKiloCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/kilocode.svg")),
    );

    m.insert(
        Icon::AppKimiCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/kimi-color.svg")),
    );

    m.insert(
        Icon::AppOpenClaw,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/openclaw.svg")),
    );

    m.insert(
        Icon::AppOpenCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/opencode.svg")),
    );

    m.insert(
        Icon::AppPi,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/pi.svg")),
    );

    m.insert(
        Icon::AppQoder,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/qoder.svg")),
    );

    m.insert(
        Icon::AppQwenCode,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/qwen-code.svg")),
    );

    m.insert(
        Icon::AppZed,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/zed.svg")),
    );

    m.insert(
        Icon::AppSublimeText,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/sublimetext.svg")),
    );

    m.insert(
        Icon::AppGhostty,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/ghostty.svg")),
    );

    m.insert(
        Icon::AppITerm2,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/iterm2.svg")),
    );

    m.insert(
        Icon::AppPowerShell,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/powershell.svg")),
    );

    m.insert(
        Icon::AppAndroidStudio,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/app/android-studio.svg"
        )),
    );

    m.insert(
        Icon::AppAntigravity,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/antigravity.svg")),
    );

    m.insert(
        Icon::AppFileExplorer,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/app/file-explorer.svg"
        )),
    );

    m.insert(
        Icon::AppKiro,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/kiro.svg")),
    );

    m.insert(
        Icon::DotsThreeVertical,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/three-dots-vertical.svg"
        )),
    );
    m.insert(
        Icon::DotsThreeHorizontal,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/three-dots.svg"
        )),
    );
}
#[cfg(test)]
#[path = "icon_apps_tests.rs"]
mod icon_apps_tests;
