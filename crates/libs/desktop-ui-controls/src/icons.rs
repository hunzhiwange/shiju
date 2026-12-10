//! Shared provider and ACP engine icons for chat and settings.
use desktop_assets::assets::{self, AcpLogo, Icon};
use iced::widget::svg;
use iced::{Length, Theme};
pub fn provider_logo_handle(provider_id: &str) -> svg::Handle {
    assets::get_provider_icon(provider_id)
}
pub fn auto_icon() -> svg::Handle {
    assets::get_icon(Icon::Star)
}
pub fn icon_svg<'a>(icon: Icon, size: f32) -> svg::Svg<'a> {
    svg::Svg::<'a, iced::Theme>::new(assets::get_icon(icon))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

pub fn file_icon_svg<'a>(icon: Icon, size: f32) -> svg::Svg<'a> {
    raw_svg_handle(assets::get_icon(icon), size).style(move |theme: &Theme, _| svg::Style {
        color: (icon == Icon::Image).then(|| theme.extended_palette().primary.base.color),
    })
}

pub fn themed_svg_handle<'a>(handle: svg::Handle, size: f32) -> svg::Svg<'a> {
    svg::Svg::<'a, iced::Theme>::new(handle)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
}

// 输入面板局部组件。
//
// 本模块负责输入区附件、文件搜索或图标展示相关的可复用逻辑。

use iced::widget::image;
use iced::{Color, Element};

pub fn max_icon() -> svg::Handle {
    assets::get_icon(Icon::Speedometer2)
}

pub fn raw_svg_handle<'a>(handle: svg::Handle, size: f32) -> svg::Svg<'a> {
    svg::Svg::<'a, iced::Theme>::new(handle).width(Length::Fixed(size)).height(Length::Fixed(size))
}

pub fn is_dark_mode(theme: &Theme) -> bool {
    theme.palette().background.r + theme.palette().background.g + theme.palette().background.b < 1.5
}

pub fn default_acp_icon<'a, Message: 'a>(size: f32) -> Element<'a, Message> {
    // 默认 ACP 后端与 slash 面板 ACP 分组一致，使用机器人图标，而非专家中心的连接器图标。
    svg::Svg::<'a, iced::Theme>::new(assets::get_icon(Icon::Robot))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(|theme: &Theme, _| svg::Style {
            color: Some(if is_dark_mode(theme) { Color::WHITE } else { theme.palette().text }),
        })
        .into()
}

pub fn svg_icon<'a, Message: 'a>(icon: Icon, size: f32) -> Element<'a, Message> {
    icon_svg(icon, size).into()
}

pub fn image_icon<'a, Message: 'a>(icon: Icon, size: f32) -> Element<'a, Message> {
    image(assets::get_image(icon)).width(Length::Fixed(size)).height(Length::Fixed(size)).into()
}

pub fn acp_agent_icon<'a, Message: 'a>(agent: &str, size: f32) -> Element<'a, Message> {
    let normalized = normalize_acp_agent_icon_name(agent);
    match normalized {
        "antigravity" => raw_svg_handle(assets::get_icon(Icon::AppAntigravity), size).into(),
        "auggie" => svg_icon(Icon::AppAuggie, size),
        "claude" => raw_svg_handle(assets::get_icon(Icon::AppClaudeCode), size).into(),
        "codex" => raw_svg_handle(assets::get_icon(Icon::AppCodex), size).into(),
        "copilot" => svg_icon(Icon::AppGitHubCopilot, size),
        "cursor" => raw_svg_handle(assets::get_icon(Icon::AppCursor), size).into(),
        "droid" => raw_svg_handle(assets::get_icon(Icon::AppFactoryDroid), size).into(),
        "gemini" => raw_svg_handle(assets::get_icon(Icon::AppGeminiCli), size).into(),
        "hermes" => image_icon(Icon::AppHermes, size),
        "iflow" => themed_svg_handle(assets::get_provider_icon("iflowcn"), size).into(),
        "kiro" => raw_svg_handle(assets::get_icon(Icon::AppKiro), size).into(),
        "kilocode" => svg_icon(Icon::AppKiloCode, size),
        "kimi" => raw_svg_handle(assets::get_icon(Icon::AppKimiCode), size).into(),
        "opencode" => svg_icon(Icon::AppOpenCode, size),
        "openclaw" => raw_svg_handle(assets::get_icon(Icon::AppOpenClaw), size).into(),
        "pi" => svg_icon(Icon::AppPi, size),
        "qoder" => raw_svg_handle(assets::get_icon(Icon::AppQoder), size)
            .style(|theme, _| svg::Style {
                color: is_dark_mode(theme).then_some(theme.palette().text),
            })
            .into(),
        "qwen" => raw_svg_handle(assets::get_icon(Icon::AppQwenCode), size).into(),
        "trae" => raw_svg_handle(assets::get_icon(Icon::AppTrae), size).into(),
        "vibe" => themed_svg_handle(assets::get_provider_icon("mistral"), size).into(),
        _ => match assets::get_acp_logo(&agent.trim().to_ascii_lowercase()) {
            Some(AcpLogo::Monochrome(handle)) => themed_svg_handle(handle.clone(), size).into(),
            Some(AcpLogo::Color(handle)) => raw_svg_handle(handle.clone(), size).into(),
            Some(AcpLogo::Raster(handle)) => image(handle.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size))
                .into(),
            None => default_acp_icon(size),
        },
    }
}

/// 归一化 acp agent icon name，让后续路径或文本比较保持确定性。
pub fn normalize_acp_agent_icon_name(agent: &str) -> &str {
    match agent.trim().to_ascii_lowercase().as_str() {
        "agentclientprotocol-claude" | "claude" | "claude code" | "claude-code" | "claudecode" => {
            "claude"
        }
        "antigravity" => "antigravity",
        "auggie" | "auggie cli" | "auggie-cli" => "auggie",
        "codex" | "codex cli" | "codex-cli" => "codex",
        "copilot" | "copilot-cli" | "github copilot" | "github-copilot" | "githubcopilot" => {
            "copilot"
        }
        "cursor" => "cursor",
        "droid" | "factory droid" | "factory-droid" | "factorydroid" => "droid",
        "gemini" | "gemini cli" | "gemini-cli" => "gemini",
        "hermes" | "hermes agent" | "hermes-agent" => "hermes",
        "iflow" => "iflow",
        "kiro" | "kiro agent" | "kiro-agent" | "kiro-cli-chat" => "kiro",
        "kilocode" => "kilocode",
        "kimi" | "kimi code" | "kimi-code" | "kimi code cli" | "kimi-code-cli" => "kimi",
        "opencode" | "open-code" => "opencode",
        "openclaw" => "openclaw",
        "pi" | "pi-acp" => "pi",
        "qoder" | "qoder cli" | "qoder-cli" => "qoder",
        "qwen" | "qwen code" | "qwen-code" => "qwen",
        "trae" | "trae cli" | "trae-cli" => "trae",
        "vibe" | "mistral vibe" | "mistral-vibe" => "vibe",
        _ => "",
    }
}
