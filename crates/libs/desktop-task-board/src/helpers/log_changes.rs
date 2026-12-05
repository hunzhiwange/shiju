use desktop_i18n::I18n;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskAgentTurnStatus as ReplyStatus,
    AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskChangeValue as Value,
    AgentSchedulerTaskDetailActivity as Activity, AgentSchedulerTaskFieldChangeDto,
    AgentSchedulerTaskFieldChangesDto,
};

use crate::detail::time_tracking;
use crate::work_views::TaskFlagValue;

pub fn row(i18n: I18n, change: &AgentSchedulerTaskFieldChangeDto) -> (String, String, String) {
    let field = match &change.field {
        Field::Labels => "标签",
        Field::Modules => "模块",
        Field::AffectedVersions => "影响版本",
        Field::Releases => "发布版本",
        Field::StartDate => "开始日期",
        Field::DueDate => "截止日期",
        Field::Assignee => "负责人",
        Field::Priority => "优先级",
        Field::TaskType => "任务类型",
        Field::TitleColor => "标题颜色",
        Field::Description => "描述",
        Field::Resolution => "解决结果",
        Field::ParentTask => "父任务",
        Field::DuplicateOf => "重复任务",
        Field::SubtaskPhase => "阶段",
        Field::Followers => "订阅人",
        Field::IssueLinks => "关联链接",
        Field::PullRequests => "拉取请求",
        Field::Archived => "已归档",
        Field::Deleted => "已删除",
        Field::Estimate => "预估时间",
        Field::RemainingEstimate => "剩余时间",
        Field::StartedAt => "开始时间",
        Field::EndedAt => "结束时间",
        Field::CustomProperty(name) => name,
    };
    let field = if matches!(&change.field, Field::CustomProperty(_)) {
        field.to_owned()
    } else {
        i18n.__(field).to_owned()
    };
    let from = value(i18n, change.from.as_ref());
    let to = match (&change.from, &change.to) {
        (Some(Value::Content), Some(Value::Content)) => i18n.__("已修改").to_owned(),
        (_, to) => value(i18n, to.as_ref()),
    };
    (field, from, to)
}

pub fn summary(i18n: I18n, details: &AgentSchedulerTaskFieldChangesDto) -> String {
    let mut lines = Vec::new();
    if let Some(activity) = &details.activity {
        lines.push(activity_summary(i18n, activity));
    }
    if !matches!(&details.activity, Some(Activity::TaskCopied { .. })) {
        lines.extend(details.changes.iter().map(|change| change_summary(i18n, change)));
    }
    lines.join("\n")
}

fn activity_summary(i18n: I18n, activity: &Activity) -> String {
    let (label, value) = match activity {
        Activity::SubtaskAdded { task_id } => ("添加了子任务 %s", Some(task_id)),
        Activity::SubtaskRemoved { task_id } => ("移除了子任务 %s", Some(task_id)),
        Activity::SubtaskUpdated { task_id } => ("更新了子任务 %s", Some(task_id)),
        Activity::SubtaskStatusChanged { task_id } => ("更改了子任务 %s 的状态", Some(task_id)),
        Activity::SubtaskArchived { task_id } => ("归档了子任务 %s", Some(task_id)),
        Activity::SubtaskDeleted { task_id } => ("删除了子任务 %s", Some(task_id)),
        Activity::SubtaskRestored { task_id } => ("恢复了子任务 %s", Some(task_id)),
        Activity::AttachmentAdded => ("添加了附件", None),
        Activity::AttachmentRemoved => ("移除了附件", None),
        Activity::TaskCopied { task_id } => ("复制了任务，副本为 %s", Some(task_id)),
        Activity::CommentPosted { reply: true, .. } => ("回复了备注", None),
        Activity::CommentPosted { reply: false, .. } => ("添加了备注", None),
        Activity::CommentEdited => ("编辑了备注", None),
        Activity::CommentDeleted => ("删除了备注", None),
        Activity::ThreadResolved => ("解决了话题", None),
        Activity::ThreadReopened => ("重新打开了话题", None),
        Activity::ReactionChanged { emoji, comment, added } => {
            let label = match (*comment, *added) {
                (false, true) => "为任务添加了表情 %s",
                (false, false) => "移除了任务表情 %s",
                (true, true) => "为备注添加了表情 %s",
                (true, false) => "移除了备注表情 %s",
            };
            (label, Some(emoji))
        }
        Activity::WorkLogAdded { .. } => ("添加了工作日志", None),
        Activity::WorkLogEdited => ("编辑了工作日志", None),
        Activity::WorkLogDeleted => ("删除了工作日志", None),
        Activity::ReplyStatusChanged { status } => {
            let label = match status {
                ReplyStatus::Queued => "ACP 回复已排队",
                ReplyStatus::Running => "ACP 开始回复",
                ReplyStatus::Completed => "ACP 回复已完成",
                ReplyStatus::Stopped => "ACP 回复已停止",
                ReplyStatus::Failed => "ACP 回复失败",
            };
            (label, None)
        }
        Activity::Unknown => ("任务详情已更新", None),
    };
    match value {
        Some(value) => i18n.format(label, &[value.clone().into()]).expect("valid task activity template"),
        None => i18n.__(label).to_owned(),
    }
}

fn change_summary(i18n: I18n, change: &AgentSchedulerTaskFieldChangeDto) -> String {
    let (field, from, to) = (&change.field, &change.from, &change.to);
    let action = match (field, from, to) {
        (Field::IssueLinks, None, Some(Value::Content)) => "添加了关联链接",
        (Field::IssueLinks, Some(Value::Content), None) => "移除了关联链接",
        (Field::PullRequests, None, Some(Value::Content)) => "关联了拉取请求",
        (Field::PullRequests, Some(Value::Content), None) => "取消关联拉取请求",
        _ => {
            let (field, from, to) = row(i18n, change);
            return i18n.format("%s 从 %s 改为 %s", &[field.into(), from.into(), to.into()])
                .expect("valid task field change template");
        }
    };
    i18n.__(action).to_owned()
}

fn value(i18n: I18n, value: Option<&Value>) -> String {
    match value {
        None => i18n.__("未设置").to_owned(),
        Some(Value::Text(text)) => text.clone(),
        Some(Value::List(items)) => items.join(", "),
        Some(Value::Flag(value)) => i18n.__(if *value { "是" } else { "否" }).to_owned(),
        Some(Value::TaskType(kind)) => crate::task_type::label(i18n, *kind).to_owned(),
        Some(Value::Resolution(result)) => {
            i18n.__(TaskFlagValue::Resolution(*result).label()).to_owned()
        }
        Some(Value::DurationSeconds(seconds)) => time_tracking::duration(*seconds),
        Some(Value::Timestamp(timestamp)) => time_tracking::time_input(Some(*timestamp)),
        Some(Value::Content) => i18n.__("已填写").to_owned(),
    }
}
