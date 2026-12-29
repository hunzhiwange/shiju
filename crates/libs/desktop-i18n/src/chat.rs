use super::I18n;
use runtime_time::zones::{NamedTimeZone, UTC};

pub fn elapsed(i18n: I18n, seconds: u64) -> String {
    if seconds >= 60 {
        i18n.format("%u分 %u秒", &[(seconds / 60).into(), (seconds % 60).into()])
    } else {
        i18n.format("%u秒", &[seconds.into()])
    }
    .expect("valid elapsed template")
}

pub fn relative_time(i18n: I18n, bucket: (u8, u64)) -> String {
    let source = match bucket.0 {
        1 => "%u 分钟前",
        2 => "%u 小时前",
        3 => "%u 天前",
        4 => "%u 个月前",
        5 => "%u 年前",
        _ => return i18n.__("刚刚").to_owned(),
    };
    i18n.format(source, &[bucket.1.into()]).expect("valid relative time template")
}

pub fn trajectory_label(i18n: I18n, label: &str) -> String {
    let source = match label {
        "SYSTEM" => "系统",
        "USER" => "用户",
        "CONTEXT" => "上下文",
        "MODEL" => "模型",
        "TOOL" => "工具",
        "System" => "系统",
        "Context" => "上下文",
        "Assistant" => "助手",
        "Tokens" => "Token 数",
        "Total duration" => "总耗时",
        "Input" => "输入",
        "Message" => "消息",
        "Model" => "模型",
        "System Prompt" => "系统提示词",
        "Tools" => "工具",
        "Summary" => "摘要",
        "Preview" => "预览",
        "Raw" => "原始数据",
        "Source" => "来源",
        "Options" => "选项",
        "Usage" => "用量",
        "Timing" => "计时",
        "Payload" => "请求载荷",
        "Result" => "结果",
        "Schema" => "结构定义",
        "Status" => "状态",
        "Duration" => "耗时",
        "Reasoning" => "推理",
        "Content" => "内容",
        "Tool" => "工具",
        "Call ID" => "调用 ID",
        "Arguments" => "参数",
        "Input tokens" => "输入 Token",
        "Output tokens" => "输出 Token",
        "Cached tokens" => "缓存 Token",
        "Reasoning tokens" => "推理 Token",
        "Started" => "开始时间",
        "Timing source" => "计时来源",
        "No system prompt in this request" => "此请求未记录系统提示词",
        "No tools in this request" => "此请求没有工具",
        "No content" => "没有内容",
        "Source not recorded" => "未记录来源",
        "Options not recorded" => "未记录选项",
        "Usage not recorded" => "未记录用量",
        "No payload captured" => "未捕获请求载荷",
        "No result captured" => "未捕获结果",
        "Schema unavailable" => "结构定义不可用",
        "This tab is not available for this record" => "此记录不支持该选项卡",
        "Raw payload not recorded" => "未记录原始载荷",
        "Completed" => "已完成",
        "Running" => "运行中",
        "Session timestamps" => "会话时间戳",
        "Not available" => "不可用",
        "Not recorded" => "未记录",
        "Unknown" => "未知",
        "User" => "用户",
        _ => {
            if let Some(tool) = label.strip_prefix("Tool · ") {
                return i18n.format("工具 · %s", &[tool.into()]).expect("valid tool source");
            }
            return label.to_string();
        }
    };
    i18n.__(source).to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExploreCounts {
    pub reads: usize,
    pub searches: usize,
    pub listings: usize,
    pub others: usize,
}
impl ExploreCounts {
    pub fn render(self, i18n: I18n) -> String {
        let mut parts = Vec::new();
        for (source, count) in [
            ("%u 次读取", self.reads),
            ("%u 次搜索", self.searches),
            ("%u 次列出", self.listings),
            ("%u 次其他", self.others),
        ] {
            if count > 0 {
                parts.push(
                    i18n.format(source, &[count.into()]).expect("valid exploration count template"),
                );
            }
        }
        if parts.is_empty() {
            i18n.__("暂无").to_string()
        } else {
            parts.into_iter().reduce(|left, right| format!("{left}，{right}")).unwrap_or_default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageMeta {
    Model { model: String, time_ms: Option<u64> },
    Time(u64),
    TaskSource,
}
impl MessageMeta {
    pub fn render(&self, i18n: I18n) -> String {
        self.render_in_timezone(i18n, UTC)
    }

    pub fn render_in_timezone(&self, i18n: I18n, timezone: NamedTimeZone) -> String {
        let render_time = |timestamp| {
            let time = crate::chat_time::format_chat_time_label_in_timezone(timestamp, timezone);
            if time == "刚刚" { i18n.__("刚刚").to_string() } else { time }
        };
        match self {
            Self::TaskSource => {
                i18n.__(session_text::TASK_SESSION_SOURCE_DISPLAY_LABEL).to_string()
            }
            Self::Model { model, time_ms: None } => model.clone(),
            Self::Model { model, time_ms: Some(timestamp) } => {
                format!("{model} · {}", render_time(*timestamp))
            }
            Self::Time(timestamp) => render_time(*timestamp),
        }
    }
    pub fn cached_bytes(&self) -> usize {
        match self {
            Self::Model { model, .. } => model.len(),
            Self::Time(_) | Self::TaskSource => 0,
        }
    }
}

pub fn changed_files(i18n: I18n, count: usize) -> String {
    if count == 1 {
        return i18n.__("已变更 1 个文件").to_owned();
    }
    i18n.format("已变更 %u 个文件", &[(count as u64).into()]).expect("valid file count")
}

/// Execution, delivery and acceptance are independent. Only display the reported state.
pub const COLLABORATION_STATUSES: &[(&str, &str)] = &[
    ("accepted", "已受理"),
    ("queued", "排队中"),
    ("running", "执行中"),
    ("awaiting_approval", "待审批"),
    ("revised", "已修订"),
    ("implemented_unverified", "已实现，尚未验证"),
    ("returned", "已退回"),
    ("succeeded", "执行结束"),
    ("failed", "执行失败"),
    ("blocked", "已阻塞"),
    ("cancelled", "已取消"),
    ("interrupted", "执行中断"),
    ("draft", "待人工发送"),
    ("delivered", "已投递"),
    ("unverified", "尚未验证"),
    ("verified", "验证通过"),
    ("delivery_accepted", "已验收"),
    ("ready_to_try", "可试用"),
];

pub fn collaboration_status(i18n: I18n, code: &str) -> &'static str {
    let source = COLLABORATION_STATUSES
        .iter()
        .find_map(|&(status, source)| (status == code).then_some(source))
        .unwrap_or("协作状态未知");
    i18n.__(source)
}

pub(crate) fn collaboration_text(value: &str) -> String {
    value.replace(
        |c: char| {
            c.is_control()
                || matches!(c,'\u{2028}'|'\u{2029}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
        },
        " ",
    )
}

pub fn collaboration_attempt(i18n: I18n, role: &str, attempt: u64, summary: &str) -> String {
    let role = collaboration_text(role);
    let summary = collaboration_text(summary);
    if summary.trim().is_empty() {
        i18n.format("%s · 第 %u 次尝试", &[role.into(), attempt.into()])
    } else {
        i18n.format("%s · 第 %u 次尝试 · %s", &[role.into(), attempt.into(), summary.into()])
    }
    .expect("valid collaboration attempt template")
}

pub const COLLABORATION_PHASES: &[(&str, &str)] = &[
    ("plan", "规划"),
    ("delegate", "委派"),
    ("review", "审查"),
    ("re_review", "复审"),
    ("revise", "修订"),
    ("implement", "实现"),
    ("verify", "验证"),
    ("summarize", "汇总"),
];

pub const COLLABORATION_ACTIONS: &[(&str, &str)] = &[
    ("stop", "停止本次协作"),
    ("open_session", "打开子会话"),
    ("view_details", "查看本轮详情"),
    ("view_evidence", "展开协作证据"),
];
