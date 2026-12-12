#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum IntegrationKind {
    Mcp,
    Skill,
    Plugin,
    Hook,
    Memory,
    Doctor,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IntegrationLoadState {
    Loading,
    Empty,
    Ready,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationAction {
    pub label: String,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationItem {
    pub kind: IntegrationKind,
    pub id: String,
    pub title: String,
    pub detail: String,
    pub source: String,
    pub enabled: bool,
    pub can_toggle: bool,
    pub can_delete: bool,
    pub prompt_prefix: Option<String>,
    pub actions: Vec<IntegrationAction>,
}

impl IntegrationItem {
    pub fn stable_key(&self) -> String {
        format!("{}:{}", self.kind.command_name(), self.id)
    }
}

impl IntegrationKind {
    pub fn command_name(self) -> &'static str {
        match self {
            Self::Mcp => "mcp",
            Self::Skill => "skill",
            Self::Plugin => "plugin",
            Self::Hook => "hook",
            Self::Memory => "memory",
            Self::Doctor => "doctor",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationPanel {
    pub kind: IntegrationKind,
    pub state: IntegrationLoadState,
    pub items: Vec<IntegrationItem>,
    pub selected: usize,
}

impl IntegrationPanel {
    pub fn new(kind: IntegrationKind) -> Self {
        Self {
            kind,
            state: IntegrationLoadState::Loading,
            items: Vec::new(),
            selected: 0,
        }
    }

    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("{:?} · {:?}", self.kind, self.state)];
        lines.extend(self.items.iter().enumerate().map(|(index, item)| {
            let status = if item.enabled {
                "enabled"
            } else {
                "disabled"
            };
            format!(
                "{} {} · {} · {}",
                if index == self.selected { ">" } else { " " },
                item.title,
                status,
                sanitize_integration_text(&item.detail)
            )
        }));
        lines
    }
}

pub fn sanitize_integration_text(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            let normalized = word.to_ascii_lowercase();
            if normalized.contains("token=")
                || normalized.contains("secret=")
                || normalized.contains("authorization=")
            {
                "[redacted]"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
