use super::super::detail::{discussion, display_author, property_rows};
use super::super::work_filter_picker::priority_marker;
use crate::app::components::system_settings::task_settings::catalog::color_dot;
use crate::app::components::system_settings_common::{settings_divider, settings_muted_text_style};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::views::workflow_manager::{ProjectWorkflowDrawerEvent, WorkflowManagerMessage};
use crate::app::{App, Message};
use chrono::NaiveDate;
use desktop_assets::assets::Icon;
use desktop_task_board::message::WorkProjectAccessEvent;
use desktop_task_board::work_views::{
    WORK_PROJECT_LEAD_INPUT_ID, WorkPriorityLevel, WorkProjectMember, WorkProjectPropertiesState,
    WorkProjectProperty,
};
use desktop_task_model::Task;
use iced::widget::{Space, button, column, container, row, text};
use iced::{Alignment, Border, Color, Element, Length};
use vw_api_project::{WorkProjectPriority, WorkProjectPropertyChange, WorkProjectStatus};

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    path: &'a str,
    state: &'a WorkProjectPropertiesState,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let mut fields = column![].width(Length::Fill).spacing(2);
    if let Some(snapshot) = state.snapshot.as_ref().filter(|snapshot| snapshot.project_path == path)
    {
        let props = &snapshot.value;
        let status = editor(
            state,
            WorkProjectProperty::Status,
            i18n.__("状态"),
            status_value(i18n, props.status),
            182.0,
            || status_options(i18n, props.status),
        );
        let priority = editor(
            state,
            WorkProjectProperty::Priority,
            i18n.__("优先级"),
            priority_value(i18n, props.priority),
            182.0,
            || {
                priority_options(i18n, props.priority, |priority| {
                    save(WorkProjectPropertyChange::Priority(priority))
                })
            },
        );
        let lead = editor(
            state,
            WorkProjectProperty::Lead,
            i18n.__("项目负责人"),
            lead_value(app, i18n, props.lead.as_deref(), state.member.as_ref()),
            246.0,
            || {
                lead_picker(
                    app,
                    i18n,
                    LeadPicker {
                        current: props.lead.as_deref(),
                        member: state.member.as_ref(),
                        candidates: &board.task_board_tasks,
                        fallback_member: Some(snapshot.scope.user_id().as_ref()),
                        query: &state.search,
                        input_id: WORK_PROJECT_LEAD_INPUT_ID,
                    },
                    |lead| save(WorkProjectPropertyChange::Lead(lead)),
                    |query| TaskBoardMessage::SearchWorkProjectLead(query).into(),
                )
            },
        );
        let access = match &snapshot.access {
            Some(response) => {
                let visibility = response.access.visibility;
                property_rows::value(
                    property_rows::mark(super::access::marker(visibility)),
                    i18n.__(super::access::label(visibility)),
                    false,
                )
            }
            None => {
                property_rows::value(property_rows::mark(Icon::ShieldLock), i18n.__("查看"), true)
            }
        };
        let access = property_rows::trigger(
            access,
            Some(TaskBoardMessage::WorkProjectAccess(WorkProjectAccessEvent::Open).into()),
            false,
        );
        fields = fields
            .push(status)
            .push(priority)
            .push(lead)
            .push(property(i18n.__("访问权限"), access))
            .push(date(i18n, state, WorkProjectProperty::StartDate, props.start_date))
            .push(date(i18n, state, WorkProjectProperty::DueDate, props.due_date));
    } else if state.request.is_none() {
        fields = fields.push(
            row![
                text(i18n.__("加载项目属性失败"))
                    .size(13)
                    .wrapping(text::Wrapping::WordOrGlyph)
                    .style(settings_muted_text_style)
                    .width(Length::Fill),
                button(text(i18n.__("重试")).size(13))
                    .padding([5, 7])
                    .style(crate::app::views::task_board::style::quiet_action)
                    .on_press(TaskBoardMessage::LoadWorkProjectProperties.into()),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .padding([0, 7]),
        );
    }
    if state.request.is_some() {
        let label = if state.snapshot.is_some() { "保存中…" } else { "加载中…" };
        fields = fields.push(
            container(text(i18n.__(label)).size(13).style(settings_muted_text_style))
                .padding([5, 7]),
        );
    }

    let workflow = board
        .task_board_settings
        .workflow()
        .unwrap_or_else(|| desktop_task_model::default_task_workflow().into());
    let value = property_rows::value(
        property_rows::mark(Icon::GitBranch),
        i18n.__(workflow.label()),
        false,
    );
    let open_workflow = Message::WorkflowManager(Box::new(WorkflowManagerMessage::ProjectDrawer(
        ProjectWorkflowDrawerEvent::Open(path.to_owned()),
    )));
    let value =
        row![container(value).width(Length::Fill), property_rows::mark(Icon::ChevronRight),]
            .spacing(4)
            .align_y(Alignment::Center);
    let workflow = property_rows::trigger(value, Some(open_workflow), false);

    fields.push(property(i18n.__("任务工作流"), workflow)).into()
}

fn editor<'a>(
    state: &WorkProjectPropertiesState,
    field: WorkProjectProperty,
    label: &'a str,
    value: Element<'a, Message>,
    width: f32,
    options: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = state.editor == Some(field);
    let on_press = state
        .request
        .is_none()
        .then(|| TaskBoardMessage::EditWorkProjectProperty((!open).then_some(field)).into());
    let trigger = property_rows::trigger(value, on_press, open);
    let action = if open {
        property_rows::picker_popup(
            trigger,
            options(),
            width,
            TaskBoardMessage::EditWorkProjectProperty(None).into(),
            false,
        )
    } else {
        trigger
    };
    property(label, action)
}

fn status_value(i18n: I18n, status: WorkProjectStatus) -> Element<'static, Message> {
    use WorkProjectStatus::*;
    let (label, color) = match status {
        Planned => ("计划中", Color::from_rgb8(115, 123, 139)),
        InProgress => ("进行中", Color::from_rgb8(205, 145, 22)),
        Paused => ("已暂停", Color::from_rgb8(115, 123, 139)),
        Completed => ("已完成", Color::from_rgb8(28, 116, 193)),
        Cancelled => ("已取消", Color::from_rgb8(211, 64, 76)),
    };
    property_rows::value(color_dot(color, 8.0), i18n.__(label), false)
}

fn status_options(i18n: I18n, current: WorkProjectStatus) -> Element<'static, Message> {
    use WorkProjectStatus::*;
    column([Planned, InProgress, Paused, Completed, Cancelled].map(|status| {
        property_rows::choice(
            status_value(i18n, status),
            status == current,
            Some(save(WorkProjectPropertyChange::Status(status))),
        )
    }))
    .spacing(2)
    .into()
}

pub(super) fn priority_value(
    i18n: I18n,
    priority: WorkProjectPriority,
) -> Element<'static, Message> {
    let level = match priority {
        WorkProjectPriority::Urgent => WorkPriorityLevel::Urgent,
        WorkProjectPriority::High => WorkPriorityLevel::High,
        WorkProjectPriority::Medium => WorkPriorityLevel::Medium,
        WorkProjectPriority::Low => WorkPriorityLevel::Low,
        WorkProjectPriority::None => WorkPriorityLevel::None,
    };
    let bars = match level {
        WorkPriorityLevel::High => Some((3, Color::from_rgb8(226, 116, 25))),
        WorkPriorityLevel::Medium => Some((2, Color::from_rgb8(203, 145, 20))),
        WorkPriorityLevel::Low => Some((1, Color::from_rgb8(75, 140, 212))),
        _ => None,
    };
    let marker = bars.map_or_else(
        || priority_marker(level),
        |(filled, color)| {
            row([5_u32, 9, 13].into_iter().enumerate().map(|(index, height)| {
                let color = if index < filled { color } else { color.scale_alpha(0.35) };
                container(Space::new().width(3).height(height))
                    .style(move |_| {
                        container::Style::default()
                            .background(color)
                            .border(Border::default().rounded(1))
                    })
                    .into()
            }))
            .spacing(1.5)
            .align_y(Alignment::End)
            .into()
        },
    );
    property_rows::value(marker, i18n.__(level.label()), false)
}

pub(super) fn priority_options(
    i18n: I18n,
    current: WorkProjectPriority,
    on_pick: impl Fn(WorkProjectPriority) -> Message,
) -> Element<'static, Message> {
    use WorkProjectPriority as Priority;
    column([Priority::Urgent, Priority::High, Priority::Medium, Priority::Low, Priority::None].map(
        |priority| {
            property_rows::choice(
                priority_value(i18n, priority),
                priority == current,
                Some(on_pick(priority)),
            )
        },
    ))
    .spacing(2)
    .into()
}

pub(super) fn lead_value(
    app: &App,
    i18n: I18n,
    lead: Option<&str>,
    member: Option<&WorkProjectMember>,
) -> Element<'static, Message> {
    let Some(id) = lead else {
        return property_rows::value(property_rows::mark(Icon::Person), i18n.__("无负责人"), true);
    };
    if let Some(member) = member.filter(|member| member.id == id && !member.name.trim().is_empty())
    {
        return property_rows::value(
            discussion::avatar_with_size(&member.name, 20),
            member.name.clone(),
            false,
        );
    }
    let label = app
        .agents_settings
        .entries
        .iter()
        .find(|agent| agent.key == id || agent.label == id)
        .map_or_else(|| display_author(i18n, id), |agent| agent.label.as_str());
    property_rows::value(property_rows::assignee_avatar(app, i18n, id), label, false)
}

pub(super) struct LeadPicker<'a> {
    pub current: Option<&'a str>,
    pub member: Option<&'a WorkProjectMember>,
    pub candidates: &'a [Task],
    pub fallback_member: Option<&'a str>,
    pub query: &'a str,
    pub input_id: &'static str,
}

pub(super) fn lead_picker<'a>(
    app: &App,
    i18n: I18n,
    picker: LeadPicker<'_>,
    on_pick: impl Fn(Option<String>) -> Message,
    on_search: impl Fn(String) -> Message + 'a,
) -> Element<'a, Message> {
    let search = property_rows::picker_search(i18n.__("指派负责人…"), picker.query)
        .id(picker.input_id)
        .on_input(on_search);
    let query = picker.query.trim().to_lowercase();
    let matches = |id: &str, name: &str| -> bool {
        id.to_lowercase().contains(&query) || name.to_lowercase().contains(&query)
    };
    let agents = &app.agents_settings.entries;
    let members = picker
        .candidates
        .iter()
        .filter(|task| !task.deleted && !task.archived)
        .map(|task| task.assignee.trim())
        .chain(picker.member.map(|member| member.id.as_str()).or(picker.fallback_member))
        .chain(picker.current)
        .filter(|id| {
            !id.is_empty() && !agents.iter().any(|agent| agent.key == *id || agent.label == *id)
        })
        .filter(|id| {
            let label = picker
                .member
                .filter(|member| member.id == *id)
                .map_or_else(|| display_author(i18n, id), |member| &member.name);
            matches(id, label)
        })
        .collect::<std::collections::BTreeSet<_>>();
    let mut choices = column![property_rows::choice(
        lead_value(app, i18n, None, picker.member),
        picker.current.is_none(),
        Some(on_pick(None))
    )]
    .spacing(2);
    if !members.is_empty() {
        choices = choices.push(lead_heading(i18n.__("成员")));
        for id in members {
            choices = choices.push(property_rows::choice(
                lead_value(app, i18n, Some(id), picker.member),
                picker.current == Some(id),
                Some(on_pick(Some(id.to_owned()))),
            ));
        }
    }
    let agents = agents
        .iter()
        .filter(|agent| {
            (agent.enabled || picker.current.is_some_and(|id| id == agent.key || id == agent.label))
                && !agent.key.trim().is_empty()
                && matches(&agent.key, &agent.label)
        })
        .collect::<Vec<_>>();
    if !agents.is_empty() {
        choices = choices.push(lead_heading(i18n.__("智能体")));
        for agent in agents {
            let selected = picker.current.is_some_and(|id| id == agent.key || id == agent.label);
            choices = choices.push(property_rows::choice(
                lead_value(app, i18n, Some(&agent.key), None),
                selected,
                Some(on_pick(Some(agent.key.clone()))),
            ));
        }
    }
    column![search, settings_divider(), property_rows::options(choices, 240.0)].spacing(5).into()
}

fn lead_heading(label: &'static str) -> Element<'static, Message> {
    container(text(label).size(12).style(settings_muted_text_style)).padding([5, 9]).into()
}

fn date(
    i18n: I18n,
    state: &WorkProjectPropertiesState,
    field: WorkProjectProperty,
    date: Option<NaiveDate>,
) -> Element<'static, Message> {
    editor(
        state,
        field,
        i18n.__(date_field_label(field)),
        date_value(i18n, field, date),
        252.0,
        || {
            date_options(i18n, field, date, state.calendar_month, save, |offset| {
                TaskBoardMessage::ShiftWorkProjectCalendar(offset).into()
            })
        },
    )
}

pub(super) fn date_field_label(field: WorkProjectProperty) -> &'static str {
    if field == WorkProjectProperty::StartDate { "开始日期" } else { "截止日期" }
}

fn empty_date(field: WorkProjectProperty) -> &'static str {
    if field == WorkProjectProperty::StartDate { "无开始日期" } else { "无截止日期" }
}

pub(super) fn date_value(
    i18n: I18n,
    field: WorkProjectProperty,
    date: Option<NaiveDate>,
) -> Element<'static, Message> {
    property_rows::value(
        property_rows::mark(Icon::Calendar),
        date.map_or_else(
            || i18n.__(empty_date(field)).to_owned(),
            |date| property_rows::date_label(i18n, &date.to_string()),
        ),
        date.is_none(),
    )
}

pub(super) fn date_options(
    i18n: I18n,
    field: WorkProjectProperty,
    date: Option<NaiveDate>,
    month: Option<NaiveDate>,
    on_pick: impl Fn(WorkProjectPropertyChange) -> Message,
    shift: impl Fn(i32) -> Message,
) -> Element<'static, Message> {
    let change = |date| {
        if field == WorkProjectProperty::StartDate {
            WorkProjectPropertyChange::StartDate(date)
        } else {
            WorkProjectPropertyChange::DueDate(date)
        }
    };
    property_rows::calendar_picker(
        i18n,
        month,
        date,
        i18n.__(empty_date(field)),
        Some(on_pick(change(None))),
        shift,
        |date| on_pick(change(Some(date))),
    )
}

fn save(change: WorkProjectPropertyChange) -> Message {
    TaskBoardMessage::SaveWorkProjectProperty(change).into()
}

fn property<'a>(label: &'a str, action: Element<'a, Message>) -> Element<'a, Message> {
    row![
        container(
            text(label)
                .size(13)
                .style(settings_muted_text_style)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .padding([0, 7])
        .width(Length::FillPortion(2)),
        container(action).width(Length::FillPortion(3)),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}
