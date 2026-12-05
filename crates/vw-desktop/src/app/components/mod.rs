//! 桌面 UI 组件的统一导出入口。

/// 提供应用程序版本信息、许可协议和致谢信息的模态对话框。
pub mod about_modal;
pub(crate) mod agent_apps_diagnostics;
#[path = "agent_apps/aggregation_pi.rs"]
pub(crate) mod aggregation_pi;

/// 提供文本动画效果，用于增强用户界面的视觉反馈。
pub mod animated_text;

/// 运行状态动画辅助组件
pub mod status_animation;

#[cfg(not(target_arch = "wasm32"))]
pub mod startup_transition;

/// 小宠物任务提示组件
pub mod task_pet;

/// 核心交互界面，用于用户与 AI 代理之间的对话交互。
/// 支持消息显示、滚动历史、消息格式化等功能。
pub mod chat_panel;

/// 提供代码差异查看、审查意见输入、代码标注等代码审查功能。
pub mod code_review;
#[cfg(test)]
#[path = "code_review_tests.rs"]
mod code_review_tests;

/// 通用颜色选择器组件
pub mod color_picker;

/// 通用数字输入组件
pub mod number_input;

/// SVG path 解析到 Iced canvas path 的轻量 helper
pub mod svg_path;

/// 应用程序的核心编辑器，支持代码编辑、语法高亮、
/// 自动补全等基础编辑功能。
pub mod editor;

/// 展示项目目录结构的树形视图，支持文件浏览、
/// 新建/删除/重命名文件等操作。
pub mod file_tree;

/// 提供版本控制相关功能，包括查看变更、提交、分支管理等 Git 操作界面。
pub mod git_panel;

pub(crate) mod sidebar_divider;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod workbench_sidebar;

/// 为输入框中的 @提及、#标签等特殊语法提供高亮显示。
pub mod input_mention_highlighter;

/// 用户输入界面，支持文本输入、多行编辑、快捷键等功能。
pub mod input_panel;

pub(crate) mod cli_command_help;
/// 引导用户安装和配置命令行工具的模态对话框。
pub mod install_cli_modal;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod install_web_modal;

/// 专门用于编辑 Markdown 文档的编辑器，支持实时预览、
/// Markdown 语法高亮和快捷操作。
pub mod markdown_editor;

/// 提供模型选择面板共用的右侧悬浮提示触发器和覆盖层封装。
pub mod model_hover_tooltip;

/// 提供系统通知的显示、管理和交互功能。
pub mod notification;


/// 提供自动消失的短消息提示，可在各功能模块复用。
pub mod toast;
#[cfg(test)]
#[path = "toast_tests.rs"]
mod toast_tests;

pub mod text_editor_context_menu;

pub mod text_editor_scroll_panel;

/// 提供模态框、下拉菜单、工具提示等覆盖层 UI 元素的基础设施。
pub mod overlays;

/// 提供文件内容预览、渲染结果预览等功能。
pub mod preview_panel;

/// 提供全局搜索、文件内搜索、搜索结果展示等功能。
pub mod search_panel;

#[cfg(test)]
#[path = "search_panel_tests.rs"]
mod search_panel_tests;

/// 系统设置的入口和容器组件，协调各设置子模块。
pub mod system_settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_computer_control;
pub(crate) mod system_settings_archived_chats;
pub mod system_settings_search;
#[cfg(test)]
#[path = "system_settings_search_tests.rs"]
mod system_settings_search_tests;

/// 配置 researcher、coder、reviewer 等委托代理的独立模型与工具权限。
pub mod system_settings_agents;

/// 配置代理的自主决策级别和行为边界。
pub mod system_settings_autonomy;

/// 管理 Agent Client Protocol 后端目录、初始化说明和启用状态。
pub mod system_settings_acp;

/// 管理全局 MCP 服务器配置。
pub mod system_settings_mcp;

/// 各设置面板共用的 UI 组件和工具函数。
pub mod system_settings_common;

/// 为尚未内联实现帮助模态框的系统设置页提供统一帮助入口与文案。
pub mod system_settings_help;

/// 配置 CLI 与多种消息/语音通道的启用状态和参数。
pub mod system_settings_channels;

/// 配置和管理 Cron 定时任务的执行计划。
pub mod system_settings_cron;

/// 配置对话流程、上下文管理、会话持久化等。
pub mod system_settings_dialogue_flow;

/// 系统设置：聊天快捷消息。
pub mod system_settings_quick_messages;

/// 配置编辑器的主题、字体、缩进、快捷键等偏好设置。
pub mod system_settings_editor;

/// 配置嵌入模型的 provider、model 和 dimensions 路由规则。
pub mod system_settings_embedding_routes;

/// 应用程序的常规设置，如语言、主题、启动行为等。
pub mod system_settings_general;

/// 配置 HTTP gateway 的监听地址、配对与安全限流。
pub mod system_settings_gateway;

/// 配置桌面客户端连接哪个网关，以及访问认证参数。
pub mod system_settings_gateway_client;

/// 配置运行时 hooks 总开关和内置钩子行为。
pub mod system_settings_hooks;

/// 配置 AI 模型的参数、上下文长度、响应策略等。
pub mod system_settings_models;

/// 配置消息模式到 Provider / Model 的路由规则。
pub mod system_settings_model_routes;

/// 配置查询分类启用状态和分类规则。
pub mod system_settings_query_classification;

/// 配置日志、指标、追踪等可观测性功能。
pub mod system_settings_observability;

/// 配置持久化存储 provider、连接参数与 TLS 选项。
pub mod system_settings_storage;

/// 管理项目列表、项目配置、工作区设置等。
pub mod system_settings_projects;

/// 配置 AI 服务提供商、API 密钥、端点等。
pub mod system_settings_providers;

/// 配置网络代理、HTTP/SOCKS 代理等网络设置。
pub mod system_settings_proxy;

/// 配置公网暴露网关时使用的 tunnel provider 与凭据。
pub mod system_settings_tunnel;

/// 配置 memory 后端、嵌入参数、缓存与数据库连接选项。
pub mod system_settings_memory;

/// 配置重试策略、超时设置、故障恢复等可靠性参数。
pub mod system_settings_reliability;

/// 配置图像输入数量、大小限制与远程抓取开关。
pub mod system_settings_multimodal;

/// 配置 runtime 类型以及 Docker/WASM 执行环境参数。
pub mod system_settings_runtime;

/// 通过内部标签统一展示网页搜索、HTTP 请求与浏览器配置。
pub mod system_settings_network;

/// 配置 web_search 工具的 provider、凭据、结果数和超时等参数。
pub mod system_settings_web_search;

/// 配置任务调度器、优先级队列、并发控制等。
pub mod system_settings_scheduler;

/// 配置 browser / browser_open 工具、原生后端与 computer-use sidecar。
pub mod system_settings_browser;

/// 配置 http_request 工具的启用状态、白名单域名、超时、响应大小与 User-Agent。
pub mod system_settings_http_request;

/// 配置安全策略、权限控制、敏感数据保护等。
pub mod system_settings_security;

/// 管理和配置代理可使用的技能和工具集。
pub mod system_settings_skills;

/// 展示内置与自定义主题画廊，支持应用与删除自定义主题。
pub mod system_settings_themes;

/// 提供多标签页界面，支持标签切换、关闭、拖拽排序等。
pub mod tab_bar;

/// 提供嵌入式终端功能，支持命令执行和输出显示。
pub mod terminal_panel;


/// 应用程序顶部的工具栏，包含窗口控制、全局操作等。
pub mod top_bar;

pub(crate) mod account_status;
/// 提供按钮、输入框、下拉框等可复用的基础 UI 小部件。
pub mod widgets;

#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_app_panel;

pub(crate) mod system_settings_apps;
pub(crate) mod third_party_resources;
pub(crate) mod third_party_settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_auth;

#[path = "agent_apps/aggregation_omp.rs"]
pub(crate) mod aggregation_omp;
pub(crate) mod app_providers;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod apps_usage_cards;
#[cfg(not(target_arch = "wasm32"))]
#[cfg(all(test, not(target_arch = "wasm32")))]
mod apps_usage_details_tests;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod apps_usage_settings;

pub mod system_settings_companion;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_chat;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod system_settings_voice;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_recordings;

#[path = "agent_apps/aggregation_omo.rs"]
pub(crate) mod aggregation_omo;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_onboarding;



#[cfg(test)]
#[path = "editor_settings_fields_tests.rs"]
mod editor_settings_fields_tests;

mod editor_settings_fields;

#[path = "agent_apps/hermes_dashboard.rs"]
pub(crate) mod hermes_dashboard;

#[path = "agent_apps/hermes_memory.rs"]
pub(crate) mod hermes_memory;

#[path = "agent_apps/openclaw_model.rs"]
pub(crate) mod openclaw_model;

#[path = "agent_apps/openclaw_catalog.rs"]
pub(crate) mod openclaw_catalog;


#[path = "agent_apps/openclaw_defaults.rs"]
pub(crate) mod openclaw_defaults;

#[path = "agent_apps/openclaw_tools.rs"]
pub(crate) mod openclaw_tools;

#[path = "agent_apps/openclaw_env.rs"]
pub(crate) mod openclaw_env;

#[path = "agent_apps/hermes_memory_limits.rs"]
pub(crate) mod hermes_memory_limits;

#[path = "agent_apps/daily_memory.rs"]
pub(crate) mod daily_memory;


#[path = "agent_apps/workspace_files.rs"]
pub(crate) mod workspace_files;


#[path = "project_profiles/selection.rs"]
pub(crate) mod project_profile_selection;

#[path = "agent_apps/external_sessions.rs"]
pub(crate) mod external_sessions;




#[cfg(all(test, not(target_arch="wasm32")))]
#[path="install_cli_modal_tests.rs"]
mod install_cli_modal_tests;
