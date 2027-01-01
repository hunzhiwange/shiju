use super::{TextRow, discussion, display_author, event, muted, muted_icon, quiet_action};
use crate::app::components::system_settings::task_settings::catalog;
use crate::app::components::system_settings_common::{
    icon_svg, settings_muted_text_style, settings_select, settings_text_input,
    settings_text_input_style,
};
use crate::app::i18n::{I18n, tasks::status_label};
use crate::app::message::ViewMessage;
use crate::app::{App, Message};
use chrono::{Datelike, Days, Local, NaiveDate};
use config_agent_profile::AgentRuntime;
use desktop_assets::assets::Icon;
use desktop_settings_cron::system_settings_cron::{CalendarSelection, calendar_month};
use desktop_task_board::board::task_status_marker;
use desktop_task_board::detail::{Event, Field, PROPERTY_INPUT_ID};
use desktop_task_board::task_type;
use desktop_task_board::work_views::{TaskFlag, TaskFlagValue, WorkPriorityLevel};
use desktop_task_model::{StatusRole, Task, TaskStatus, TaskVersionField, TaskWorkflow};
use desktop_ui_controls::glass::{
    GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, VisualQualityMode,
    glass_container_style, glass_surface, resolve_glass_tokens,
};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::{agent_icons, system_settings_common::settings_icon_tile_style};
use iced::widget::{
    Column, Space, button, column, container, opaque, row, scrollable, stack, text,
};
use iced::{Alignment, Background, Color, Element, Length, Padding, Theme};
use vw_api_agent_scheduler::{AgentSchedulerTaskLabelDto, AgentSchedulerTaskType};

pub(in crate::app::views::task_board) fn task_flag_select<'a>(
    i18n: I18n,
    flag: TaskFlag,
    selected: Option<TaskFlagValue>,
    enabled: bool,
    on_selected: impl Fn(TaskFlagValue) -> Message + 'a,
) -> desktop_ui_controls::system_settings_common::select::SettingsSelect<'a, TaskFlagValue, Message>
{
    settings_select(flag.options().iter().copied(), selected, on_selected)
        .format_labels(|value| i18n.__(value.label()).to_owned())
        .placeholder(i18n.__(flag.scope().label()))
        .menu_min_width(match flag {
            TaskFlag::Resolution => 184.0,
            TaskFlag::Archive => 132.0,
        })
        .height(28.0)
        .disabled(!enabled)
}

pub(super) fn task_flag_choices(
    i18n: I18n,
    task: &Task,
    flag: TaskFlag,
    enabled: bool,
) -> impl Iterator<Item = Element<'static, Message>> {
    let current = flag.value(task);
    let marker = super::super::work_filter_scope::field_icon(flag.scope());
    flag.options().iter().copied().map(move |selected| {
        choice(
            value(super::icon(marker), i18n.__(selected.label()), false),
            selected == current,
            enabled.then(|| event(Event::SetTaskFlag(selected))),
        )
    })
}

pub(in crate::app::views::task_board) fn mark(icon: Icon) -> Element<'static, Message> {
    icon_svg(icon, 14.0).style(muted_icon).into()
}

pub(in crate::app::views::task_board) fn project_marker(
    app: &App,
    path: Option<&str>,
    name: &str,
) -> Element<'static, Message> {
    match path.filter(|path| !path.is_empty()) {
        Some(path) => crate::app::components::system_settings_projects::project_avatar_for_path(
            app, name, path, 20.0,
        ),
        None => mark(Icon::FolderClosed),
    }
}

pub(in crate::app::views::task_board) fn value<'a>(
    marker: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    placeholder: bool,
) -> Element<'a, Message> {
    let text = text(label.into()).size(13).wrapping(text::Wrapping::WordOrGlyph);
    value_row(marker, if placeholder { text.style(settings_muted_text_style) } else { text })
}

pub(super) fn value_row<'a>(
    marker: impl Into<Element<'a, Message>>,
    label: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![container(marker).width(20).align_x(Alignment::Center)]
        .push(label)
        .spacing(7)
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn selectable_value<'a>(
    selected: &TextRow,
    marker: impl Into<Element<'a, Message>>,
    label: impl Into<String>,
    placeholder: bool,
) -> Element<'a, Message> {
    let label: String = label.into();
    let label = if placeholder {
        selected.muted(label, 13.0, Length::Shrink)
    } else {
        selected.text(label, 13.0, Length::Shrink)
    };
    value_row(marker, label)
}

pub(in crate::app::views::task_board) fn trigger<'a>(
    content: impl Into<Element<'a, Message>>,
    message: Option<Message>,
    open: bool,
) -> Element<'a, Message> {
    button(container(content).width(Length::Fill).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([5, 7])
        .style(move |theme: &Theme, status| {
            let mut style = quiet_action(theme, status);
            if open {
                style.background = Some(theme.palette().text.scale_alpha(0.05).into());
            }
            style
        })
        .on_press_maybe(message)
        .into()
}

pub(super) fn popup<'a>(
    trigger: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    picker_popup(trigger, body, width, event(Event::EditField(None)), false)
}

fn popup_with_glass<'a>(
    trigger: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    BelowOverlay::new(trigger, picker_panel_with_glass(body, width, tokens))
        .show(true)
        .within_window()
        .align_right(true)
        .gap(4.0)
        .dismiss_on_escape()
        .on_close(event(Event::EditField(None)))
        .into()
}

pub(in crate::app::views::task_board) fn picker_popup<'a>(
    trigger: Element<'a, Message>,
    body: impl Into<Element<'a, Message>>,
    width: f32,
    close: Message,
    prefer_above: bool,
) -> Element<'a, Message> {
    let popup = BelowOverlay::new(trigger, picker_panel(body, width))
        .show(true)
        .within_window()
        .align_right(!prefer_above)
        .gap(4.0)
        .dismiss_on_escape()
        .on_close(close);
    if prefer_above { popup.prefer_above().into() } else { popup.into() }
}

pub(in crate::app::views::task_board) fn picker_panel_glass_style(
    tokens: &ResolvedGlassTokens,
) -> container::Style {
    glass_container_style(tokens, GlassElevation::Elevated, tokens.radius_md.clamp(10.0, 14.0))
}

pub(in crate::app::views::task_board) fn picker_panel_style(theme: &Theme) -> container::Style {
    let tokens = resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false);
    picker_panel_glass_style(&tokens)
}

pub(in crate::app::views::task_board) fn picker_panel<'a>(
    body: impl Into<Element<'a, Message>>,
    width: f32,
) -> iced::widget::Container<'a, Message> {
    container(opaque(body.into())).width(width).padding(6).style(picker_panel_style)
}

fn picker_panel_with_glass<'a>(
    body: impl Into<Element<'a, Message>>,
    width: f32,
    tokens: &ResolvedGlassTokens,
) -> Element<'a, Message> {
    let config = GlassSurfaceConfig {
        elevation: GlassElevation::Elevated,
        radius: tokens.radius_md.clamp(10.0, 14.0),
        show_top_specular: true,
        padding: Padding::from(6),
        ..Default::default()
    };
    let surface = glass_surface(container(body.into()).width(Length::Fill).into(), tokens, config);
    opaque(container(surface).width(width))
}

fn hairline_divider(tokens: Option<&ResolvedGlassTokens>) -> Element<'static, Message> {
    let color = tokens.map(|tokens| tokens.hairline);
    container(Space::new().width(Length::Fill).height(Length::Fixed(1.0)))
        .style(move |theme: &Theme| container::Style {
            background: Some(Background::Color(color.unwrap_or_else(|| {
                resolve_glass_tokens(theme, None, VisualQualityMode::Balanced, false, false)
                    .hairline
            }))),
            ..Default::default()
        })
        .into()
}

pub(in crate::app::views::task_board) fn choice<'a>(
    content: impl Into<Element<'a, Message>>,
    selected: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    let check: Element<'_, Message> =
        if selected { mark(Icon::Check) } else { Space::new().width(14).into() };
    button(
        row![container(content).width(Length::Fill), check].spacing(6).align_y(Alignment::Center),
    )
    .padding([5, 9])
    .width(Length::Fill)
    .style(quiet_action)
    .on_press_maybe(message)
    .into()
}

pub(in crate::app::views::task_board) fn options<'a>(
    items: Column<'a, Message>,
    max_height: f32,
) -> Element<'a, Message> {
    container(scrollable(items.padding([0, 7])).height(Length::Shrink).direction(
        scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4)),
    ))
    .max_height(max_height)
    .into()
}

pub(super) fn editor<'a>(
    app: &App,
    target: Field,
    content: impl Into<Element<'a, Message>>,
    enabled: bool,
    popup_width: f32,
    body: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let open = state.editor == Some(target) && state.toolbar.is_none();
    let anchor =
        trigger(content, enabled.then(|| event(Event::EditField((!open).then_some(target)))), open);
    if open {
        popup_with_glass(anchor, body(), popup_width, &app.appearance.glass_tokens)
    } else {
        anchor
    }
}

pub(super) fn search<'a>(placeholder: &str, query: &str) -> iced::widget::TextInput<'a, Message> {
    picker_search(placeholder, query).on_input(|text| event(Event::FieldInput(text)))
}

pub(in crate::app::views::task_board) fn picker_search<'a>(
    placeholder: &str,
    query: &str,
) -> iced::widget::TextInput<'a, Message> {
    settings_text_input(placeholder, query).id(PROPERTY_INPUT_ID).width(Length::Fill)
}

pub(super) fn task_type_editor<'a>(
    app: &App,
    i18n: I18n,
    current: AgentSchedulerTaskType,
    editable: bool,
    selected: &TextRow,
) -> Element<'a, Message> {
    let value = selectable_value(
        selected,
        task_type::icon(current),
        task_type::label(i18n, current),
        false,
    );
    editor(app, Field::TaskType, value, editable, 230.0, || {
        task_type_picker(app, i18n, current, editable)
    })
}

pub(super) fn task_type_picker<'a>(
    app: &App,
    i18n: I18n,
    current: AgentSchedulerTaskType,
    editable: bool,
) -> Element<'a, Message> {
    let input = &app.task_board.detail.input;
    column![
        search(i18n.__("搜索任务类型"), input),
        task_type_options(i18n, Some(current), input, |kind| {
            editable.then(|| event(Event::SetTaskType(kind)))
        }),
    ]
    .spacing(6)
    .into()
}

pub(in crate::app::views::task_board) fn task_type_value(
    i18n: I18n,
    kind: AgentSchedulerTaskType,
) -> Element<'static, Message> {
    value(task_type::icon(kind), task_type::label(i18n, kind), false)
}

pub(in crate::app::views::task_board) fn task_type_options<'a>(
    i18n: I18n,
    current: Option<AgentSchedulerTaskType>,
    input: &str,
    on_pick: impl Fn(AgentSchedulerTaskType) -> Option<Message>,
) -> Element<'a, Message> {
    let mut matches = task_type::matching(i18n, input).peekable();
    if matches.peek().is_none() {
        return container(
            text(i18n.__("没有匹配的任务类型")).size(13).style(settings_muted_text_style),
        )
        .padding([6, 8])
        .into();
    }
    let choices = column(
        matches
            .map(|kind| choice(task_type_value(i18n, kind), current == Some(kind), on_pick(kind))),
    );
    options(choices, 254.0)
}

pub(super) fn status<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    workflow: Option<&TaskWorkflow>,
    editable: bool,
    selected: &TextRow,
) -> Element<'a, Message> {
    editor(
        app,
        Field::Status,
        selectable_value(
            selected,
            task_status_marker(task.status),
            workflow_status_label(i18n, task.status, workflow),
            false,
        ),
        editable && workflow.is_some(),
        236.0,
        || status_picker(app, i18n, task.status, workflow, editable),
    )
}

pub(super) fn status_picker<'a>(
    app: &App,
    i18n: I18n,
    current: TaskStatus,
    workflow: Option<&TaskWorkflow>,
    editable: bool,
) -> Element<'a, Message> {
    let input = &app.task_board.detail.input;
    column![
        search(i18n.__("搜索状态"), input),
        status_options(i18n, Some(current), workflow, input, |status| {
            editable.then(|| event(Event::PickStatus(status)))
        }),
    ]
    .spacing(6)
    .into()
}

pub(in crate::app::views::task_board) fn workflow_status_label(
    i18n: I18n,
    status: TaskStatus,
    workflow: Option<&TaskWorkflow>,
) -> String {
    workflow.and_then(|workflow| workflow.status_definition(status)).map_or_else(
        || status_label(i18n, status),
        |definition| {
            if matches!(status, TaskStatus::Custom(_)) {
                definition.label.clone()
            } else {
                i18n.__(&definition.label).to_owned()
            }
        },
    )
}

pub(in crate::app::views::task_board) fn status_value(
    i18n: I18n,
    status: TaskStatus,
    workflow: Option<&TaskWorkflow>,
) -> Element<'static, Message> {
    value(task_status_marker(status), workflow_status_label(i18n, status, workflow), false)
}

pub(in crate::app::views::task_board) fn status_options<'a>(
    i18n: I18n,
    current: Option<TaskStatus>,
    workflow: Option<&TaskWorkflow>,
    input: &str,
    on_pick: impl Fn(TaskStatus) -> Option<Message>,
) -> Element<'a, Message> {
    status_options_matching(i18n, current, workflow, input, |_, _| true, on_pick)
}

pub(in crate::app::views::task_board) fn bulk_status_options<'a>(
    i18n: I18n,
    current: Option<TaskStatus>,
    workflow: Option<&TaskWorkflow>,
    input: &str,
    on_pick: impl Fn(TaskStatus) -> Option<Message>,
) -> Element<'a, Message> {
    status_options_matching(
        i18n,
        current,
        workflow,
        input,
        |_, role| role != StatusRole::Archived,
        on_pick,
    )
}

fn status_options_matching<'a>(
    i18n: I18n,
    current: Option<TaskStatus>,
    workflow: Option<&TaskWorkflow>,
    input: &str,
    include: impl Fn(TaskStatus, StatusRole) -> bool,
    on_pick: impl Fn(TaskStatus) -> Option<Message>,
) -> Element<'a, Message> {
    let query = input.trim().to_lowercase();
    let choices = workflow
        .into_iter()
        .flat_map(TaskWorkflow::selectable_statuses)
        .filter(|definition| include(definition.status, definition.role))
        .filter_map(|definition| {
            let status = definition.status;
            let name = workflow_status_label(i18n, status, workflow);
            name.to_lowercase().contains(&query).then(|| {
                choice(
                    value(task_status_marker(status), name, false),
                    current == Some(status),
                    on_pick(status),
                )
            })
        })
        .collect::<Vec<_>>();
    if choices.is_empty() {
        options(column![container(muted(i18n.__("无匹配选项"))).padding([6, 9])], 292.0)
    } else {
        options(column(choices).spacing(2), 292.0)
    }
}

pub(super) fn assignee<'a>(
    app: &'a App,
    i18n: I18n,
    current: &'a str,
    editable: bool,
    selected: &TextRow,
) -> Element<'a, Message> {
    let (marker, label, unset) = assignee_display(i18n, current);
    editor(
        app,
        Field::Assignee,
        selectable_value(selected, marker, label, unset),
        editable,
        250.0,
        || assignee_picker(app, i18n, current, editable),
    )
}

pub(super) fn assignee_picker<'a>(
    app: &App,
    i18n: I18n,
    current: &str,
    editable: bool,
) -> Element<'a, Message> {
    let input = &app.task_board.detail.input;
    let choices = assignee_options(
        app,
        &app.task_board.task_board_tasks,
        i18n,
        Some(current),
        input,
        &app.task_board.recent_assignees,
        app.task_board.work_viewer_id.as_deref(),
        |id| editable.then(|| event(Event::PickField(Field::Assignee, id))),
    );
    let input = assignee_search(i18n, input).on_input(|text| event(Event::FieldInput(text)));
    let input = if editable { input.on_submit(event(Event::SaveField)) } else { input };
    column![input, hairline_divider(Some(&app.appearance.glass_tokens)), choices].spacing(5).into()
}

pub(in crate::app::views::task_board) fn assignee_search<'a>(
    i18n: I18n,
    input: &str,
) -> iced::widget::TextInput<'a, Message> {
    picker_search(i18n.__("分配给…"), input).style(|theme, status| {
        let mut style = settings_text_input_style(theme, status);
        style.background = Color::TRANSPARENT.into();
        style.border = iced::Border::default();
        style
    })
}

pub(in crate::app::views::task_board) fn assignee_avatar(
    app: &App,
    i18n: I18n,
    id: &str,
) -> Element<'static, Message> {
    if id.trim().is_empty() {
        return mark(Icon::Person);
    }
    app.agents_settings
        .entries
        .iter()
        .find(|agent| id == agent.key || id == agent.label)
        .map_or_else(
            || discussion::avatar_with_size(display_author(i18n, id), 20),
            |agent| agent_avatar(app, agent),
        )
}

fn agent_avatar(
    app: &App,
    agent: &desktop_settings_agents::state::DelegateAgentSettingsEntry,
) -> Element<'static, Message> {
    let backend = match &agent.runtime {
        AgentRuntime::Native => None,
        AgentRuntime::Acp { backend } => Some(backend.as_str()),
    };
    let backend_icon = backend.and_then(|key| app.acp_settings.icons.get(key));
    let icon = agent_icons::profile(
        agent.icon.as_deref(),
        &agent.key,
        backend,
        backend_icon.map(String::as_str),
        14.0,
    )
    .unwrap_or_else(|| mark(Icon::Robot));
    container(icon).center_x(20).center_y(20).style(settings_icon_tile_style).into()
}

pub(in crate::app::views::task_board) fn assignee_value(
    i18n: I18n,
    current: &str,
) -> Element<'static, Message> {
    let (marker, label, unset) = assignee_display(i18n, current);
    value(marker, label, unset)
}

fn assignee_display(i18n: I18n, current: &str) -> (Element<'static, Message>, &str, bool) {
    if current.trim().is_empty() {
        (mark(Icon::Person), i18n.__("未分配"), true)
    } else {
        let name = display_author(i18n, current);
        (discussion::avatar_with_size(name, 20), name, false)
    }
}

pub(in crate::app::views::task_board) fn assignee_options<'a>(
    app: &App,
    candidates: &[Task],
    i18n: I18n,
    current: Option<&str>,
    input: &str,
    recent: &[String],
    assign_to_self: Option<&str>,
    on_pick: impl Fn(String) -> Option<Message>,
) -> Element<'a, Message> {
    let query = input.trim().to_lowercase();
    let matches = |name: &str| {
        display_author(i18n, name).to_lowercase().contains(&query)
            || name.to_lowercase().contains(&query)
    };
    let known_agents = app
        .agents_settings
        .entries
        .iter()
        .filter(|entry| !entry.label.trim().is_empty())
        .map(|entry| (entry.label.as_str(), entry))
        .collect::<std::collections::BTreeMap<_, _>>();
    let names = candidates
        .iter()
        .map(|task| task.assignee.as_str())
        .chain(app.task_board.work_viewer_id.as_deref())
        .chain(current)
        .filter(|name| !name.trim().is_empty() && !known_agents.contains_key(name) && matches(name))
        .collect::<std::collections::BTreeSet<_>>();
    let mut items = column![choice(
        assignee_value(i18n, ""),
        current.is_some_and(|current| current.trim().is_empty()),
        on_pick(String::new()),
    )]
    .spacing(2);
    if let Some(viewer) = assign_to_self.filter(|id| !id.trim().is_empty()) {
        items = items.push(choice(
            value(
                discussion::avatar_with_size(display_author(i18n, viewer), 20),
                i18n.__("指派给我"),
                false,
            ),
            current == Some(viewer),
            on_pick(viewer.to_owned()),
        ));
    }
    let recent = recent.iter().map(String::as_str).filter(|name| matches(name)).collect::<Vec<_>>();
    let agent_names = known_agents.keys().copied().filter(|name| matches(name)).collect::<Vec<_>>();
    for (heading, entries) in [
        (i18n.__("最近"), recent),
        (i18n.__("成员"), names.into_iter().collect::<Vec<_>>()),
        (i18n.__("智能体"), agent_names),
    ] {
        if !entries.is_empty() {
            items = items.push(container(muted(heading)).padding([6, 9]));
        }
        for id in entries {
            let label = if let Some(agent) = known_agents.get(id) {
                value(agent_avatar(app, agent), display_author(i18n, id), false)
            } else {
                assignee_value(i18n, id)
            };
            items = items.push(choice(label, current == Some(id), on_pick(id.to_owned())));
        }
    }
    options(items, 285.0)
}

pub(super) fn priority(
    app: &App,
    i18n: I18n,
    current: u32,
    editable: bool,
    selected: &TextRow,
) -> Element<'static, Message> {
    let level = WorkPriorityLevel::for_priority(current);
    let value = selectable_value(
        selected,
        super::super::work_filter_picker::priority_marker(level),
        i18n.__(level.label()),
        false,
    );
    editor(app, Field::Priority, value, editable, 204.0, || {
        priority_picker(app, i18n, current, editable)
    })
}

pub(super) fn priority_picker<'a>(
    app: &App,
    i18n: I18n,
    current: u32,
    editable: bool,
) -> Element<'a, Message> {
    let input = search(i18n.__("输入数字"), &app.task_board.detail.input);
    let input = if editable && app.task_board.detail.input.trim().parse::<u32>().is_ok() {
        input.on_submit(event(Event::SaveField))
    } else {
        input
    };
    priority_options(i18n, Some(current), |rank| {
        editable.then(|| event(Event::PickField(Field::Priority, rank.to_string())))
    })
    .push(hairline_divider(Some(&app.appearance.glass_tokens)))
    .push(input)
    .into()
}

pub(in crate::app::views::task_board) fn priority_value(
    i18n: I18n,
    priority: u32,
) -> Element<'static, Message> {
    let level = WorkPriorityLevel::for_priority(priority);
    value(super::super::work_filter_picker::priority_marker(level), i18n.__(level.label()), false)
}

pub(in crate::app::views::task_board) fn priority_options<'a>(
    i18n: I18n,
    current: Option<u32>,
    on_pick: impl Fn(u32) -> Option<Message>,
) -> Column<'a, Message> {
    priority_picker_options(i18n, current, false, on_pick)
}

pub(in crate::app::views::task_board) fn priority_picker_options<'a>(
    i18n: I18n,
    current: Option<u32>,
    show_badge: bool,
    on_pick: impl Fn(u32) -> Option<Message>,
) -> Column<'a, Message> {
    let level = current.map(WorkPriorityLevel::for_priority);
    column(WorkPriorityLevel::ALL.into_iter().zip([999, 100, 250, 500, 750]).map(
        |(candidate, rank)| {
            let selected = level == Some(candidate);
            let rank = current.filter(|_| selected).unwrap_or(rank);
            let value = if show_badge {
                desktop_task_board::board::task_priority_badge(i18n, rank)
            } else {
                priority_value(i18n, rank)
            };
            choice(value, selected, on_pick(rank))
        },
    ))
    .spacing(2)
}

pub(super) fn calendar<'a>(
    app: &App,
    i18n: I18n,
    date: Option<NaiveDate>,
    empty: &str,
    clear: Option<Message>,
    pick: impl Fn(NaiveDate) -> Message,
) -> Element<'a, Message> {
    calendar_picker(
        i18n,
        app.task_board.detail.calendar_month,
        date,
        empty,
        clear,
        |offset| event(Event::ShiftCalendar(offset)),
        pick,
    )
}

pub(in crate::app::views::task_board) fn calendar_picker<'a>(
    i18n: I18n,
    month: Option<NaiveDate>,
    date: Option<NaiveDate>,
    empty: &str,
    clear: Option<Message>,
    shift: impl Fn(i32) -> Message,
    pick: impl Fn(NaiveDate) -> Message,
) -> Element<'a, Message> {
    calendar_picker_for_selection(i18n, month, Some(date), empty, clear, shift, pick)
}

pub(in crate::app::views::task_board) fn calendar_picker_for_selection<'a>(
    i18n: I18n,
    month: Option<NaiveDate>,
    common_date: Option<Option<NaiveDate>>,
    empty: &str,
    clear: Option<Message>,
    shift: impl Fn(i32) -> Message,
    pick: impl Fn(NaiveDate) -> Message,
) -> Element<'a, Message> {
    let today = Local::now().date_naive();
    let date = common_date.flatten();
    let month = month.unwrap_or(today);
    let month = month.with_day(1).unwrap_or(month);
    column![
        choice(
            text(empty.to_owned()).size(13).style(settings_muted_text_style),
            common_date == Some(None),
            clear
        ),
        hairline_divider(None),
        calendar_month(
            i18n,
            month,
            CalendarSelection { today, start: date, end: date },
            shift,
            pick
        ),
    ]
    .spacing(6)
    .into()
}

pub(super) fn date(
    app: &App,
    i18n: I18n,
    raw: Option<&str>,
    target: Field,
    editable: bool,
    mark_overdue: bool,
    selected: &TextRow,
) -> Element<'static, Message> {
    let date = raw.and_then(|day| day.parse::<NaiveDate>().ok());
    let overdue = mark_overdue
        && target == Field::DueDate
        && date.is_some_and(|date| date < Local::now().date_naive());
    let empty =
        i18n.__(if target == Field::DueDate { "无截止日期" } else { "无开始日期" });
    let label = date_label(i18n, raw.unwrap_or(empty));
    let unset = raw.is_none();
    let summary = row![
        container(mark(Icon::Calendar)).width(20).align_x(Alignment::Center),
        selected.styled(label, 13.0, Length::Shrink, move |theme: &Theme| {
            if overdue {
                text::Style { color: Some(theme.extended_palette().danger.base.color) }
            } else if unset {
                settings_muted_text_style(theme)
            } else {
                text::Style::default()
            }
        }),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    editor(app, target, summary, editable, 252.0, || date_picker(app, i18n, raw, target, editable))
}

pub(in crate::app::views::task_board) fn date_label(i18n: I18n, raw: &str) -> String {
    raw.parse::<NaiveDate>()
        .ok()
        .filter(|date| date.year() == Local::now().year())
        .and_then(|date| i18n.format("%u月%u日", &[date.month().into(), date.day().into()]).ok())
        .unwrap_or_else(|| raw.to_owned())
}

pub(super) fn date_picker<'a>(
    app: &App,
    i18n: I18n,
    raw: Option<&str>,
    target: Field,
    editable: bool,
) -> Element<'a, Message> {
    let date = raw.and_then(|day| day.parse::<NaiveDate>().ok());
    let empty =
        i18n.__(if target == Field::DueDate { "无截止日期" } else { "无开始日期" });
    calendar(app, i18n, date, empty, editable.then(|| event(Event::ClearField)), move |date| {
        event(Event::PickField(target, date.to_string()))
    })
}

pub(super) fn date_shortcuts(
    i18n: I18n,
    raw: Option<&str>,
    target: Field,
    editable: bool,
) -> Element<'static, Message> {
    date_shortcut_options(i18n, editable && raw.is_some(), None, |date| {
        date.map_or_else(
            || editable.then(|| event(Event::PickField(target, String::new()))),
            |date| editable.then(|| event(Event::PickField(target, date.to_string()))),
        )
    })
    .into()
}

pub(in crate::app::views::task_board) fn date_shortcut_options<'a>(
    i18n: I18n,
    allow_clear: bool,
    choose_date: Option<Message>,
    on_pick: impl Fn(Option<NaiveDate>) -> Option<Message>,
) -> Column<'a, Message> {
    let today = Local::now().date_naive();
    let shortcut = |label: &'static str, message| {
        button(text(i18n.__(label)).size(13).width(Length::Fill))
            .width(Length::Fill)
            .padding([7, 10])
            .style(quiet_action)
            .on_press_maybe(message)
    };
    let shortcuts =
        column([("今天", 0), ("明天", 1), ("下周", 7)].into_iter().map(|(label, days)| {
            let date = today.checked_add_days(Days::new(days));
            shortcut(label, date.and_then(|date| on_pick(Some(date)))).into()
        }))
        .spacing(2);
    let shortcuts = if let Some(message) = choose_date {
        shortcuts.push(shortcut("选择日期…", Some(message)))
    } else {
        shortcuts
    };
    shortcuts
        .push(hairline_divider(None))
        .push(shortcut("清除日期", if allow_clear { on_pick(None) } else { None }))
}

pub(in crate::app::views::task_board) fn label_color(label: &AgentSchedulerTaskLabelDto) -> Color {
    catalog::palette_color(&label.color)
        .or_else(|| {
            let value = u32::from_str_radix(label.color.strip_prefix('#')?, 16).ok()?;
            Some(Color::from_rgb8((value >> 16) as u8, (value >> 8) as u8, value as u8))
        })
        .unwrap_or(Color::from_rgb8(74, 119, 220))
}

pub(in crate::app::views::task_board) fn label_value(
    label: &AgentSchedulerTaskLabelDto,
) -> Element<'static, Message> {
    value(catalog::color_dot(label_color(label), 9.0), &label.name, false)
}

pub(in crate::app::views::task_board) fn catalog_field<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    editable: bool,
    field: Field,
) -> Element<'a, Message> {
    catalog_field_with_selection(app, i18n, task, editable, field, None)
}

pub(super) fn catalog_field_with_selection<'a>(
    app: &'a App,
    i18n: I18n,
    task: &'a Task,
    editable: bool,
    field: Field,
    text_row: Option<&TextRow>,
) -> Element<'a, Message> {
    use desktop_settings_shell::SystemTab;

    let board = &app.task_board;
    let version = match field {
        Field::Versions(field) => Some(field),
        _ => None,
    };
    let (
        mut definitions,
        selected,
        pending,
        add_text,
        remove_text,
        search_text,
        create_text,
        manage_text,
        tab,
        create,
    ) = if let Some(version) = version {
        (
            board.task_releases.iter().map(|release| &release.definition).collect::<Vec<_>>(),
            task.version_ids(version),
            board.task_release_save_in_progress,
            version.add_label(),
            if version == TaskVersionField::Affected {
                "移除影响版本"
            } else {
                "移除发布版本"
            },
            "查找或创建发布版本",
            "新建发布版本",
            "管理发布版本",
            SystemTab::TaskReleases,
            Event::CreateRelease,
        )
    } else if field == Field::Modules {
        (
            board.task_modules.iter().map(|module| &module.definition).collect::<Vec<_>>(),
            board.task_board_draft.module_ids.as_deref().unwrap_or(&task.module_ids),
            board.task_module_save_in_progress,
            "添加模块",
            "移除模块",
            "查找或创建模块",
            "新建模块",
            "管理任务模块",
            SystemTab::TaskModules,
            Event::CreateModule,
        )
    } else {
        (
            board.task_labels.iter().collect(),
            board.task_board_draft.label_ids.as_deref().unwrap_or(&task.label_ids),
            board.task_label_save_in_progress,
            "添加标签",
            "移除标签",
            "查找或创建标签",
            "新建标签",
            "管理任务标签",
            SystemTab::TaskLabels,
            Event::CreateLabel,
        )
    };
    let set = |id, selected| match field {
        Field::Versions(field) => Event::SetRelease { field, id, selected },
        Field::Modules => Event::SetModule { id, selected },
        _ => Event::SetLabel { id, selected },
    };
    let enabled = editable && pending.is_none();
    let open = board.detail.editor == Some(field);
    let toggle = || enabled.then(|| event(Event::EditField((!open).then_some(field))));
    let chips = definitions
        .iter()
        .copied()
        .filter(|tag| selected.contains(&tag.id))
        .map(|tag| {
            const REMOVE_BUTTON_WIDTH: f32 = 18.0;

            let color = label_color(tag);
            let label = SingleLineLabel::new(tag.name.clone(), 12.0).shrink();
            let label = match text_row {
                Some(selected) => selected.single_line(label),
                None => label,
            };
            let label = button(label).padding(3).style(quiet_action).on_press_maybe(toggle());
            let remove_action = enabled.then(|| event(set(tag.id.clone(), false)));
            let remove = discussion::with_tooltip(
                button(icon_svg(Icon::X, 12.0).style(muted_icon))
                    .width(REMOVE_BUTTON_WIDTH)
                    .padding(3)
                    .style(quiet_action)
                    .on_press_maybe(remove_action),
                i18n.__(remove_text),
            );
            container(stack![
                container(label).padding(iced::padding::right(REMOVE_BUTTON_WIDTH)),
                container(remove).align_right(Length::Fill).center_y(Length::Fill),
            ])
            .padding([0, 1])
            .style(move |theme: &Theme| {
                container::Style::default()
                    .background(color.scale_alpha(0.16))
                    .color(theme.palette().text)
                    .border(iced::border::rounded(12.0))
            })
            .into()
        })
        .collect::<Vec<Element<'_, Message>>>();
    let anchor: Element<'a, Message> = if chips.is_empty() {
        let label = i18n.__(add_text);
        let contents = match text_row {
            Some(selected) => selectable_value(selected, mark(Icon::Plus), label, true),
            None => value(mark(Icon::Plus), label, true),
        };
        trigger(contents, toggle(), open)
    } else {
        let add = discussion::with_tooltip(
            button(mark(Icon::Plus)).padding(4).style(quiet_action).on_press_maybe(toggle()),
            i18n.__(add_text),
        );
        container(row(chips).push(add).spacing(4).align_y(Alignment::Center).wrap())
            .width(Length::Fill)
            .padding(iced::Padding::new(4.0).left(7).right(0))
            .into()
    };
    if !open {
        return anchor;
    }
    let body = {
        let input = &board.detail.input;
        let add = (enabled && can_create_label(definitions.iter().copied(), input))
            .then(|| event(create));
        let tabs: Option<Element<'a, Message>> = version.map(|version| {
            desktop_task_board::board::release_tabs(
                i18n,
                version,
                board.detail.release_status,
                |status| event(Event::PickReleaseStatus(status)),
            )
            .into()
        });
        if tabs.is_some() {
            definitions.retain(|definition| {
                board.task_releases.iter().any(|release| {
                    release.definition.id == definition.id
                        && release.status == board.detail.release_status
                })
            });
        }
        let items = label_choices(
            i18n,
            definitions,
            selected,
            input,
            add.clone().map(|message| (create_text, message)),
            |id, selected| enabled.then(|| event(set(id, selected))),
        );
        column![search(i18n.__(search_text), input).on_submit_maybe(add)]
            .extend(tabs)
            .push(options(items, 245.0))
            .push(hairline_divider(Some(&app.appearance.glass_tokens)))
            .push(choice(
                value(mark(Icon::Sliders), i18n.__(manage_text), false),
                false,
                Some(Message::View(Box::new(ViewMessage::OpenSystemSettingsTab(tab)))),
            ))
            .spacing(5)
    };
    popup_with_glass(anchor, body, 248.0, &app.appearance.glass_tokens)
}

pub(in crate::app::views::task_board) fn can_create_label<'a>(
    labels: impl IntoIterator<Item = &'a AgentSchedulerTaskLabelDto>,
    input: &str,
) -> bool {
    let query = input.trim().to_lowercase();
    !query.is_empty() && !labels.into_iter().any(|label| label.name.to_lowercase() == query)
}

pub(in crate::app::views::task_board) fn label_choices<'a, 'catalog>(
    i18n: I18n,
    labels: impl IntoIterator<Item = &'catalog AgentSchedulerTaskLabelDto>,
    selected: &[String],
    input: &str,
    add: Option<(&'static str, Message)>,
    on_pick: impl Fn(String, bool) -> Option<Message>,
) -> Column<'a, Message> {
    let query = input.trim().to_lowercase();
    let mut choices = Vec::new();
    for label in labels {
        let checked = selected.contains(&label.id);
        if (!label.archived || checked) && label.name.to_lowercase().contains(&query) {
            choices.push(choice(label_value(label), checked, on_pick(label.id.clone(), !checked)));
        }
    }
    if let Some((title, add)) = add {
        choices.push(choice(
            value(mark(Icon::Plus), format!("{} · {}", i18n.__(title), input.trim()), false),
            false,
            Some(add),
        ));
    }
    if choices.is_empty() {
        column![container(muted(i18n.__("无匹配选项"))).padding([6, 9])]
    } else {
        column(choices).spacing(2)
    }
}

#[cfg(test)]
#[path = "property_rows_tests.rs"]
mod property_rows_tests;
