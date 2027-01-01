use iced::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatSkinKind {
    Wechat,
    Qq2009,
    WindowsXpClassic,
}

pub fn chat_skin_kind(theme: &Theme) -> Option<ChatSkinKind> {
    let name = theme.to_string();
    if name.starts_with("微信") || name.starts_with("WeChat") {
        Some(ChatSkinKind::Wechat)
    } else if name.starts_with("QQ 2009") {
        Some(ChatSkinKind::Qq2009)
    } else if name.starts_with("Windows XP 经典") || name.starts_with("Windows XP Classic") {
        Some(ChatSkinKind::WindowsXpClassic)
    } else {
        None
    }
}
