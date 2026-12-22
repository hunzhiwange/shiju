use crate::app::components::system_settings_common::{icon_svg, rounded_action_btn_style};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::task_status_marker;
use desktop_task_board::message::AdvancedWorkFilterAction;
use desktop_task_board::task_type;
use desktop_task_board::work_views::{
    ExecutionAgent, SavedWorkView, WorkFilterField, WorkToolbarMenu, WorkViewFilter,
};
use desktop_task_model::{DEFAULT_TASK_WORKFLOW_ID, TaskStatus};
use desktop_ui_controls::{
    overlays::BelowOverlay, single_line_label::SingleLineLabel,
    system_settings_common::icons::icon_btn_svg_style, tooltip::tooltip_dark_style,
};
use iced::widget::{Row, button, column, container, row, text, tooltip};
use iced::{Alignment, Element, Length, Padding};

use super::work_filter_picker::{
    agent_choices, field_label, filter_fields, priority_label, priority_marker,
};

pub(super) fn with_controls<'a>(
    app: &'a App,
    i18n: I18n,
    toolbar: Row<'a, Message>,
    saved: Option<&SavedWorkView>,
    actions: Option<Row<'a, Message>>,
    narrow: bool,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let filter = &board.work_filter;
    let active = *filter != WorkViewFilter::default();
    let chips = if active { chips(app, i18n, filter) } else { Vec::new() };
    let mut toolbar = toolbar.push(filter_menu(app, i18n, active, chips.len(), narrow));
    if active {
        toolbar = toolbar.push(
            button(container(text(i18n.__("重置")).size(13)).center_y(Length::Fill))
                .height(32)
                .padding([0, 9])
                .style(super::style::quiet_action)
                .on_press(TaskBoardMessage::ClearWorkFilter.into()),
        );
    }
    let mode = board.work_display_mode();
    let display = board.work_display_profiles();
    let has_changes = saved.is_some_and(|saved| saved.has_changes(filter, mode, display));
    if !board.work_view_name_editing && has_changes {
        toolbar = toolbar.push(
            button(container(text(i18n.__("保存修改")).size(13)).center_y(Length::Fill))
                .height(32)
                .padding([0, 10])
                .style(super::style::filter_save_button)
                .on_press(TaskBoardMessage::SaveAppliedWorkFilter.into()),
        );
    }
    if (active || has_changes)
        && app.navigation_tabs.project_path.is_some()
        && !board.work_view_name_editing
    {
        toolbar = toolbar.push(
            button(container(text(i18n.__("保存为视图")).size(13)).center_y(Length::Fill))
                .height(32)
                .padding([0, 9])
                .style(move |theme, status| {
                    if has_changes {
                        super::style::quiet_action(theme, status)
                    } else {
                        super::style::filter_save_button(theme, status)
                    }
                })
                .on_press(TaskBoardMessage::SaveWorkFilterAsView.into()),
        );
    }
    let toolbar = toolbar.wrap().vertical_spacing(5);
    let header: Element<'_, Message> = match actions {
        Some(actions) => row![container(toolbar).width(Length::Fill), actions]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        None => toolbar.into(),
    };
    let mut content = column![header].spacing(6);
    if !chips.is_empty() {
        content = content.push(
            container(row(chips).spacing(6).align_y(Alignment::Center).wrap().vertical_spacing(5))
                .padding(Padding::ZERO.bottom(6)),
        );
    }
    content.into()
}

fn filter_menu(
    app: &App,
    i18n: I18n,
    active: bool,
    count: usize,
    narrow: bool,
) -> Element<'_, Message> {
    let current = app.task_board.work_toolbar_menu;
    let open = matches!(current, Some(WorkToolbarMenu::Filter | WorkToolbarMenu::AdvancedFilter));
    let mut label = row![icon_svg(Icon::Funnel, 16.0).style(icon_btn_svg_style)]
        .spacing(4)
        .align_y(Alignment::Center);
    if count != 0 {
        label = label.push(
            container(text(count.to_string()).size(11))
                .padding([1, 4])
                .style(super::style::filter_count_surface),
        );
    }
    let anchor = button(container(label).center_y(Length::Fill))
        .height(32)
        .padding([0, 8])
        .style(move |theme, status| {
            super::style::toolbar_icon_button(theme, status, open || active)
        })
        .on_press(
            TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(WorkToolbarMenu::Filter))
                .into(),
        );
    let popup = match current {
        Some(WorkToolbarMenu::Filter) => super::work_filter_picker::view(app, narrow),
        Some(WorkToolbarMenu::AdvancedFilter) => super::work_filter_advanced::view(app, i18n),
        _ => {
            return tooltip(anchor, text(i18n.__("筛选")).size(12), tooltip::Position::Bottom)
                .gap(5)
                .padding(7)
                .style(tooltip_dark_style)
                .into();
        }
    };
    BelowOverlay::new(anchor, popup)
        .show(true)
        .within_window()
        .gap(5.0)
        .dismiss_on_escape()
        .on_close(TaskBoardMessage::ShowWorkToolbarMenu(None).into())
        .into()
}

fn chips(app: &App, i18n: I18n, filter: &WorkViewFilter) -> Vec<Element<'static, Message>> {
    let workflow = app
        .task_board
        .task_board_settings
        .workflow()
        .or_else(|| desktop_task_model::task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID));
    filter_fields(app)
        .into_iter()
        .filter_map(|(field, icon)| {
            let label = value_summary(app, i18n, &field, filter)?;
            let value = match &field {
                WorkFilterField::TaskType => {
                    row(filter.task_types.iter().take(3).copied().map(task_type::icon))
                        .push(value_text(label))
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into()
                }
                WorkFilterField::Status => {
                    let markers = filter
                        .status_keys
                        .iter()
                        .filter_map(|key| {
                            workflow.as_ref()?.statuses.iter().find(|status| status.key() == key)
                        })
                        .take(3)
                        .map(|status| task_status_marker(status.status));
                    row(markers)
                        .push(value_text(label))
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into()
                }
                WorkFilterField::Priority => {
                    row(filter.priority_levels.iter().take(3).copied().map(priority_marker))
                        .push(value_text(label))
                        .spacing(4)
                        .align_y(Alignment::Center)
                        .into()
                }
                WorkFilterField::Date => {
                    let range = filter.date.map_or(label, |date| {
                        super::work_filter_date::range_label(i18n, date.range)
                    });
                    container(SingleLineLabel::new(range, 13.0).shrink()).max_width(220).into()
                }
                _ => value_text(label),
            };
            Some(chip(app, i18n, field, icon, value))
        })
        .collect()
}

pub(super) fn value_summary(
    app: &App,
    i18n: I18n,
    field: &WorkFilterField,
    filter: &WorkViewFilter,
) -> Option<String> {
    let excluded_label = |value: String, excluded| {
        if excluded { format!("{} {value}", i18n.__("排除")) } else { value }
    };
    match field {
        WorkFilterField::TaskType => {
            let label = match filter.task_types.as_slice() {
                [] => return None,
                [kind] => task_type::label(i18n, *kind).to_owned(),
                kinds => count(i18n, "%u 个任务类型", kinds.len()),
            };
            Some(excluded_label(label, filter.task_type_excluded))
        }
        WorkFilterField::Status => {
            let label = match filter.status_keys.as_slice() {
                [] => return None,
                [key] => app
                    .task_board
                    .task_board_settings
                    .workflow()
                    .or_else(|| desktop_task_model::task_workflow_by_id(DEFAULT_TASK_WORKFLOW_ID))
                    .and_then(|workflow| {
                        workflow.statuses.into_iter().find(|status| status.key() == key)
                    })
                    .map_or_else(
                        || key.clone(),
                        |status| {
                            desktop_i18n::tasks::status_label(
                                i18n,
                                &status.label,
                                matches!(status.status, TaskStatus::Custom(_)),
                            )
                        },
                    ),
                keys => count(i18n, "%u 个状态", keys.len()),
            };
            Some(excluded_label(label, filter.status_excluded))
        }
        WorkFilterField::AgentRunning => filter
            .agent_running
            .map(|running| i18n.__(if running { "运行中" } else { "空闲" }).to_owned()),
        WorkFilterField::ReadState => filter.unread_only.then(|| i18n.__("未读").to_owned()),
        WorkFilterField::Priority => {
            let range = match (filter.priority_min, filter.priority_max) {
                (Some(min), Some(max)) if min == max => Some(min.to_string()),
                (Some(min), Some(max)) => Some(format!("{min}–{max}")),
                (Some(min), None) => Some(format!("≥ {min}")),
                (None, Some(max)) => Some(format!("≤ {max}")),
                (None, None) => None,
            };
            if filter.priority_levels.is_empty() {
                return range;
            }
            let label = priority_label(i18n, &filter.priority_levels, filter.priority_excluded);
            Some(range.map_or_else(|| label.clone(), |range| format!("{label} · {range}")))
        }
        WorkFilterField::Date => filter.date.map(|date| {
            let range = super::work_filter_date::range_label(i18n, date.range);
            format!("{} · {range}", i18n.__(date.field.label()))
        }),
        WorkFilterField::Scope(scope) => filter
            .scopes
            .get(scope)
            .filter(|selection| !selection.values.is_empty())
            .map(|selection| super::work_filter_scope::summary(app, i18n, *scope, selection)),
        WorkFilterField::Agent => match filter.agents.as_slice() {
            [] => None,
            [agent] => {
                let (key, id) = match agent {
                    ExecutionAgent::Builtin { id } => (format!("builtin:{id}"), id),
                    ExecutionAgent::Acp { id } => (format!("acp:{id}"), id),
                };
                Some(
                    agent_choices(app, i18n)
                        .into_iter()
                        .find(|(value, _)| *value == key)
                        .map_or_else(|| id.clone(), |(_, label)| label),
                )
            }
            agents => Some(count(i18n, "已选 %u 项", agents.len())),
        },
        WorkFilterField::Label => {
            let value = match filter.label_ids.as_slice() {
                [] => return None,
                [id] => app
                    .task_board
                    .task_labels
                    .iter()
                    .find(|label| &label.id == id)
                    .map_or_else(|| id.clone(), |label| label.name.clone()),
                ids => count(i18n, "已选 %u 项", ids.len()),
            };
            Some(excluded_label(value, filter.labels_excluded))
        }
        WorkFilterField::AffectedVersion | WorkFilterField::Release => {
            let (ids, excluded) = if *field == WorkFilterField::AffectedVersion {
                (&filter.affected_version_ids, filter.affected_versions_excluded)
            } else {
                (&filter.release_ids, filter.releases_excluded)
            };
            let value = match ids.as_slice() {
                [] => return None,
                [id] => app
                    .task_board
                    .task_releases
                    .iter()
                    .map(|release| &release.definition)
                    .find(|release| &release.id == id)
                    .map_or_else(|| id.clone(), |release| release.name.clone()),
                ids => count(i18n, "已选 %u 项", ids.len()),
            };
            Some(excluded_label(value, excluded))
        }
        WorkFilterField::Module => {
            let value = match filter.module_ids.as_slice() {
                [] => return None,
                [id] => app
                    .task_board
                    .task_modules
                    .iter()
                    .map(|module| &module.definition)
                    .find(|module| &module.id == id)
                    .map_or_else(|| id.clone(), |module| module.name.clone()),
                ids => count(i18n, "已选 %u 项", ids.len()),
            };
            Some(excluded_label(value, filter.modules_excluded))
        }
        WorkFilterField::Property(id) => {
            let property =
                app.task_board.task_properties.iter().find(|property| &property.id == id);
            let value = filter.properties.get(id);
            let unset = filter.unset_properties.contains(id);
            (value.is_some() || unset)
                .then(|| super::properties::filter_value_label(i18n, property, value, unset))
        }
        WorkFilterField::Advanced => filter
            .advanced
            .as_ref()
            .map(|group| group.condition_count())
            .filter(|count| *count > 0)
            .map(|size| count(i18n, "%u 个条件", size)),
    }
}

fn count(i18n: I18n, template: &str, count: usize) -> String {
    i18n.format(template, &[count.into()]).expect("valid filter count")
}

fn value_text(value: String) -> Element<'static, Message> {
    container(SingleLineLabel::new(value, 13.0).shrink()).max_width(138).into()
}

fn chip(
    app: &App,
    i18n: I18n,
    field: WorkFilterField,
    icon: Icon,
    value: Element<'static, Message>,
) -> Element<'static, Message> {
    let label = if field == WorkFilterField::Date {
        app.task_board.work_filter.date.map_or_else(
            || field_label(app, i18n, &field),
            |date| i18n.__(date.field.label()).to_owned(),
        )
    } else {
        field_label(app, i18n, &field)
    };
    let hint = i18n.format("移除%s筛选", &[label.as_str().into()]).expect("valid filter action");
    let advanced = field == WorkFilterField::Advanced;
    let remove = button(icon_svg(Icon::X, 12.0).style(icon_btn_svg_style))
        .padding(4)
        .style(rounded_action_btn_style)
        .on_press(TaskBoardMessage::RemoveWorkFilter(field).into());
    let remove = tooltip(
        remove,
        container(text(hint).size(12)).padding([5, 8]).style(tooltip_dark_style),
        tooltip::Position::Top,
    )
    .gap(5);
    let summary = row![
        icon_svg(icon, 13.0).style(icon_btn_svg_style),
        container(SingleLineLabel::new(label, 12.0).shrink()).max_width(100),
        value,
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    let summary: Element<'static, Message> = if advanced {
        button(summary)
            .padding([2, 3])
            .style(|theme, status| super::style::navigation_button(theme, status, false))
            .on_press(TaskBoardMessage::AdvancedWorkFilter(AdvancedWorkFilterAction::Open).into())
            .into()
    } else {
        summary.into()
    };
    container(row![summary, remove].spacing(5).align_y(Alignment::Center))
        .padding([4, 6])
        .style(super::style::filter_chip_surface)
        .into()
}
