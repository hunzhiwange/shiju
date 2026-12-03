//! 工作视图的组合筛选与个人保存操作。
use crate::app::components::system_settings_common::*;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::task_type;
use desktop_task_board::work_views::{WorkFilterField, WorkScopeField};
use iced::widget::{TextInput, button, column, container, row, scrollable, text};
use iced::{Element, Length};

pub(super) fn field<'a>(label: &str, value: &str, index: u8) -> TextInput<'a, Message> {
    settings_text_input(label, value)
        .on_input(move |value| TaskBoardMessage::WorkViewFieldChanged(index, value).into())
}

pub fn view(app: &App) -> Element<'_, Message> {
    let board = &app.task_board;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let action = |label: &'static str, message| {
        button(text(i18n.__(label)).size(13))
            .padding([7, 10])
            .style(rounded_action_btn_style)
            .on_press(Message::TaskBoard(message))
    };
    let priority = |value: Option<u32>| {
        value.map_or_else(|| i18n.__("不限").to_owned(), |value| value.to_string())
    };
    let agents = board.work_filter.agents.iter().map(|agent| match agent {
        desktop_task_board::work_views::ExecutionAgent::Builtin { id } => format!("builtin:{id}"),
        desktop_task_board::work_views::ExecutionAgent::Acp { id } => format!("acp:{id}"),
    }).collect::<Vec<_>>().join(", ");
    let summary = i18n.format(
        "状态 [%s] · 优先级 %s 至 %s · 智能体 [%s]",
        &[
            board.work_filter.status_keys.join(", ").into(),
            priority(board.work_filter.priority_min).into(),
            priority(board.work_filter.priority_max).into(),
            agents.into(),
        ],
    ).expect("valid work view summary template");
    let mut actions = row![].spacing(8);
    if board.work_filter != desktop_task_board::work_views::WorkViewFilter::default() {
        actions = actions.push(action(i18n.__("清除条件"), TaskBoardMessage::ClearWorkFilter));
    }
    let mut content = column![actions].spacing(8);
    if let Some(type_summary) = super::work_filter_bar::value_summary(
        app, i18n, &WorkFilterField::TaskType, &board.work_filter,
    ) {
        let markers = board.work_filter.task_types.iter().take(3).copied().map(task_type::icon);
        content = content.push(row(markers).push(text(type_summary).size(12))
            .spacing(5).align_y(iced::Alignment::Center));
    }
    content = content.push(text(summary).size(12));
    if !board.work_filter.label_ids.is_empty() {
        let labels = board.task_labels.iter()
            .filter(|label| board.work_filter.label_ids.contains(&label.id));
        content = content.push(
            row(labels.map(desktop_task_board::board::task_label_badge)).spacing(4).wrap()
        );
    }
    for ids in [&board.work_filter.affected_version_ids, &board.work_filter.release_ids] {
        if ids.is_empty() {
            continue;
        }
        let releases = board.task_releases.iter().map(|release| &release.definition)
            .filter(|release| ids.contains(&release.id));
        content = content.push(
            row(releases.map(desktop_task_board::board::task_label_badge)).spacing(4).wrap()
        );
    }
    if !board.work_filter.module_ids.is_empty() {
        let modules = board.task_modules.iter().map(|module| &module.definition)
            .filter(|module| board.work_filter.module_ids.contains(&module.id));
        content = content.push(
            row(modules.map(desktop_task_board::board::task_label_badge)).spacing(4).wrap()
        );
    }
    if !board.work_filter.properties.is_empty() || !board.work_filter.unset_properties.is_empty() {
        content = content.push(super::properties::filter_summary(app));
    }
    if board.work_editor_open {
        let mut fields = column![
            text(i18n.__("多项状态或智能体用英文逗号分隔。若选中多个标签，匹配任一即可。所有属性条件须同时满足。")).size(12),
            settings_field_label(i18n.__("任务类型")),
            container(super::work_filter_picker::task_type_operator(app, i18n)).max_width(256),
            container(super::work_filter_picker::scroll_options(
                super::work_filter_picker::field_options(app, i18n, &WorkFilterField::TaskType, ""), 140,
            )).max_width(256),
            super::work_filter_picker::status_operator(app, i18n),
            field(i18n.__("状态 key（空值不限）"), &board.work_status_input, 1),
            settings_field_label(i18n.__("智能体状态")),
            super::work_filter_picker::running_choices(app, i18n),
            settings_field_label(i18n.__("阅读状态")),
            super::work_filter_picker::unread_choice(app, i18n),
            settings_field_label(i18n.__("优先级")),
            super::work_filter_picker::priority_operator(app, i18n),
            super::work_filter_picker::priority_choices(app, i18n),
            field(i18n.__("最低优先级"), &board.work_min_input, 2),
            field(i18n.__("最高优先级"), &board.work_max_input, 3),
            settings_field_label(i18n.__("日期")),
            container(super::work_filter_date::choices(board, i18n)).max_width(256),
            field(i18n.__("智能体：builtin:标识, acp:标识"), &board.work_agent_input, 4),
        ]
        .spacing(8);
        if board.selected_work_view.is_none() {
            fields = fields.push(field(i18n.__("视图名称"), &board.work_view_name, 0));
        }
        for scope in [
            WorkScopeField::Project,
            WorkScopeField::ProjectStatus,
            WorkScopeField::DueDate,
            WorkScopeField::Resolution,
            WorkScopeField::Archive,
        ] {
            fields = fields
                .push(settings_field_label(i18n.__(scope.label())))
                .push(container(column![
                    super::work_filter_picker::scope_operator(app, i18n, scope),
                    super::work_filter_scope::choices(app, i18n, scope, ""),
                ].spacing(5)).max_width(256));
        }
        for (title, field) in [
            ("标签", WorkFilterField::Label),
            ("影响版本", WorkFilterField::AffectedVersion),
            ("发布", WorkFilterField::Release),
            ("模块", WorkFilterField::Module),
        ] {
            let available = match field {
                WorkFilterField::AffectedVersion | WorkFilterField::Release => !board.task_releases.is_empty(),
                WorkFilterField::Module => !board.task_modules.is_empty(),
                _ => !board.task_labels.is_empty(),
            };
            if !available {
                continue;
            }
            let operator = if let Some(version) = field.version_field() {
                super::work_filter_picker::release_operator(app, i18n, version)
            } else if field == WorkFilterField::Module {
                super::work_filter_picker::module_operator(app, i18n)
            } else {
                super::work_filter_picker::label_operator(app, i18n)
            };
            fields = fields.push(settings_field_label(i18n.__(title)))
                .push(container(operator).max_width(256))
                .push(container(super::work_filter_picker::field_options(app, i18n, &field, "")).max_width(256));
        }
        if !board.task_properties.is_empty()
            || !board.work_property_values.is_empty()
            || !board.work_unset_properties.is_empty()
        {
            fields = fields.push(settings_field_label(i18n.__("属性")))
                .push(super::properties::filter_editor(app));
        }
        let mut actions = row![
            action(i18n.__("应用筛选"), TaskBoardMessage::ApplyWorkFilter),
            button(text(i18n.__("另存视图")).size(13))
                .padding([7, 10])
                .style(primary_action_btn_style)
                .on_press(Message::TaskBoard(TaskBoardMessage::SaveWorkView(true))),
        ]
        .spacing(8);
        if board.selected_work_view.is_some() {
            actions = actions
                .push(action(i18n.__("保存修改"), TaskBoardMessage::SaveWorkView(false)))
                .push(action(i18n.__("删除视图"), TaskBoardMessage::DeleteWorkView));
        }
        content = content
            .push(scrollable(container(fields).padding([0, 7])).height(210).direction(
                scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new().width(4).scroller_width(4),
                ),
            ))
            .push(actions.wrap());
    }
    container(content).width(Length::Fill).padding(8).into()
}
