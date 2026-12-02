//! SVG icons for agent profiles and ACP backends.
use desktop_assets::assets::Icon;
use iced::widget::{container, svg};
use iced::{Border, Color, Element, Theme};

const CHOICES: &[(&str, Icon, &str)] = &[
    ("person", Icon::Person, "成员"),
    ("robot", Icon::Robot, "智能体"),
    ("search", Icon::Search, "搜索"),
    ("code", Icon::Code, "代码"),
    ("check", Icon::ClipboardCheck, "勾选"),
    ("explore", Icon::Globe, "网页"),
    ("slides", Icon::LayoutTextWindow, "演示文稿"),
    ("chart", Icon::BarChartFill, "图表"),
    ("document", Icon::FileText, "文档"),
    ("diagram", Icon::Bezier, "流程图"),
    ("plan", Icon::ListUl, "列表"),
    ("terminal", Icon::Terminal, "终端"),
    ("star", Icon::Star, "星标"),
    ("shield", Icon::ShieldLock, "安全"),
    ("box", Icon::Box, "组件"),
    ("gear", Icon::Gear, "设置"),
    ("link", Icon::Link, "链接"),
    ("folder", Icon::FolderClosed, "文件夹"),
    ("file", Icon::File, "文件"),
    ("notes", Icon::Journals, "笔记"),
    ("clipboard", Icon::Clipboard, "剪贴板"),
    ("table", Icon::Columns, "表格"),
    ("new-document", Icon::FileEarmarkPlus, "新建文档"),
    ("pencil", Icon::Pencil, "编辑"),
    ("image", Icon::Image, "图片"),
    ("palette", Icon::Palette, "调色板"),
    ("text", Icon::Type, "文本"),
    ("chat", Icon::ChatTextFill, "聊天"),
    ("calendar", Icon::Calendar, "日历"),
    ("clock", Icon::Clock, "时钟"),
    ("notifications", Icon::Bell, "通知"),
    ("home", Icon::Home, "主页"),
    ("wrench", Icon::Wrench, "工具"),
    ("branch", Icon::GitBranch, "分支"),
    ("braces", Icon::Braces, "代码块"),
    ("network", Icon::HddNetwork, "网络"),
    ("settings-sliders", Icon::Sliders, "参数"),
    ("workflow", Icon::GearWideConnected, "工作流"),
    ("performance", Icon::Speedometer2, "性能"),
    ("run", Icon::Play, "运行"),
    ("refresh", Icon::ArrowRepeat, "刷新"),
    ("filter", Icon::Funnel, "筛选"),
    ("preview", Icon::Eye, "预览"),
    ("upload", Icon::CloudUpload, "上传"),
    ("download", Icon::CloudDownload, "下载"),
    ("qrcode", Icon::QrCode, "二维码"),
    ("diamond", Icon::Diamond, "菱形"),
];

pub fn choices() -> impl Iterator<Item = (&'static str, Icon, &'static str)> {
    CHOICES.iter().copied()
}

pub fn find(id: &str) -> Option<Icon> {
    choices().find_map(|(key, glyph, _)| (key == id).then_some(glyph))
}

pub fn glyph<'a, Message: 'a>(icon: Icon, size: f32) -> Element<'a, Message> {
    crate::system_settings_common::icon_svg(icon, size)
        .style(|theme: &Theme, _| iced::widget::svg::Style { color: Some(theme.palette().text) })
        .into()
}

pub fn native_default(profile: &str) -> Icon {
    match profile {
        "shiju-butler" => Icon::Person,
        "researcher" => Icon::Search,
        "coder" => Icon::Code,
        "reviewer" => Icon::ClipboardCheck,
        "explore" => Icon::Globe,
        "office-ppt" => Icon::LayoutTextWindow,
        "office-excel" => Icon::BarChartFill,
        "office-pdf" => Icon::FileText,
        "mermaid-diagrams" => Icon::Bezier,
        "task-plan-master" => Icon::ListUl,
        "shiju-native" => Icon::Terminal,
        _ => Icon::Robot,
    }
}

/// Reuse a role's glyph and give each child session a stable, theme-aware accent.
pub fn subagent_badge<'a, Message: 'a>(
    child_session_id: &str,
    agent: &str,
    size: f32,
) -> Element<'a, Message> {
    const COLORS: [([u8; 3], [u8; 3]); 8] = [
        ([157, 40, 70], [250, 142, 169]),
        ([34, 76, 155], [145, 180, 255]),
        ([115, 71, 7], [248, 196, 102]),
        ([5, 97, 85], [100, 217, 190]),
        ([99, 56, 162], [198, 165, 255]),
        ([146, 55, 22], [252, 156, 111]),
        ([42, 89, 44], [148, 207, 137]),
        ([23, 85, 113], [128, 203, 237]),
    ];
    let hash = child_session_id.bytes().fold(2_166_136_261u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    let (light, dark) = COLORS[hash as usize % COLORS.len()];
    let radius = size * [0.17, 0.28, 0.39, 0.50][((hash >> 8) & 3) as usize];
    let accent = move |theme: &Theme| {
        let [r, g, b] = if theme.extended_palette().is_dark { dark } else { light };
        Color::from_rgb8(r, g, b)
    };

    let icon = crate::system_settings_common::icon_svg(native_default(agent), size * 0.56)
        .style(move |theme, _| svg::Style { color: Some(accent(theme)) });
    container(icon)
        .center_x(size)
        .center_y(size)
        .style(move |theme| {
            let color = accent(theme);
            container::Style {
                background: Some(color.scale_alpha(0.14).into()),
                border: Border { color: color.scale_alpha(0.24), width: 1.0, radius: radius.into() },
                ..Default::default()
            }
        })
        .into()
}

pub fn acp<'a, Message: 'a>(id: Option<&str>, backend: &str, size: f32) -> Element<'a, Message> {
    match id.and_then(find) {
        Some(icon) => glyph(icon, size),
        None => crate::icons::acp_agent_icon(backend, size),
    }
}

/// A profile selection takes priority over the backend's appearance.
pub fn profile<'a, Message: 'a>(
    id: Option<&str>,
    key: &str,
    backend: Option<&str>,
    backend_icon: Option<&str>,
    size: f32,
) -> Option<Element<'a, Message>> {
    if key == "main" {
        return None;
    }

    Some(match (id.and_then(find), backend) {
        (Some(icon), _) => glyph(icon, size),
        (None, Some(backend)) => acp(backend_icon, backend, size),
        (None, None) => glyph(native_default(key), size),
    })
}
