use super::{
    I18n,
    format::{Argument, Message},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ErrorField {
    General,
    WorktreeDelete,
    WorktreeReset,
}

#[derive(Debug, Clone)]
pub struct Feedback {
    pub fallback: String,
    message: Message,
}
impl Feedback {
    pub fn new(source: &str, arguments: Vec<Argument>) -> Self {
        let message = Message::new(source, arguments);
        let fallback = message
            .render(I18n::new(config_ui::DesktopLocale::SimplifiedChinese))
            .expect("valid feedback template");
        Self { fallback, message }
    }
    pub fn render(&self, i18n: I18n, raw: &str) -> String {
        if self.fallback == raw {
            self.message.render(i18n).expect("valid feedback template")
        } else {
            raw.to_owned()
        }
    }
}

#[derive(Default)]
pub struct State {
    pub error_message: Option<String>,
    pub localized_input_errors:
        std::collections::BTreeMap<crate::input::ErrorField, crate::input::Feedback>,
    pub generated_session_titles: std::collections::HashMap<String, crate::input::Feedback>,
}

impl State {
    pub fn render_error(&self, field: ErrorField, i18n: I18n, raw: &str) -> String {
        self.localized_input_errors
            .get(&field)
            .map(|feedback| feedback.render(i18n, raw))
            .unwrap_or_else(|| feedback(raw).render(i18n).expect("valid input feedback"))
    }
}

pub fn compaction_feedback(raw: &str) -> Option<Message> {
    match raw {
        "上下文超出模型输入上限，请缩短输入、减少附件或新建会话"
        | "模型请求过大（HTTP 413），请缩短输入或减少附件后重试"
        | "自动压缩后请求仍过大（HTTP 413），请减少附件或新建会话" => {
            Some(Message::new(raw, vec![]))
        }
        _ => raw
            .strip_prefix("会话压缩失败：")
            .map(|reason| Message::new("会话压缩失败：%s", vec![reason.into()])),
    }
}

pub fn feedback(raw: &str) -> Message {
    if let Some(message) = compaction_feedback(raw) {
        return message;
    }
    let gateway_message = raw.strip_prefix("gateway request failed: ")
        .and_then(|error| error.find('{').map(|start| &error[start..]))
        .and_then(|body| serde_json::from_str::<serde_json::Value>(body).ok());
    let reason = gateway_message.as_ref()
        .and_then(|body| body["error"].as_str())
        .unwrap_or(raw);
    if let Some(source) = acp_model_source_feedback(reason) {
        return Message::new(source, vec![]);
    }
    let source = match raw {
        "启用工作流执行需要先选择项目根目录" => Some("启用工作流执行需要先选择项目根目录"),
        "识矩登录凭据无效" => Some("识矩登录凭据无效"),
        "工作流执行受阻" => Some("工作流执行受阻"),
        "请先选择项目目录" => Some("请先选择项目目录"),
        "此智能体不支持所选模型来源" => Some("此智能体不支持所选模型来源"),
        "会话选项切换或读取失败，请刷新或重试；当前能力尚未确认" => Some("会话选项切换或读取失败，请刷新或重试；当前能力尚未确认"),
        "后端未确认所选模型来源" => Some("后端未确认所选模型来源"),
        "请等待当前请求结束后切换模型来源" => Some("请等待当前请求结束后切换模型来源"),
        "剪贴板图片宽度超出范围" => Some("剪贴板图片宽度超出范围"),
        "剪贴板图片高度超出范围" => Some("剪贴板图片高度超出范围"),
        "读取系统剪贴板失败或访问被拒绝" => Some("读取系统剪贴板失败或访问被拒绝"),
        "会话历史不存在，未发送消息" => Some("会话历史不存在，未发送消息"),
        "请先从历史列表打开数字员工会话" => Some("请先从历史列表打开数字员工会话"),
        "网关返回了其他会话的历史" => Some("网关返回了其他会话的历史"),
        "模型来源正在保存，请稍后发送" => Some("模型来源正在保存，请稍后发送"),
        "会话历史正在加载，请稍后发送" => Some("会话历史正在加载，请稍后发送"),
        "CLI 未安装，请通过输入区的安装 / 运行设置安装" => Some("CLI 未安装，请通过输入区的安装 / 运行设置安装"),
        "网关未提供该智能体的安装状态，请检查运行设置" => Some("网关未提供该智能体的安装状态，请检查运行设置"),
        "网关返回了其他会话的历史，未发送消息" => Some("网关返回了其他会话的历史，未发送消息"),
        "会话正在回复且历史尚未就绪，请稍后发送" => Some("会话正在回复且历史尚未就绪，请稍后发送"),
        "当前会话没有可用于压缩的用户消息" => Some("当前会话没有可用于压缩的用户消息"),
        "会话保存任务异常终止" => Some("会话保存任务异常终止"),
        "请求内容过大（图片或会话历史超出网关限制），请压缩图片、减少附件数量或开启新会话后重试" => Some("请求内容过大（图片或会话历史超出网关限制），请压缩图片、减少附件数量或开启新会话后重试"),
        "原始数据自动重试 3 次后仍未就绪，可稍后重试" => Some("原始数据自动重试 3 次后仍未就绪，可稍后重试"),
        "无法定位置顶会话目录" => Some("无法定位置顶会话目录"),
        "plan-run task id 不能为空" => Some("plan-run task id 不能为空"),
        "终端工作目录必须是目录" => Some("终端工作目录必须是目录"),
        "当前平台不支持打开本机终端" => Some("当前平台不支持打开本机终端"),
        "会话开始后不能切换智能体" => Some("会话开始后不能切换智能体"),
        "智能体未启用或不支持当前入口" => Some("智能体未启用或不支持当前入口"),
        "恢复快照缺少本地历史，已保留现有消息，请重新加载会话" => Some("恢复快照缺少本地历史，已保留现有消息，请重新加载会话"),
        "请在本机网关启用数字员工智能体后重试" => Some("请在本机网关启用数字员工智能体后重试"),
        "识矩登录凭据已失效，请重新登录后重试" => Some("识矩登录凭据已失效，请重新登录后重试"),
        "当前网关或账号无法访问数字员工会话" => Some("当前网关或账号无法访问数字员工会话"),
        "数字员工或会话当前不可用，请刷新员工列表" => Some("数字员工或会话当前不可用，请刷新员工列表"),
        "读取置顶会话任务失败" => Some("读取置顶会话任务失败"),
        "远端终端只能通过网关 PTY 打开，不能启动本机终端" => Some("远端终端只能通过网关 PTY 打开，不能启动本机终端"),
        "会话开始后不能切换模型" => Some("会话开始后不能切换模型"),
        "当前没有可压缩的会话" => Some("当前没有可压缩的会话"),
        "当前会话没有可用的项目目录" => Some("当前会话没有可用的项目目录"),
        "请先打开项目，再创建新会话" => Some("请先打开项目，再创建新会话"),
        "快捷消息内容不能为空" => Some("快捷消息内容不能为空"),
        _ => None,
    };
    if let Some(source) = source { return Message::new(source, vec![]); }
    if let Some(error) = raw.strip_prefix("加载会话历史失败，未发送消息：") {
        return Message::new("加载会话历史失败，未发送消息：%s", vec![error.into()]);
    }
    Message::literal(raw.to_owned())
}

fn acp_model_source_feedback(message: &str) -> Option<&'static str> {
    Some(match message {
        "请先登录智能体" => "请先登录智能体",
        "原生选项目录已过期" => "原生选项目录已过期",
        "无法确认原生选项" => "无法确认原生选项",
        "原生选项待确认" => "原生选项待确认",
        "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体" => "当前网关平台不支持该 ACP 模型来源，请检查 ACP 安装或更换智能体",
        "此 ACP 不支持所选连接的模型协议，请更换模型或连接" => "此 ACP 不支持所选连接的模型协议，请更换模型或连接",
        "所选模型缺少 ACP 所需的工具调用能力，请更换模型" => "所选模型缺少 ACP 所需的工具调用能力，请更换模型",
        "所选模型不可用或已禁用" => "所选模型不可用或已禁用",
        "所选供应商缺少有效凭据，请在供应商设置中重新授权或配置密钥" => "所选供应商缺少有效凭据，请在供应商设置中重新授权或配置密钥",
        _ => return None,
    })
}

pub fn mention_agent(i18n: I18n, role: &str) -> String {
    i18n.format("点名智能体 %s", &[crate::chat::collaboration_text(role).into()])
        .expect("valid agent mention template")
}

pub fn remove_agent_mention(i18n: I18n, role: &str) -> String {
    i18n.format("移除智能体 %s", &[crate::chat::collaboration_text(role).into()])
        .expect("valid agent removal template")
}

pub const COLLABORATION_ERRORS: &[(&str, &str)] = &[
    ("gateway_unavailable", "协作网关不可用，请检查连接"),
    ("wait_timeout", "等待超时，协作结果未知"),
    ("snapshot_unavailable", "协作状态未知"),
    ("invalid_event", "协作状态未知"),
    ("identity_mismatch", "协作状态未知"),
    ("missing_snapshot", "协作状态未知"),
    ("rejected", "协作请求失败，请查看运行详情"),
    ("ambiguous", "有多个同名智能体，请从候选列表中重新选择"),
    ("identity_conflict", "智能体身份已变更，请刷新列表并重新点名"),
    ("denied", "无权委派此智能体，请选择有权限的智能体"),
    ("insufficient_capability", "当前网关不支持协作，请升级网关或切换到支持协作的网关"),
    ("mode_conflict", "当前模式与协作冲突，请退出当前模式后重新发送草稿"),
    ("no_candidates", "没有可用的协作智能体，请检查项目的委派设置"),
    ("invalid_input", "协作请求无效，请检查点名和消息内容"),
    ("stale_version", "协作版本已过期，请刷新详情"),
    ("conflict", "协作请求冲突，请核对已有运行"),
    ("missing_context", "缺少协作上下文，请补充方案或任务说明"),
    ("missing_model", "请先配置协作所需的模型"),
    ("missing_project", "请先选择协作项目"),
    ("model_conflict", "模型与委派策略冲突，请检查智能体设置"),
    ("approval_timeout", "协作审批超时"),
    ("budget_exceeded", "已达到协作预算上限"),
    ("ownership_lost", "已失去执行权，请先核对已有产物"),
    ("tool_failed", "工具执行失败"),
    ("cancelled", "已取消"),
    ("missing_evidence", "缺少交付证据，请查看步骤详情"),
];

pub fn collaboration_error(code: &str) -> Option<Message> {
    COLLABORATION_ERRORS
        .iter()
        .find_map(|&(reason, source)| (reason == code).then(|| Message::new(source, vec![])))
}

pub fn collaboration_feedback(i: I18n, code: &str) -> String {
    collaboration_error(code)
        .and_then(|message| message.render(i).ok())
        .unwrap_or_else(|| i.__("协作请求失败，请查看运行详情").to_owned())
}
