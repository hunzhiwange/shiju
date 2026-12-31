use super::Icon;
use super::named_icons::{canonical_named_icon_family, named_icon_svg_bytes};
use iced::widget::svg;
use once_cell::sync::Lazy;
use parking_lot::{Mutex, RwLock};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_CUSTOM_SVG_BYTES: usize = 512 * 1024;
const NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IconSlotDescriptor {
    pub slot_key: &'static str,
    pub icon: Icon,
    pub category: &'static str,
    pub label_zh: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IconOverrideEntry {
    Named { family: String, name: String },
    CustomSvgBytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconOverrideDiagnostic {
    pub slot_key: String,
    pub reason: &'static str,
}

#[derive(Debug, Clone, Default)]
pub struct ActiveIconOverrides {
    family: Option<String>,
    slot_handles: HashMap<Icon, svg::Handle>,
}

impl ActiveIconOverrides {
    pub fn new(family: Option<String>, slot_handles: HashMap<Icon, svg::Handle>) -> Self {
        let family = family.and_then(|value| canonical_named_icon_family(&value));
        Self { family, slot_handles }
    }

    pub fn from_entries<S, I>(
        family: Option<&str>,
        entries: I,
    ) -> (Self, Vec<IconOverrideDiagnostic>)
    where
        S: AsRef<str>,
        I: IntoIterator<Item = (S, IconOverrideEntry)>,
    {
        let mut diagnostics = Vec::new();
        let normalized_family = match family.map(str::trim).filter(|value| !value.is_empty()) {
            Some(raw) => match canonical_named_icon_family(raw) {
                Some(canonical) => Some(canonical),
                None => {
                    diagnostics.push(IconOverrideDiagnostic {
                        slot_key: "family".to_string(),
                        reason: "invalid icon family",
                    });
                    None
                }
            },
            None => None,
        };

        let mut slot_handles = HashMap::new();
        for (slot_key, entry) in entries {
            let key = slot_key.as_ref().trim();
            let Some(icon) = icon_for_slot_key(key) else {
                diagnostics.push(IconOverrideDiagnostic {
                    slot_key: key.to_string(),
                    reason: "unknown icon slot key",
                });
                continue;
            };

            match entry {
                IconOverrideEntry::Named { family, name } => {
                    if let Some(handle) = get_named_icon_svg(&family, &name) {
                        slot_handles.insert(icon, handle);
                    } else {
                        diagnostics.push(IconOverrideDiagnostic {
                            slot_key: key.to_string(),
                            reason: "named icon not found",
                        });
                    }
                }
                IconOverrideEntry::CustomSvgBytes(bytes) => {
                    if let Err(reason) = validate_custom_svg_bytes(&bytes) {
                        diagnostics
                            .push(IconOverrideDiagnostic { slot_key: key.to_string(), reason });
                    } else {
                        slot_handles.insert(icon, svg::Handle::from_memory(bytes));
                    }
                }
            }
        }

        (Self { family: normalized_family, slot_handles }, diagnostics)
    }

    pub fn family(&self) -> Option<&str> {
        self.family.as_deref()
    }

    pub fn slot_handles(&self) -> &HashMap<Icon, svg::Handle> {
        &self.slot_handles
    }

    pub fn is_empty(&self) -> bool {
        self.family.is_none() && self.slot_handles.is_empty()
    }

    pub(crate) fn has_effective_overrides(&self) -> bool {
        !self.slot_handles.is_empty()
            || self.family.as_deref().is_some_and(has_family_icon_overrides)
    }

    pub fn resolve(&self, icon: Icon) -> Option<svg::Handle> {
        if let Some(handle) = self.slot_handles.get(&icon) {
            return Some(handle.clone());
        }
        let family = self.family.as_deref()?;
        resolve_canonical_family_icon_handle(family, icon)
    }
}

pub const ICON_SLOT_CATALOG: &[IconSlotDescriptor] = &[
    // 顶栏与导航
    IconSlotDescriptor {
        slot_key: "nav.home",
        icon: Icon::Home,
        category: "navigation",
        label_zh: "首页",
    },
    IconSlotDescriptor {
        slot_key: "nav.back",
        icon: Icon::Back,
        category: "navigation",
        label_zh: "返回",
    },
    IconSlotDescriptor {
        slot_key: "nav.arrow_left",
        icon: Icon::ArrowLeft,
        category: "navigation",
        label_zh: "向左箭头",
    },
    IconSlotDescriptor {
        slot_key: "nav.arrow_right",
        icon: Icon::ArrowRight,
        category: "navigation",
        label_zh: "向右箭头",
    },
    IconSlotDescriptor {
        slot_key: "nav.chevron_left",
        icon: Icon::ChevronLeft,
        category: "navigation",
        label_zh: "向左展开",
    },
    IconSlotDescriptor {
        slot_key: "nav.chevron_right",
        icon: Icon::ChevronRight,
        category: "navigation",
        label_zh: "向右展开",
    },
    IconSlotDescriptor {
        slot_key: "nav.chevron_up",
        icon: Icon::ChevronUp,
        category: "navigation",
        label_zh: "向上折叠",
    },
    IconSlotDescriptor {
        slot_key: "nav.chevron_down",
        icon: Icon::ChevronDown,
        category: "navigation",
        label_zh: "向下展开",
    },
    IconSlotDescriptor {
        slot_key: "nav.notifications",
        icon: Icon::Bell,
        category: "navigation",
        label_zh: "通知中心",
    },
    IconSlotDescriptor {
        slot_key: "nav.globe",
        icon: Icon::Globe,
        category: "navigation",
        label_zh: "网络与浏览",
    },
    IconSlotDescriptor {
        slot_key: "nav.fullscreen",
        icon: Icon::Fullscreen,
        category: "navigation",
        label_zh: "进入全屏",
    },
    IconSlotDescriptor {
        slot_key: "nav.fullscreen_exit",
        icon: Icon::FullscreenExit,
        category: "navigation",
        label_zh: "退出全屏",
    },
    // 侧边栏与布局
    IconSlotDescriptor {
        slot_key: "sidebar.collapse",
        icon: Icon::LayoutSidebar,
        category: "sidebar",
        label_zh: "左侧边栏",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.reverse",
        icon: Icon::LayoutSidebarReverse,
        category: "sidebar",
        label_zh: "右侧边栏",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.columns",
        icon: Icon::Columns,
        category: "sidebar",
        label_zh: "分栏布局",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.grid",
        icon: Icon::Grid1x2,
        category: "sidebar",
        label_zh: "视图网格",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.new_item",
        icon: Icon::Plus,
        category: "sidebar",
        label_zh: "新建",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.archive",
        icon: Icon::Archive,
        category: "sidebar",
        label_zh: "归档",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.pin",
        icon: Icon::PinAngleFill,
        category: "sidebar",
        label_zh: "置顶",
    },
    IconSlotDescriptor {
        slot_key: "sidebar.star",
        icon: Icon::Star,
        category: "sidebar",
        label_zh: "收藏",
    },
    // 聊天与会话
    IconSlotDescriptor {
        slot_key: "chat.message",
        icon: Icon::ChatTextFill,
        category: "chat",
        label_zh: "对话会话",
    },
    IconSlotDescriptor {
        slot_key: "chat.assistant",
        icon: Icon::Robot,
        category: "chat",
        label_zh: "智能体助手",
    },
    IconSlotDescriptor {
        slot_key: "chat.user",
        icon: Icon::Person,
        category: "chat",
        label_zh: "用户",
    },
    IconSlotDescriptor {
        slot_key: "chat.user_avatar",
        icon: Icon::PersonCircle,
        category: "chat",
        label_zh: "个人资料",
    },
    IconSlotDescriptor {
        slot_key: "chat.copy",
        icon: Icon::Copy,
        category: "chat",
        label_zh: "复制内容",
    },
    IconSlotDescriptor {
        slot_key: "chat.clipboard",
        icon: Icon::Clipboard,
        category: "chat",
        label_zh: "剪贴板",
    },
    IconSlotDescriptor {
        slot_key: "chat.edit",
        icon: Icon::Pencil,
        category: "chat",
        label_zh: "编辑消息",
    },
    IconSlotDescriptor {
        slot_key: "chat.edit_note",
        icon: Icon::PencilSquare,
        category: "chat",
        label_zh: "快速编辑",
    },
    IconSlotDescriptor {
        slot_key: "chat.history",
        icon: Icon::Clock,
        category: "chat",
        label_zh: "历史记录",
    },
    IconSlotDescriptor {
        slot_key: "chat.calendar",
        icon: Icon::Calendar,
        category: "chat",
        label_zh: "日程时间",
    },
    // 输入框工具栏
    IconSlotDescriptor {
        slot_key: "composer.send",
        icon: Icon::ArrowUp,
        category: "composer",
        label_zh: "发送消息",
    },
    IconSlotDescriptor {
        slot_key: "composer.scroll_down",
        icon: Icon::ArrowDown,
        category: "composer",
        label_zh: "回到底部",
    },
    IconSlotDescriptor {
        slot_key: "composer.stop",
        icon: Icon::PauseCircle,
        category: "composer",
        label_zh: "暂停或停止",
    },
    IconSlotDescriptor {
        slot_key: "composer.attach",
        icon: Icon::Paperclip,
        category: "composer",
        label_zh: "添加附件",
    },
    IconSlotDescriptor {
        slot_key: "composer.voice",
        icon: Icon::Microphone,
        category: "composer",
        label_zh: "语音输入",
    },
    IconSlotDescriptor {
        slot_key: "composer.image",
        icon: Icon::Image,
        category: "composer",
        label_zh: "添加图片",
    },
    IconSlotDescriptor {
        slot_key: "composer.model",
        icon: Icon::Sliders,
        category: "composer",
        label_zh: "模型与参数",
    },
    IconSlotDescriptor {
        slot_key: "composer.play",
        icon: Icon::Play,
        category: "composer",
        label_zh: "运行执行",
    },
    IconSlotDescriptor {
        slot_key: "composer.upload",
        icon: Icon::CloudUpload,
        category: "composer",
        label_zh: "上传文件",
    },
    IconSlotDescriptor {
        slot_key: "composer.download",
        icon: Icon::Download,
        category: "composer",
        label_zh: "下载保存",
    },
    // 文件树与开发工具
    IconSlotDescriptor {
        slot_key: "files.folder",
        icon: Icon::FolderClosed,
        category: "files",
        label_zh: "文件夹",
    },
    IconSlotDescriptor {
        slot_key: "files.folder_open",
        icon: Icon::FolderOpen,
        category: "files",
        label_zh: "展开文件夹",
    },
    IconSlotDescriptor {
        slot_key: "files.file",
        icon: Icon::File,
        category: "files",
        label_zh: "通用文件",
    },
    IconSlotDescriptor {
        slot_key: "files.file_text",
        icon: Icon::FileText,
        category: "files",
        label_zh: "文本文件",
    },
    IconSlotDescriptor {
        slot_key: "files.file_new",
        icon: Icon::FileEarmarkPlus,
        category: "files",
        label_zh: "新建文件",
    },
    IconSlotDescriptor {
        slot_key: "files.code",
        icon: Icon::Code,
        category: "files",
        label_zh: "代码视图",
    },
    IconSlotDescriptor {
        slot_key: "files.terminal",
        icon: Icon::Terminal,
        category: "files",
        label_zh: "终端",
    },
    IconSlotDescriptor {
        slot_key: "files.git_branch",
        icon: Icon::GitBranch,
        category: "files",
        label_zh: "Git 分支",
    },
    IconSlotDescriptor {
        slot_key: "files.monitor",
        icon: Icon::Monitor,
        category: "files",
        label_zh: "预览桌面",
    },
    // 设置与主题
    IconSlotDescriptor {
        slot_key: "settings.general",
        icon: Icon::Gear,
        category: "settings",
        label_zh: "系统设置",
    },
    IconSlotDescriptor {
        slot_key: "settings.appearance",
        icon: Icon::Palette,
        category: "settings",
        label_zh: "外观与主题",
    },
    IconSlotDescriptor {
        slot_key: "settings.tools",
        icon: Icon::Wrench,
        category: "settings",
        label_zh: "工具与插件",
    },
    IconSlotDescriptor {
        slot_key: "settings.security",
        icon: Icon::ShieldLock,
        category: "settings",
        label_zh: "安全与权限",
    },
    IconSlotDescriptor {
        slot_key: "settings.network",
        icon: Icon::HddNetwork,
        category: "settings",
        label_zh: "网络与节点",
    },
    IconSlotDescriptor {
        slot_key: "settings.help",
        icon: Icon::QuestionCircle,
        category: "settings",
        label_zh: "帮助说明",
    },
    IconSlotDescriptor {
        slot_key: "settings.box",
        icon: Icon::Box,
        category: "settings",
        label_zh: "插件包",
    },
    // 通用与弹窗操作
    IconSlotDescriptor {
        slot_key: "actions.close",
        icon: Icon::X,
        category: "actions",
        label_zh: "关闭",
    },
    IconSlotDescriptor {
        slot_key: "actions.close_circle",
        icon: Icon::XCircle,
        category: "actions",
        label_zh: "清除或取消",
    },
    IconSlotDescriptor {
        slot_key: "actions.search",
        icon: Icon::Search,
        category: "actions",
        label_zh: "搜索",
    },
    IconSlotDescriptor {
        slot_key: "actions.refresh",
        icon: Icon::ArrowClockwise,
        category: "actions",
        label_zh: "刷新",
    },
    IconSlotDescriptor {
        slot_key: "actions.undo",
        icon: Icon::ArrowCounterClockwise,
        category: "actions",
        label_zh: "撤销",
    },
    IconSlotDescriptor {
        slot_key: "actions.sync",
        icon: Icon::ArrowRepeat,
        category: "actions",
        label_zh: "同步重试",
    },
    IconSlotDescriptor {
        slot_key: "actions.save",
        icon: Icon::Save,
        category: "actions",
        label_zh: "保存",
    },
    IconSlotDescriptor {
        slot_key: "actions.delete",
        icon: Icon::Trash,
        category: "actions",
        label_zh: "删除",
    },
    IconSlotDescriptor {
        slot_key: "actions.filter",
        icon: Icon::Funnel,
        category: "actions",
        label_zh: "筛选",
    },
    IconSlotDescriptor {
        slot_key: "actions.check",
        icon: Icon::Check,
        category: "actions",
        label_zh: "确认",
    },
    IconSlotDescriptor {
        slot_key: "actions.check_circle",
        icon: Icon::CheckCircle,
        category: "actions",
        label_zh: "完成状态",
    },
    IconSlotDescriptor {
        slot_key: "actions.eye",
        icon: Icon::Eye,
        category: "actions",
        label_zh: "显示",
    },
    IconSlotDescriptor {
        slot_key: "actions.eye_off",
        icon: Icon::EyeSlash,
        category: "actions",
        label_zh: "隐藏",
    },
    IconSlotDescriptor {
        slot_key: "actions.link",
        icon: Icon::Link,
        category: "actions",
        label_zh: "链接",
    },
    IconSlotDescriptor {
        slot_key: "actions.more_vertical",
        icon: Icon::DotsThreeVertical,
        category: "actions",
        label_zh: "更多操作（竖）",
    },
    IconSlotDescriptor {
        slot_key: "actions.more_horizontal",
        icon: Icon::DotsThreeHorizontal,
        category: "actions",
        label_zh: "更多操作（横）",
    },
];

pub(crate) const FEATHER_ICON_MAP: &[(Icon, &str)] = &[
    (Icon::Home, "home"),
    (Icon::Back, "corner-up-left"),
    (Icon::ArrowLeft, "arrow-left"),
    (Icon::ArrowRight, "arrow-right"),
    (Icon::ArrowUp, "arrow-up"),
    (Icon::ArrowDown, "arrow-down"),
    (Icon::ChevronLeft, "chevron-left"),
    (Icon::ChevronRight, "chevron-right"),
    (Icon::ChevronUp, "chevron-up"),
    (Icon::ChevronDown, "chevron-down"),
    (Icon::Bell, "bell"),
    (Icon::Globe, "globe"),
    (Icon::Fullscreen, "maximize-2"),
    (Icon::FullscreenExit, "minimize-2"),
    (Icon::ArrowsFullscreen, "maximize"),
    (Icon::ArrowsMove, "move"),
    (Icon::LayoutSidebar, "sidebar"),
    (Icon::LayoutSidebarReverse, "layout"),
    (Icon::Columns, "columns"),
    (Icon::Grid1x2, "grid"),
    (Icon::Plus, "plus"),
    (Icon::Archive, "archive"),
    (Icon::PinAngleFill, "bookmark"),
    (Icon::Star, "star"),
    (Icon::ChatTextFill, "message-square"),
    (Icon::Robot, "cpu"),
    (Icon::Person, "user"),
    (Icon::PersonCircle, "user-check"),
    (Icon::Copy, "copy"),
    (Icon::Clipboard, "clipboard"),
    (Icon::Pencil, "edit-2"),
    (Icon::PencilSquare, "edit"),
    (Icon::Pen, "pen-tool"),
    (Icon::Clock, "clock"),
    (Icon::Calendar, "calendar"),
    (Icon::PauseCircle, "pause-circle"),
    (Icon::Paperclip, "paperclip"),
    (Icon::Microphone, "mic"),
    (Icon::Image, "image"),
    (Icon::CameraVideo, "video"),
    (Icon::Film, "film"),
    (Icon::Soundwave, "activity"),
    (Icon::Sliders, "sliders"),
    (Icon::Play, "play"),
    (Icon::CloudUpload, "upload-cloud"),
    (Icon::CloudDownload, "download-cloud"),
    (Icon::Download, "download"),
    (Icon::FolderClosed, "folder"),
    (Icon::File, "file"),
    (Icon::FileText, "file-text"),
    (Icon::FileEarmarkPlus, "file-plus"),
    (Icon::Code, "code"),
    (Icon::Terminal, "terminal"),
    (Icon::GitBranch, "git-branch"),
    (Icon::Monitor, "monitor"),
    (Icon::Gear, "settings"),
    (Icon::Palette, "layers"),
    (Icon::Wrench, "tool"),
    (Icon::ShieldLock, "shield"),
    (Icon::HddNetwork, "server"),
    (Icon::QuestionCircle, "help-circle"),
    (Icon::Box, "package"),
    (Icon::X, "x"),
    (Icon::XCircle, "x-circle"),
    (Icon::Search, "search"),
    (Icon::ArrowClockwise, "refresh-cw"),
    (Icon::ArrowCounterClockwise, "rotate-ccw"),
    (Icon::ArrowRepeat, "repeat"),
    (Icon::Save, "save"),
    (Icon::Trash, "trash-2"),
    (Icon::Funnel, "filter"),
    (Icon::Check, "check"),
    (Icon::CheckCircle, "check-circle"),
    (Icon::CheckSquare, "check-square"),
    (Icon::Eye, "eye"),
    (Icon::EyeSlash, "eye-off"),
    (Icon::Link, "link"),
    (Icon::Link45Deg, "link-2"),
    (Icon::DotsThreeVertical, "more-vertical"),
    (Icon::DotsThreeHorizontal, "more-horizontal"),
    (Icon::Scissors, "scissors"),
    (Icon::ListUl, "list"),
    (Icon::Table, "table"),
    (Icon::TypeBold, "bold"),
    (Icon::TypeItalic, "italic"),
    (Icon::TypeUnderline, "underline"),
    (Icon::TextLeft, "align-left"),
    (Icon::TextCenter, "align-center"),
    (Icon::TextRight, "align-right"),
    (Icon::EmojiSmile, "smile"),
    (Icon::BarChartFill, "bar-chart-2"),
    (Icon::Journals, "book-open"),
    (Icon::Type, "type"),
    (Icon::Square, "square"),
    (Icon::Circle, "circle"),
    (Icon::Triangle, "triangle"),
    (Icon::Hexagon, "hexagon"),
    (Icon::Cursor, "mouse-pointer"),
];

pub(crate) const SHIJU_GLASS_BOOTSTRAP_OVERRIDES: &[(Icon, &str)] = &[
    (Icon::Robot, "robot"),
    (Icon::Palette, "palette"),
    (Icon::FolderOpen, "folder2-open"),
    (Icon::LayoutSidebarReverse, "layout-sidebar-reverse"),
    (Icon::PinAngleFill, "pin-angle"),
    (Icon::HddNetwork, "hdd-network"),
    (Icon::PersonCircle, "person-circle"),
    (Icon::ClipboardCheck, "clipboard-check"),
    (Icon::FileDiff, "file-diff"),
    (Icon::Keyboard, "keyboard"),
];

static ICON_TO_SLOT_KEY: Lazy<HashMap<Icon, &'static str>> =
    Lazy::new(|| ICON_SLOT_CATALOG.iter().map(|entry| (entry.icon, entry.slot_key)).collect());

static SLOT_KEY_TO_ICON: Lazy<HashMap<&'static str, Icon>> =
    Lazy::new(|| ICON_SLOT_CATALOG.iter().map(|entry| (entry.slot_key, entry.icon)).collect());

static FEATHER_HANDLES: Lazy<HashMap<Icon, svg::Handle>> = Lazy::new(|| {
    let mut map = HashMap::with_capacity(FEATHER_ICON_MAP.len());
    for &(icon, name) in FEATHER_ICON_MAP {
        if let Some(bytes) = named_icon_svg_bytes("feather", name, None) {
            map.insert(icon, svg::Handle::from_memory(bytes));
        }
    }
    map
});

static SHIJU_GLASS_HANDLES: Lazy<HashMap<Icon, svg::Handle>> = Lazy::new(|| {
    let mut map = FEATHER_HANDLES.clone();
    for &(icon, name) in SHIJU_GLASS_BOOTSTRAP_OVERRIDES {
        if let Some(bytes) = named_icon_svg_bytes("bootstrap", name, None) {
            map.insert(icon, svg::Handle::from_memory(bytes));
        }
    }
    map
});

struct BoundedSvgHandleCache {
    entries: HashMap<(usize, usize), svg::Handle>,
    order: VecDeque<(usize, usize)>,
    max_entries: usize,
}

impl BoundedSvgHandleCache {
    fn new(max_entries: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), max_entries }
    }

    fn get(&self, key: &(usize, usize)) -> Option<svg::Handle> {
        self.entries.get(key).cloned()
    }

    fn insert(&mut self, key: (usize, usize), handle: svg::Handle) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key, handle);
            return;
        }
        while self.entries.len() >= self.max_entries {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                self.entries.clear();
                break;
            }
        }
        self.order.push_back(key);
        self.entries.insert(key, handle);
    }
}

static NAMED_SVG_HANDLES: Lazy<Mutex<BoundedSvgHandleCache>> =
    Lazy::new(|| Mutex::new(BoundedSvgHandleCache::new(NAMED_SVG_HANDLE_CACHE_MAX_ENTRIES)));

static HAS_ICON_OVERRIDES: AtomicBool = AtomicBool::new(false);

static ACTIVE_ICON_OVERRIDES: Lazy<RwLock<Arc<ActiveIconOverrides>>> =
    Lazy::new(|| RwLock::new(Arc::new(ActiveIconOverrides::default())));

pub fn all_customizable_icon_slots() -> &'static [IconSlotDescriptor] {
    ICON_SLOT_CATALOG
}

pub fn icon_slot_key(icon: Icon) -> Option<&'static str> {
    ICON_TO_SLOT_KEY.get(&icon).copied()
}

pub fn icon_for_slot_key(slot_key: &str) -> Option<Icon> {
    SLOT_KEY_TO_ICON.get(slot_key.trim()).copied()
}

pub fn validate_custom_svg_bytes(bytes: &[u8]) -> Result<(), &'static str> {
    if bytes.is_empty() {
        return Err("svg payload is empty");
    }
    if bytes.len() > MAX_CUSTOM_SVG_BYTES {
        return Err("svg payload exceeds 512KB limit");
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "svg payload must be valid UTF-8")?;
    let lower = text.to_ascii_lowercase();
    if !contains_svg_tag(&lower) {
        return Err("svg payload must contain an <svg> element");
    }
    if lower.contains("<script")
        || lower.contains("</script")
        || lower.contains("javascript:")
        || lower.contains("vbscript:")
        || lower.contains("<foreignobject")
        || contains_inline_event_handler(&lower)
    {
        return Err("svg payload contains forbidden script or event handler");
    }
    Ok(())
}

fn contains_svg_tag(lower: &str) -> bool {
    let mut rest = lower;
    while let Some(pos) = rest.find("<svg") {
        let after = &rest[pos + 4..];
        if after
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/'))
        {
            return true;
        }
        rest = after;
    }
    false
}

fn contains_inline_event_handler(lower: &str) -> bool {
    let bytes = lower.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i + 3 < len {
        let preceded_by_delim = i > 0
            && (bytes[i - 1].is_ascii_whitespace() || matches!(bytes[i - 1], b'/' | b'"' | b'\''));
        if preceded_by_delim && bytes[i] == b'o' && bytes[i + 1] == b'n' {
            let mut j = i + 2;
            let name_start = j;
            while j < len && bytes[j].is_ascii_lowercase() {
                j += 1;
            }
            if j > name_start {
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && bytes[j] == b'=' {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub fn get_named_icon_svg(family: &str, name: &str) -> Option<svg::Handle> {
    let bytes = named_icon_svg_bytes(family, name, None)?;
    let key = (bytes.as_ptr() as usize, bytes.len());
    if let Some(handle) = NAMED_SVG_HANDLES.lock().get(&key) {
        return Some(handle);
    }
    let handle = svg::Handle::from_memory(bytes);
    NAMED_SVG_HANDLES.lock().insert(key, handle.clone());
    Some(handle)
}

fn has_family_icon_overrides(canonical_family: &str) -> bool {
    matches!(canonical_family, "feather" | "shiju-glass")
}

fn resolve_canonical_family_icon_handle(canonical_family: &str, icon: Icon) -> Option<svg::Handle> {
    match canonical_family {
        "feather" => FEATHER_HANDLES.get(&icon).cloned(),
        "shiju-glass" => SHIJU_GLASS_HANDLES.get(&icon).cloned(),
        _ => None,
    }
}

pub fn resolve_family_icon_handle(family: &str, icon: Icon) -> Option<svg::Handle> {
    let canonical = canonical_named_icon_family(family)?;
    resolve_canonical_family_icon_handle(&canonical, icon)
}

pub fn set_active_icon_overrides(overrides: ActiveIconOverrides) {
    let has_overrides = overrides.has_effective_overrides();
    let mut guard = ACTIVE_ICON_OVERRIDES.write();
    *guard = Arc::new(overrides);
    HAS_ICON_OVERRIDES.store(has_overrides, Ordering::Release);
}

pub fn clear_active_icon_overrides() {
    let mut guard = ACTIVE_ICON_OVERRIDES.write();
    *guard = Arc::new(ActiveIconOverrides::default());
    HAS_ICON_OVERRIDES.store(false, Ordering::Release);
}

#[cfg(test)]
#[inline]
pub fn has_active_icon_overrides() -> bool {
    HAS_ICON_OVERRIDES.load(Ordering::Acquire)
}

pub fn active_icon_overrides() -> Arc<ActiveIconOverrides> {
    Arc::clone(&ACTIVE_ICON_OVERRIDES.read())
}

#[inline]
pub fn resolve_icon_handle(icon: Icon) -> Option<svg::Handle> {
    if !HAS_ICON_OVERRIDES.load(Ordering::Acquire) {
        return None;
    }
    let overrides = ACTIVE_ICON_OVERRIDES.read();
    if overrides.is_empty() {
        return None;
    }
    overrides.resolve(icon)
}

#[cfg(test)]
static OVERRIDE_TEST_LOCK: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));

#[cfg(test)]
fn named_svg_handle_cache_len() -> usize {
    NAMED_SVG_HANDLES.lock().entries.len()
}

#[cfg(test)]
#[path = "icon_registry_tests.rs"]
mod icon_registry_tests;

#[cfg(test)]
#[path = "icon_perf_tests.rs"]
mod icon_perf_tests;
