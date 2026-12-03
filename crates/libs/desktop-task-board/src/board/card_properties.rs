use super::{SwimlaneCardContext, card_field_value};
use crate::work_views::{KanbanCardField, WorkDisplay};
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_task_model::Task;
use iced::Element;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskPropertyDto as Property, AgentSchedulerTaskPropertyOption as PropertyOption,
    AgentSchedulerTaskPropertyValue as Value,
};

pub fn task_property_option_label(i18n: I18n, option: &PropertyOption) -> String {
    if option.archived {
        format!("{} · {}", option.name, i18n.__("选项已归档"))
    } else {
        option.name.clone()
    }
}

pub fn task_property_selected_label(i18n: I18n, property: Option<&Property>, id: &str) -> String {
    property
        .and_then(|property| property.options.iter().find(|option| option.id == id))
        .map_or_else(
            || i18n.__("选项已不存在").into(),
            |option| task_property_option_label(i18n, option),
        )
}

pub fn task_property_value_label(i18n: I18n, property: Option<&Property>, value: &Value) -> String {
    match value {
        Value::SingleSelect(id) => task_property_selected_label(i18n, property, id),
        Value::MultiSelect(ids) => ids
            .iter()
            .map(|id| task_property_selected_label(i18n, property, id))
            .collect::<Vec<_>>()
            .join(" · "),
        Value::Checkbox(checked) => i18n.__(if *checked { "已勾选" } else { "未勾选" }).into(),
        Value::Date(raw)
        | Value::Text(raw)
        | Value::Number(raw)
        | Value::Link(raw)
        | Value::Member(raw) => raw.clone(),
        Value::MultiMember(items) | Value::TextList(items) | Value::LinkList(items) => {
            items.join(" · ")
        }
    }
}

pub(super) fn swimlane_fields<'a, M: 'a>(
    task: &Task,
    display: &WorkDisplay,
    context: &SwimlaneCardContext<'_>,
    i18n: I18n,
) -> Vec<Element<'a, M>> {
    let mut fields = Vec::new();
    let show = |field| display.card_fields.contains(&field);
    if show(KanbanCardField::StartDate)
        && let Some(date) =
            task.start_date.as_deref().map(str::trim).filter(|date| !date.is_empty())
    {
        fields.push(card_field_value(Icon::Calendar, format!("{} · {date}", i18n.__("开始日期"))));
    }
    if show(KanbanCardField::Project)
        && let Some(project) =
            context.project_label.map(str::trim).filter(|label| !label.is_empty())
    {
        fields.push(card_field_value(Icon::FolderClosed, project.to_owned()));
    }
    if show(KanbanCardField::PullRequest) {
        let count = task.pull_requests.iter().filter(|link| !link.trim().is_empty()).count();
        if count > 0 {
            let label =
                i18n.format("%u 个拉取请求", &[count.into()]).expect("valid pull request count");
            fields.push(card_field_value(Icon::GitBranch, label));
        }
    }

    let member_name = |id: &str| {
        if id == vw_api_transport::id::DEFAULT_USER_ID {
            i18n.__("本地用户").to_owned()
        } else {
            id.to_owned()
        }
    };
    fields.extend(context.task_properties.iter().filter_map(|property| {
        if property.archived || !display.card_property_ids.contains(&property.id) {
            return None;
        }
        let value = match task.properties.get(&property.id)? {
            Value::Member(id) => member_name(id),
            Value::MultiMember(ids) => {
                ids.iter().map(|id| member_name(id)).collect::<Vec<_>>().join(" · ")
            }
            value => task_property_value_label(i18n, Some(property), value),
        };
        let value = value.trim();
        (!value.is_empty())
            .then(|| card_field_value(Icon::Sliders, format!("{} · {value}", property.name)))
    }));
    fields
}
