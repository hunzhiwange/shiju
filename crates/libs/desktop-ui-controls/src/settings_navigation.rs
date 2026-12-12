#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemTab {
    #[cfg(not(target_arch = "wasm32"))]
    ComputerControl,
    #[cfg(not(target_arch = "wasm32"))]
    Voice,
    Apps,
    #[cfg(not(target_arch = "wasm32"))]
    Auth,
    General,
    Themes,
    Editor,
    ArchivedChats,
    TaskWorkflow,
    TaskLabels,
    TaskReleases,
    TaskModules,
    TaskProperties,
    TaskQuickActions,
    Providers,
    Models,
    Agents,
    Channels,
    Memory,
    Autonomy,
    Security,
    GatewayClient,
    Gateway,
    Observability,
    Proxy,
    Tunnel,
    Hooks,
    WebSearch,
    HttpRequest,
    Browser,
}

impl SystemTab {
    pub fn label(self) -> &'static str {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            SystemTab::Voice => "语音设置",
            #[cfg(not(target_arch = "wasm32"))]
            SystemTab::ComputerControl => "电脑操控",
            SystemTab::Apps => "第三方智能体",
            #[cfg(not(target_arch = "wasm32"))]
            SystemTab::Auth => "授权中心",
            SystemTab::General => "常规设置",
            SystemTab::Themes => "主题",
            SystemTab::Editor => "编辑器",
            SystemTab::ArchivedChats => "已归档的聊天",
            SystemTab::TaskWorkflow => "工作流",
            SystemTab::TaskLabels => "标签",
            SystemTab::TaskModules => "模块",
            SystemTab::TaskReleases => "发布",
            SystemTab::TaskProperties => "属性",
            SystemTab::TaskQuickActions => "快捷操作",
            SystemTab::Providers => "提供商",
            SystemTab::Models => "模型",
            SystemTab::Agents => "对话流",
            SystemTab::Channels => "通道配置",
            SystemTab::Memory => "记忆配置",
            SystemTab::Autonomy => "执行权限",
            SystemTab::Security => "安全配置",
            SystemTab::GatewayClient => "客服端网关",
            SystemTab::Gateway => "服务端网关",
            SystemTab::Observability => "可观测性",
            SystemTab::Proxy => "代理配置",
            SystemTab::Tunnel => "隧道配置",
            SystemTab::Hooks => "钩子配置",
            SystemTab::WebSearch => "网络配置",
            SystemTab::HttpRequest => "网络请求配置",
            SystemTab::Browser => "浏览器配置",
        }
    }
    pub fn all() -> impl Iterator<Item = SystemTab> {
        GROUPS.iter().flat_map(|(_, tabs)| tabs.iter().copied())
    }
}

pub fn is_network_tab(tab: SystemTab) -> bool {
    matches!(
        tab,
        SystemTab::WebSearch
            | SystemTab::HttpRequest
            | SystemTab::Browser
            | SystemTab::Proxy
            | SystemTab::Tunnel
    )
}

impl std::fmt::Display for SystemTab {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

pub fn system_tab_keywords(tab: SystemTab) -> &'static [&'static str] {
    match tab {
        #[cfg(not(target_arch = "wasm32"))]
        SystemTab::Voice => &["voice", "microphone", "dictation", "语音", "听写", "音色"],
        SystemTab::Apps => &["apps", "应用", "安装", "catalog", "第三方智能体", "third-party agents", "cc-switch"],
        #[cfg(not(target_arch = "wasm32"))]
        SystemTab::Auth => &["auth", "accounts", "账号", "授权", "凭据", "第三方智能体", "third-party agents", "cc-switch"],
        SystemTab::General => &["general", "app", "basic", "基础", "themes", "主题"],
        SystemTab::Themes => {
            &["themes", "gallery", "palette", "custom", "builtin", "画廊", "配色", "色板"]
        }
        SystemTab::Editor => &["editor", "code", "编辑", "主题与显示", "字体大小", "行高"],
        SystemTab::TaskWorkflow => &[
            "workflow",
            "task workflow",
            "lifecycle",
            "任务与工作流",
            "任务工作流",
            "任务编排",
            "生命周期",
        ],
        SystemTab::TaskLabels => &["task labels", "任务标签"],
        SystemTab::TaskModules => &["task modules", "任务模块"],
        SystemTab::TaskReleases => &["task releases", "发布版本"],
        SystemTab::TaskProperties => &["task properties", "任务属性"],
        SystemTab::TaskQuickActions => &["task quick actions", "任务快捷操作"],
        SystemTab::ArchivedChats => &["archived", "chats", "归档", "聊天", "历史项目"],
        SystemTab::Providers => {
            &["providers", "api key", "model", "模型", "密钥", "base url", "catalog"]
        }
        SystemTab::Models => &["models", "llm", "ai", "provider"],
        SystemTab::Agents => &["conversation flow", "dialogue flow", "对话流"],
        SystemTab::Channels => &["channels", "message", "通道"],
        SystemTab::Memory => &["memory", "记忆"],
        SystemTab::Autonomy => &["autonomy", "agent run", "自治"],
        SystemTab::Security => &["security", "policy", "安全"],
        SystemTab::GatewayClient => &["gateway client", "connection", "客户端"],
        SystemTab::Gateway => &["gateway server", "api", "服务端"],
        SystemTab::Observability => &["observability", "log", "monitor", "OTel", "trace"],
        SystemTab::Proxy => &["proxy", "代理", "HTTP", "HTTPS", "ALL_PROXY", "NO_PROXY"],
        SystemTab::Tunnel => &["tunnel", "public gateway", "tailscale", "funnel", "tailnet"],
        SystemTab::Hooks => &["hooks", "tool", "command", "钩子"],
        SystemTab::WebSearch => &["network", "网络"],
        SystemTab::HttpRequest => &["http request", "network request"],
        SystemTab::Browser => &["browser", "computer use"],
        #[cfg(not(target_arch = "wasm32"))]
        SystemTab::ComputerControl => {
            &["computer control", "电脑操控", "任意应用", "锁屏", "授权"]
        }
    }
}

pub const GROUPS: &[(&str, &[SystemTab])] = {
    use SystemTab::*;
    &[
        (
            "应用与项目",
            &[
                General,
                #[cfg(not(target_arch = "wasm32"))]
                ComputerControl,
                #[cfg(not(target_arch = "wasm32"))]
                Voice,
                ArchivedChats,
            ],
        ),
        (
            "任务与工作流",
            &[TaskWorkflow, TaskLabels, TaskReleases, TaskModules, TaskProperties, TaskQuickActions],
        ),
        ("模型与对话流", &[Models, Providers, Agents, Memory]),
        ("网络与集成", &[GatewayClient, Gateway, WebSearch]),
        ("运行与安全", &[Security, Autonomy, Hooks, Observability]),
    ]
};
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GeneralSettingsTab {
    #[default]
    Interface,
    Terminal,
    Editor,
    Themes,
    Companion,
}

#[cfg(test)]
#[path = "settings_navigation_tests.rs"]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentManagementPage {
    Agents,
    Acp,
    Mcp,
    Plugins,
    Channels,
}

impl AgentManagementPage {
    pub const ALL: [Self; 5] = [Self::Agents, Self::Acp, Self::Mcp, Self::Plugins, Self::Channels];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Agents => "智能体",
            Self::Acp => "ACP",
            Self::Mcp => "MCP",
            Self::Plugins => "插件",
            Self::Channels => "通道",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ThirdPartyPage {
    AppsCatalog,
    #[default]
    Agents,
    Mcp,
    Skills,
    Sessions,
    Authorization,
}

impl ThirdPartyPage {
    pub const ALL: &'static [(Self, &'static str)] = &[
        (Self::AppsCatalog, "应用"), (Self::Agents, "智能体管理"), (Self::Mcp, "MCP"), (Self::Skills, "技能"),
        (Self::Sessions, "会话"), (Self::Authorization, "授权中心"),
    ];
}
