//! SVG icons for agent profiles and ACP backends.
use desktop_assets::assets::Icon;
use iced::{Element, Theme};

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
