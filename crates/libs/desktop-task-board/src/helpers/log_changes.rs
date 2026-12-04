use desktop_i18n::I18n;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskChangeField as Field, AgentSchedulerTaskChangeValue as Value,
    AgentSchedulerTaskFieldChangeDto, AgentSchedulerTaskFieldChangesDto,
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
    details
        .changes
        .iter()
        .map(|change| {
            let (field, from, to) = row(i18n, change);
            i18n.format("%s 从 %s 改为 %s", &[field.into(), from.into(), to.into()])
                .expect("valid task field change template")
        })
        .collect::<Vec<_>>()
        .join("\n")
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
