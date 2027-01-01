use crate::help::{settings_hover_help_label, settings_group_heading_with_help};

use super::shared::{card_description, is_dark_theme, with_card_tooltip};
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style,
    settings_muted_text_style, settings_panel_style, settings_segment_button_style,
    settings_value_badge,
};
use desktop_i18n::{I18n, settings_extensions::text as tr};
use crate::message::{AgentsMessage, Event as Message};
use crate::state::{
    AGENT_TOOLS_BUILTIN_TAB, AGENT_TOOLS_OPTIONAL_TAB, DelegateAgentSettingsEntry,
};

use iced::widget::{button, column, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};
use config_tools::is_builtin_required_tool_id;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolGroup {
    Files,
    Search,
    Knowledge,
    Notes,
    Execute,
    Web,
    Collaboration,
    Integration,
    Other,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolMeta {
    pub name: &'static str,
    pub description: &'static str,
    pub group: ToolGroup,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolGroupMeta {
    pub group: ToolGroup,
    pub label: &'static str,
    pub description: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub struct ToolPresetMeta {
    pub key: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

pub fn tool_card_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
    is_selected: bool,
) -> iced::widget::button::Style {
    let panel_style = settings_panel_style(theme);
    let segment_style = settings_segment_button_style(theme, status, is_selected);
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    let background = if is_selected {
        segment_style.background
    } else {
        match status {
            iced::widget::button::Status::Hovered => Some(Background::Color(if is_dark {
                palette.background.weak.color.scale_alpha(0.30)
            } else {
                Color::WHITE.scale_alpha(0.88)
            })),
            iced::widget::button::Status::Pressed => Some(Background::Color(if is_dark {
                palette.background.strong.color.scale_alpha(0.82)
            } else {
                palette.background.weak.color.scale_alpha(0.92)
            })),
            _ => panel_style.background,
        }
    };

    let border_color = if is_selected {
        segment_style.border.color
    } else if is_dark {
        palette.background.strong.color.scale_alpha(0.78)
    } else {
        panel_style.border.color
    };

    iced::widget::button::Style {
        background,
        text_color: theme.palette().text,
        border: Border { width: 1.0, color: border_color, radius: 16.0.into() },
        ..Default::default()
    }
}

pub fn tool_matches_any(tool_id: &str, candidates: &[&str]) -> bool {
    candidates.contains(&tool_id)
}

pub fn tool_group_meta(group: ToolGroup) -> ToolGroupMeta {
    match group {
        ToolGroup::Files => {
            ToolGroupMeta {
                group, label: "文件", description: "读取、写入和修改工作区文件。"
            }
        }
        ToolGroup::Search => {
            ToolGroupMeta {
                group, label: "搜索", description: "查找文件、文本和代码位置。"
            }
        }
        ToolGroup::Knowledge => ToolGroupMeta {
            group,
            label: "本地知识库",
            description: "检索本地资料，管理知识库和索引。",
        },
        ToolGroup::Notes => ToolGroupMeta {
            group,
            label: "备忘录与便签",
            description: "按用户要求新建备忘录和便签。",
        },
        ToolGroup::Execute => {
            ToolGroupMeta {
                group, label: "执行", description: "运行命令和版本控制操作。"
            }
        }
        ToolGroup::Web => {
            ToolGroupMeta {
                group, label: "联网", description: "浏览页面、联网请求与外部检索。"
            }
        }
        ToolGroup::Collaboration => {
            ToolGroupMeta {
                group, label: "协作", description: "委托子代理、调度计划和任务流转。"
            }
        }
        ToolGroup::Integration => ToolGroupMeta {
            group,
            label: "系统",
            description: "代理路由、集成能力与系统辅助工具。",
        },
        ToolGroup::Other => {
            ToolGroupMeta {
                group, label: "其他", description: "当前未归类的可调用工具。"
            }
        }
    }
}

pub fn tool_group_order() -> [ToolGroup; 9] {
    [
        ToolGroup::Files,
        ToolGroup::Search,
        ToolGroup::Knowledge,
        ToolGroup::Notes,
        ToolGroup::Execute,
        ToolGroup::Web,
        ToolGroup::Collaboration,
        ToolGroup::Integration,
        ToolGroup::Other,
    ]
}

pub fn tool_preset_meta() -> [ToolPresetMeta; 5] {
    [
        ToolPresetMeta {
            key: "full", label: "全部", description: "全部可见工具"
        },
        ToolPresetMeta {
            key: "minimal", label: "最小", description: "只读分析"
        },
        ToolPresetMeta {
            key: "coding",
            label: "编码",
            description: "文件读写与命令执行",
        },
        ToolPresetMeta {
            key: "research",
            label: "研究",
            description: "网页浏览与搜索",
        },
        ToolPresetMeta {
            key: "collab", label: "协作", description: "委托与调度"
        },
    ]
}

pub fn tool_in_preset(tool_id: &str, preset_key: &str) -> bool {
    match preset_key {
        "minimal" => tool_matches_any(
            tool_id,
            &["read", "file_read", "pdf_read", "grep", "glob", "question"],
        ),
        "coding" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &["write", "file_write", "apply_patch", "bash", "shell"],
                )
        }
        "research" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &[
                        "browser",
                        "browser_open",
                        "http_request",
                        "web_fetch",
                        "web_search",
                        "websearch",
                        "web_search_tool",
                        "screenshot",
                    ],
                )
        }
        "collab" => {
            tool_in_preset(tool_id, "minimal")
                || tool_matches_any(
                    tool_id,
                    &[
                        "AgentTool",
                        "create_thread",
                        "fork_thread",
                        "list_threads",
                        "read_thread",
                        "send_message_to_thread",
                        "read_task_board",
                        "manage_task_board",
                        "move_workflow_step",
                        "set_thread_title",
                        "set_thread_pinned",
                        "set_thread_archived",
                        "wait_threads",
                        "schedule",
                        "cron_add",
                        "cron_list",
                        "cron_preview",
                        "cron_remove",
                        "cron_update",
                        "cron_run",
                        "cron_runs",
                        "todoread",
                        "todowrite",
                    ],
                )
        }
        "full" => true,
        _ => false,
    }
}

pub fn preset_tool_count(available_tools: &[String], preset_key: &str) -> usize {
    available_tools.iter().filter(|tool_id| tool_in_preset(tool_id, preset_key)).count()
}

pub fn tools_for_list_tab<'a>(available_tools: &'a [String], tab: &str) -> Vec<&'a str> {
    available_tools
        .iter()
        .map(String::as_str)
        .filter(|tool_id| {
            let is_builtin = is_builtin_required_tool_id(tool_id);
            if tab == AGENT_TOOLS_BUILTIN_TAB { is_builtin } else { !is_builtin }
        })
        .collect()
}

pub fn tool_card_is_locked(tool_id: &str) -> bool {
    is_builtin_required_tool_id(tool_id)
}

pub fn builtin_tool_badge_label() -> &'static str {
    "内置"
}

pub fn tool_card_press_message(
    agent_key: String,
    tool_id: String,
    currently_checked: bool,
    locked: bool,
) -> Option<Message> {
    if locked {
        None
    } else {
        Some(Message::Agents(AgentsMessage::AllowedToolToggled(
            agent_key,
            tool_id,
            !currently_checked,
        )))
    }
}

fn tools_list_tab_button<'a>(
    label: &'a str,
    key: &'a str,
    active_key: &'a str,
) -> Element<'a, Message> {
    let is_active = key == active_key;
    button(text(label).size(14))
        .padding([10, 18])
        .style(move |theme: &Theme, status| settings_segment_button_style(theme, status, is_active))
        .on_press(Message::Agents(AgentsMessage::ToolsListTabSelected(
            key.to_string(),
        )))
        .into()
}

pub fn tool_meta(tool_id: &str) -> ToolMeta {
    match tool_id {
        "read" | "file_read" => ToolMeta {
            name: "读取文件",
            description: "按路径读取文件，返回带行号的内容片段与元数据；支持分页，PDF 会抽取文本。",
            group: ToolGroup::Files,
        },
        "knowledge_list" => ToolMeta {
            name: "列出知识库",
            description: "查看本地知识库及本轮选择状态。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_documents" => ToolMeta {
            name: "列出知识库文档",
            description: "查看所选知识库中的文档名称和标识。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_search" => ToolMeta {
            name: "搜索知识库",
            description: "在所选知识库中检索相关片段。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_read" => ToolMeta {
            name: "读取知识片段",
            description: "读取知识库搜索结果中的指定片段。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_import" => ToolMeta {
            name: "导入知识库资料",
            description: "将草稿或工作区文件导入知识库。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_status" => ToolMeta {
            name: "查看索引状态",
            description: "查询知识库索引任务的进度。",
            group: ToolGroup::Knowledge,
        },
        "knowledge_reindex" => ToolMeta {
            name: "重建知识库索引",
            description: "为指定知识库重新建立索引。",
            group: ToolGroup::Knowledge,
        },
        config_tools::MEMO_CREATE_TOOL_ID => ToolMeta {
            name: "新建备忘录",
            description: "按用户要求新建文字备忘录。",
            group: ToolGroup::Notes,
        },
        config_tools::STICKY_CREATE_TOOL_ID => ToolMeta {
            name: "新建便签",
            description: "按用户要求新建便签。",
            group: ToolGroup::Notes,
        },
        "pdf_read" => ToolMeta {
            name: "读取文档",
            description: "从工作区 PDF 中提取纯文本，可限制返回字符数；纯图片或加密 PDF 可能为空。",
            group: ToolGroup::Files,
        },
        "write" | "file_write" => ToolMeta {
            name: "写入文件",
            description: "向目标路径写入完整内容；已有文件会整体覆盖，通常要求先读取再写入。",
            group: ToolGroup::Files,
        },
        "apply_patch" => ToolMeta {
            name: "补丁编辑",
            description: "按补丁块原子地新增、更新或删除文件，并校验路径、格式和安全策略。",
            group: ToolGroup::Files,
        },
        "grep" => ToolMeta {
            name: "文本搜索",
            description: "用正则快速搜索文件内容，适合先定位命中文件再继续分析。",
            group: ToolGroup::Search,
        },
        "content_search" => ToolMeta {
            name: "内容搜索",
            description: "在工作区内按正则搜索内容，支持返回匹配行、命中文件或计数统计。",
            group: ToolGroup::Search,
        },
        "glob" => ToolMeta {
            name: "文件匹配",
            description: "按 glob 模式匹配文件路径，并按最近修改时间排序返回结果。",
            group: ToolGroup::Search,
        },
        "glob_search" => ToolMeta {
            name: "组合搜索",
            description: "先按 glob 过滤文件，再在命中文件集中继续搜索内容。",
            group: ToolGroup::Search,
        },
        "code_search" | "codesearch" => ToolMeta {
            name: "代码检索",
            description: "调用语义代码搜索服务，返回与查询最相关的代码片段和上下文。",
            group: ToolGroup::Search,
        },
        "bash" | "shell" => ToolMeta {
            name: "命令行",
            description: "在受限工作目录执行 Bash 命令，支持超时、审批和风险控制。",
            group: ToolGroup::Execute,
        },
        "bash_wait" => ToolMeta {
            name: "等待命令",
            description: "等待正在运行的命令，并读取后续输出。",
            group: ToolGroup::Execute,
        },
        "bash_cancel" => ToolMeta {
            name: "停止命令",
            description: "停止当前会话中正在运行的命令及其子进程。",
            group: ToolGroup::Execute,
        },
        "PowerShell" | "powershell" => ToolMeta {
            name: "PowerShell",
            description: "在 Windows 上执行 PowerShell 命令，受工作区与安全策略约束。",
            group: ToolGroup::Execute,
        },
        "process" => ToolMeta {
            name: "后台进程",
            description: "启动长时间运行的后台命令、查看输出并终止进程。",
            group: ToolGroup::Execute,
        },
        "notebook_edit" | "NotebookEdit" => ToolMeta {
            name: "编辑笔记本",
            description: "按 cell 插入、替换或删除已有 .ipynb；编辑前需先用 file_read 读取。",
            group: ToolGroup::Files,
        },
        "browser" | "Browser" => ToolMeta {
            name: "浏览器交互",
            description: "在受控浏览器会话中打开页面、抓取快照、点击、输入、滚动和截图。",
            group: ToolGroup::Web,
        },
        "browser_open" | "BrowserOpen" => ToolMeta {
            name: "打开页面",
            description: "在系统默认浏览器中打开已批准的 HTTPS 链接；不负责 DOM 交互。",
            group: ToolGroup::Web,
        },
        "http_request" => ToolMeta {
            name: "网络请求",
            description: "向外部 API 发起 HTTP 请求，支持 method、headers 和 body，并受域名白名单约束。",
            group: ToolGroup::Web,
        },
        "web_fetch" | "WebFetch" | "webfetch" => ToolMeta {
            name: "网页抓取",
            description: "抓取网页正文并转成 text、markdown 或 html，适合读取页面内容。",
            group: ToolGroup::Web,
        },
        "web_search" | "websearch" | "web_search_tool" | "WebSearch" => ToolMeta {
            name: "联网搜索",
            description: "执行互联网搜索并返回结果摘要，适合找外部资料和线索。",
            group: ToolGroup::Web,
        },
        "AgentTool" => ToolMeta {
            name: "委托子代理",
            description: "把复杂工作交给持久子代理：launch/spawn 并行启动，run 同步等待，status/wait/stop 管理任务与结果。",
            group: ToolGroup::Collaboration,
        },
        "create_thread" => ToolMeta {
            name: "创建任务",
            description: "在当前项目中创建用户可见任务。",
            group: ToolGroup::Collaboration,
        },
        "fork_thread" => ToolMeta {
            name: "分叉任务",
            description: "从当前项目中的可见任务分叉新任务。",
            group: ToolGroup::Collaboration,
        },
        "list_threads" => ToolMeta {
            name: "列出任务",
            description: "列出当前任务发起的可见任务。",
            group: ToolGroup::Collaboration,
        },
        "read_thread" => ToolMeta {
            name: "读取任务",
            description: "读取可见任务的历史输出。",
            group: ToolGroup::Collaboration,
        },
        "send_message_to_thread" => ToolMeta {
            name: "续发任务消息",
            description: "向空闲的可见任务发送消息。",
            group: ToolGroup::Collaboration,
        },
        "read_task_board" => ToolMeta {
            name: "查看任务池",
            description: "读取当前项目的任务、流程和可用智能体。",
            group: ToolGroup::Collaboration,
        },
        "manage_task_board" => ToolMeta {
            name: "管理任务池",
            description: "创建、分派和流转当前项目任务，配置流程交接。",
            group: ToolGroup::Collaboration,
        },
        "move_workflow_step" => ToolMeta {
            name: "流转当前步骤",
            description: "由正在执行的智能体完成或退回自己的任务步骤。",
            group: ToolGroup::Collaboration,
        },
        "set_thread_title" => ToolMeta {
            name: "修改任务标题",
            description: "修改可见任务的标题。",
            group: ToolGroup::Collaboration,
        },
        "set_thread_pinned" => ToolMeta {
            name: "置顶任务",
            description: "设置或取消可见任务的置顶状态。",
            group: ToolGroup::Collaboration,
        },
        "set_thread_archived" => ToolMeta {
            name: "归档任务",
            description: "归档或恢复可见任务。",
            group: ToolGroup::Collaboration,
        },
        "wait_threads" => ToolMeta {
            name: "等待任务",
            description: "等待可见任务的状态变化。",
            group: ToolGroup::Collaboration,
        },
        "delegate" => ToolMeta {
            name: "委托执行",
            description: "把子任务交给专门智能体；默认单次提示，agentic=true 时可带过滤工具循环迭代。",
            group: ToolGroup::Collaboration,
        },
        "schedule" => ToolMeta {
            name: "任务调度",
            description: "创建、列出、暂停、恢复或取消基于 Shell 的计划任务。",
            group: ToolGroup::Collaboration,
        },
        "cron_add" => ToolMeta {
            name: "新增定时任务",
            description: "添加新的 cron 任务，可配置执行表达式、任务类型和投递行为。",
            group: ToolGroup::Collaboration,
        },
        "cron_list" => ToolMeta {
            name: "定时任务列表",
            description: "列出当前所有已配置的 cron 任务。",
            group: ToolGroup::Collaboration,
        },
        "cron_preview" => ToolMeta {
            name: "预览定时任务",
            description: "预览指定规则和有效期内的未来运行时间。",
            group: ToolGroup::Collaboration,
        },
        "cron_remove" => ToolMeta {
            name: "删除定时任务",
            description: "按任务 ID 移除已有 cron 任务。",
            group: ToolGroup::Collaboration,
        },
        "cron_update" => ToolMeta {
            name: "更新定时任务",
            description: "修改已有 cron 任务的配置、表达式或执行内容。",
            group: ToolGroup::Collaboration,
        },
        "cron_run" => ToolMeta {
            name: "执行定时任务",
            description: "立即触发一次已有 cron 任务，方便手动验证。",
            group: ToolGroup::Collaboration,
        },
        "cron_runs" => ToolMeta {
            name: "运行历史",
            description: "查看任务或工作区的运行记录，并按运行 ID 查询保留的输出。",
            group: ToolGroup::Collaboration,
        },
        "todoread" | "TodoRead" => ToolMeta {
            name: "读取任务计划",
            description: "读取当前会话的任务清单与执行状态，返回规范化 JSON。",
            group: ToolGroup::Collaboration,
        },
        "todowrite" | "TodoWrite" => ToolMeta {
            name: "写入任务计划",
            description: "覆盖或合并当前会话任务清单，用于持续更新执行进度。",
            group: ToolGroup::Collaboration,
        },
        "question" | "AskUserQuestion" => ToolMeta {
            name: "用户提问",
            description: "向用户发起澄清问题，支持单选、多选和自定义输入。",
            group: ToolGroup::Collaboration,
        },
        "Sleep" | "sleep" => ToolMeta {
            name: "短暂等待",
            description: "暂停执行一小段时间，适合等待外部状态收敛或短暂退避。",
            group: ToolGroup::Collaboration,
        },
        "SendMessage" | "send_message" => ToolMeta {
            name: "发送 IPC 消息",
            description: "向单个 agent、团队成员或全部在线 agent 发送 IPC 消息。",
            group: ToolGroup::Integration,
        },
        "skill" => ToolMeta {
            name: "加载技能",
            description: "把指定技能内容注入当前上下文，适合临时加载专项工作流或知识。",
            group: ToolGroup::Collaboration,
        },
        "Config" => ToolMeta {
            name: "配置管理",
            description: "读取或调整运行时配置项，用于会话内配置查询与变更。",
            group: ToolGroup::Integration,
        },
        "tool_search" => ToolMeta {
            name: "工具搜索",
            description: "查找当前会话已授权的按需工具，包括 MCP 工具。",
            group: ToolGroup::Integration,
        },
        "screenshot" => ToolMeta {
            name: "屏幕截图",
            description: "截取当前屏幕并返回文件路径及 Base64 PNG 数据。",
            group: ToolGroup::Web,
        },
        config_tools::COMPUTER_CONTROL_TOOL_ID => ToolMeta {
            name: "电脑操控",
            description: "允许识矩观察和操作电脑上的应用",
            group: ToolGroup::Execute,
        },
        "image_asset_read" => ToolMeta {
            name: "重载图像资源",
            description: "按 image_id 请求在下一步模型调用中重新加载已存储图像；不直接返回图像字节。",
            group: ToolGroup::Web,
        },
        "file_edit" | "edit" => ToolMeta {
            name: "编辑文件",
            description: "对已有文件做局部编辑，适合小范围精确修改。",
            group: ToolGroup::Files,
        },
        "lsp" => ToolMeta {
            name: "语义分析",
            description: "实验性语言服务入口，用于文件级语义分析与导航，当前仍在开发中。",
            group: ToolGroup::Integration,
        },
        "McpStatus" | "mcp_status" => ToolMeta {
            name: "MCP 状态",
            description: "读取 MCP server 的启用状态、连接状态、工具数量和认证方法摘要。",
            group: ToolGroup::Integration,
        },
        "RemoteTrigger" | "remote_trigger" => ToolMeta {
            name: "远端触发",
            description: "触发远端任务或环境动作；稳定后端未接入时会显式报错。",
            group: ToolGroup::Integration,
        },
        "McpResource" => ToolMeta {
            name: "MCP 资源",
            description: "列出 MCP 服务器上的资源、资源模板和提示词，读取资源内容或获取提示词。",
            group: ToolGroup::Integration,
        },
        "media_status" => ToolMeta {
            name: "查询媒体任务",
            description: "查看当前会话中一个或多个媒体任务的进度，或等待并获取结果。",
            group: ToolGroup::Other,
        },
        "media_submit" => ToolMeta {
            name: "提交媒体任务",
            description: "提交任务以生成或编辑图片、生成视频或语音、转写音频，或分析图片和视频。",
            group: ToolGroup::Other,
        },
        "invalid" => ToolMeta {
            name: "无效调用",
            description: "工具错误回退入口，用于报告无效或未识别的工具请求。",
            group: ToolGroup::Other,
        },
        "batch" => ToolMeta {
            name: "批处理",
            description: "将多个工具调用打包在一次批处理请求中执行。",
            group: ToolGroup::Integration,
        },
        _ => ToolMeta {
            name: "未分类工具",
            description: "尚未收录该工具的专用说明；请结合下方工具 ID，或在运行时工具实现中查看其 description。",
            group: ToolGroup::Other,
        },
    }
}

pub fn tool_english_name(tool_id: &str) -> String {
    tool_id
        .split(['_', '-'])
        .filter(|segment| !segment.is_empty())
        .map(|segment| {
            let mut chars = segment.chars();
            match chars.next() {
                Some(first) => {
                    let mut word = first.to_uppercase().to_string();
                    word.push_str(chars.as_str());
                    word
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn view<'a>(
    input: Input<'a>,
    entry: &'a DelegateAgentSettingsEntry,
) -> Element<'a, Message> {
    let settings = &input;
    let i18n = I18n::new(input.locale);
    let active_tab = settings.active_tools_list_tab;
    let is_builtin_tab = active_tab == AGENT_TOOLS_BUILTIN_TAB;
    let mut visible_tool_ids = tools_for_list_tab(settings.available_tools, active_tab);
    visible_tool_ids.sort_by_key(|id| *id == "apply_patch");
    let visible_tools: Vec<String> = visible_tool_ids.iter().map(|id| (*id).to_string()).collect();
    let is_selected = |tool_id: &String| entry.tool_selected(tool_id);

    let tools_list: Element<'_, Message> = if settings.available_tools.is_empty() {
        text(tr(input.locale, "暂无可用工具列表"))
            .size(12)
            .style(settings_muted_text_style)
            .into()
    } else {
        let tabs_row = row![
            tools_list_tab_button(
                tr(input.locale, "可选"),
                AGENT_TOOLS_OPTIONAL_TAB,
                active_tab
            ),
            tools_list_tab_button(
                tr(input.locale, "内置"),
                AGENT_TOOLS_BUILTIN_TAB,
                active_tab
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let group_sections = tool_group_order()
            .into_iter()
            .filter_map(|group| {
                let group_meta = tool_group_meta(group);
                let cards = visible_tools
                    .iter()
                    .filter(|tool_id| tool_meta(tool_id).group == group_meta.group)
                    .map(|tool_id| {
                        let locked = is_builtin_tab || tool_card_is_locked(tool_id);
                        let checked = locked || is_selected(tool_id);
                        let agent_key = entry.key.clone();
                        let tool_id = tool_id.clone();
                        let meta = tool_meta(&tool_id);
                        let fallback_name = tool_english_name(&tool_id);
                        let display_name = if meta.name == "未分类工具" {
                            fallback_name
                        } else {
                            tr(input.locale, meta.name).to_string()
                        };

                        let title: Element<'_, Message> = if locked {
                            row![
                                text(display_name)
                                    .size(14)
                                    .font(iced::Font {
                                        weight: iced::font::Weight::Bold,
                                        ..Default::default()
                                    })
                                    .style(move |theme: &Theme| iced::widget::text::Style {
                                        color: Some(theme.palette().text.scale_alpha(0.98)),
                                    }),
                                settings_value_badge(tr(
                                    input.locale,
                                    builtin_tool_badge_label()
                                )),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .into()
                        } else {
                            text(display_name)
                                .size(14)
                                .font(iced::Font {
                                    weight: iced::font::Weight::Bold,
                                    ..Default::default()
                                })
                                .style(move |theme: &Theme| iced::widget::text::Style {
                                    color: Some(theme.palette().text.scale_alpha(if checked {
                                        0.98
                                    } else {
                                        0.94
                                    })),
                                })
                                .into()
                        };

                        let description = tr(input.locale, meta.description);
                        let mut card =
                            button(
                                column![
                                    title,
                                    card_description(description, checked),
                                    text(tool_id.clone()).size(11).style(move |theme: &Theme| {
                                        iced::widget::text::Style {
                                            color: Some(
                                                theme.palette().text.scale_alpha(if checked {
                                                    0.56
                                                } else {
                                                    0.46
                                                }),
                                            ),
                                        }
                                    }),
                                ]
                                .spacing(6)
                                .width(Length::Fill),
                            )
                            .padding([10, 14])
                            .width(Length::Fixed(220.0))
                            .style(move |theme: &Theme, status| {
                                tool_card_button_style(theme, status, checked)
                            });

                        if let Some(message) =
                            tool_card_press_message(agent_key, tool_id, checked, locked)
                        {
                            card = card.on_press(message);
                        }

                        with_card_tooltip(card, description)
                    })
                    .collect::<Vec<Element<'_, Message>>>();

                if cards.is_empty() {
                    None
                } else {
                    let title = tr(input.locale, group_meta.label);
                    let count =
                        desktop_i18n::__!(i18n, "%u 项", cards.len()).expect("valid tool count template");
                    Some(
                        column![
                            settings_hover_help_label(input.help,
                                i18n,
                                input.theme,
                                title,
                                text(title).size(14),
                                tr(input.locale, group_meta.description),
                            )
                            .push(settings_value_badge(count))
                            .wrap(),
                            row(cards).spacing(12).wrap(),
                        ]
                        .spacing(10)
                        .into(),
                    )
                }
            })
            .collect::<Vec<Element<'_, Message>>>();

        let groups = column(group_sections).spacing(16);

        if is_builtin_tab {
            column![tabs_row, groups].spacing(12).into()
        } else {
            let selected_optional = visible_tools
                .iter()
                .filter(|tool_id| is_selected(tool_id))
                .count();

            let preset_row = row(tool_preset_meta()
                .into_iter()
                .map(|preset| {
                    let count = preset_tool_count(&visible_tools, preset.key);
                    let is_useful = count > 0;
                    let agent_key = entry.key.clone();

                    let button = button(
                        column![
                            text(tr(input.locale, preset.label)).size(14),
                            text(
                                desktop_i18n::__!(
                                    desktop_i18n::I18n::new(input.locale),
                                    "%s · %u 项",
                                    tr(input.locale, preset.description),
                                    count
                                )
                                .expect("valid preset count template")
                            )
                            .size(11)
                            .style(settings_muted_text_style),
                        ]
                        .spacing(4),
                    )
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(rounded_action_btn_style);

                    let button = if is_useful {
                        button.on_press(Message::Agents(
                            AgentsMessage::AllowedToolsApplyPreset(
                                agent_key,
                                preset.key.to_string(),
                            ),
                        ))
                    } else {
                        button
                    };

                    button.into()
                })
                .collect::<Vec<Element<'_, Message>>>())
            .width(Length::Fill)
            .spacing(8);

            column![
                tabs_row,
                row![
                    button(text(tr(input.locale, "全选")).size(12))
                        .padding([8, 14])
                        .on_press(Message::Agents(
                            AgentsMessage::AllowedToolsSelectAll(entry.key.clone()),
                        ))
                        .style(rounded_action_btn_style),
                    button(text(tr(input.locale, "反选")).size(12))
                        .padding([8, 14])
                        .on_press(Message::Agents(
                            AgentsMessage::AllowedToolsInvertSelection(entry.key.clone()),
                        ))
                        .style(rounded_action_btn_style),
                    settings_value_badge(
                        desktop_i18n::__!(
                            desktop_i18n::I18n::new(input.locale),
                            "已选 %u/%u",
                            selected_optional,
                            visible_tools.len()
                        )
                        .expect("valid selected tool count template")
                    ),
                ]
                .spacing(10)
                .align_y(Alignment::Center)
                .wrap(),
                settings_group_heading_with_help(input.help,
                    i18n,
                    input.theme,
                    tr(input.locale, "快捷预选"),
                    tr(input.locale, "按当前可用工具自动套用常见权限组合。")
                ),
                preset_row,
                groups,
            ]
            .spacing(12)
            .into()
        }
    };

    column![
        column![
            settings_group_heading_with_help(input.help,
                I18n::new(input.locale),
                input.theme,
                tr(input.locale, "默认工具"),
                tr(input.locale, "选择智能体在每轮对话中默认使用的工具。"),
            ),
            text(tr(input.locale, "其他可用工具可在对话中按需选择。"))
                .size(13)
                .style(settings_muted_text_style),
        ]
        .spacing(6),
        tools_list,
    ]
    .spacing(14)
    .into()
}

pub struct Input<'a> { pub locale: config_ui::DesktopLocale, pub theme: &'a Theme, pub help: crate::help::Renderer, pub available_tools: &'a [String], pub active_tools_list_tab: &'a str }
