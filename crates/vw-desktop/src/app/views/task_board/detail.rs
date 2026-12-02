use super::style::{HEADER_HEIGHT, PANEL_INSET, SCROLL_INSET, muted_icon, quiet_action};
use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_divider, settings_error_banner, settings_modal_card, settings_modal_header,
    settings_muted_text_style, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::board::{task_status_marker, task_title};
use desktop_task_board::detail::{ATTACHMENT_INPUT_ID, Event, Field, SidebarSection};
use desktop_task_board::helpers::{execution::truncate_for_ui, logs::localized_log_message};
use desktop_task_model::{Task, TaskStatus, TaskWorkflow};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::settings_divider_style;
use iced::widget::{
    Column, Space, Svg, Text, button, column, container, keyed_column, responsive, row, scrollable,
    table, text,
};
use iced::{Alignment, Border, Element, Font, Length, Padding, Theme};
use std::hash::{DefaultHasher, Hash, Hasher};
use vw_api_agent_scheduler::AgentSchedulerTaskPropertyDto;

#[path = "detail/discussion.rs"]
pub(super) mod discussion;

#[path = "detail/property_rows.rs"]
pub(super) mod property_rows;

#[path = "detail/custom_properties.rs"]
pub(super) mod custom_properties;

#[path = "detail/sidebar.rs"]
mod sidebar;

const PROPERTIES_WIDTH: f32 = 280.0;
const PROPERTY_VALUE_INSET: f32 = 7.0;
const CONTENT_WIDTH: f32 = 840.0;
const CONTENT_INSET: f32 = 24.0;

pub(super) fn view<'a>(app: &'a App, task: &'a Task) -> Element<'a, Message> {
    let mut hasher = DefaultHasher::new();
    task.id.hash(&mut hasher);
    keyed_column([(
        hasher.finish(),
        responsive(move |size| layout(app, task, size.width >= PROPERTIES_WIDTH + 400.0)).into(),
    )])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn layout<'a>(app: &'a App, task: &'a Task, wide: bool) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let workflow = app.task_board.task_board_settings.workflow();
    let project = app.navigation_tabs.project_path.as_deref().unwrap_or("");
    let project_name = if project.is_empty() {
        i18n.__("项目").to_owned()
    } else {
        desktop_workspace::basic::display_name_for_path(
            &app.workspace_state.recent_projects_meta,
            project,
        )
    };
    let project_label = container(
        row![icon(Icon::FolderClosed), SingleLineLabel::new(project_name.clone(), 13.0)]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .style(|theme| container::Style {
        text_color: settings_muted_text_style(theme).color,
        ..Default::default()
    })
    .clip(true);
    let mut header = row![
        action(Icon::ArrowLeft, i18n.__("返回"), TaskBoardMessage::CloseTaskLogs),
        project_label,
    ];
    if app.task_board.work_viewer_id.is_some() {
        let subscribed = app.task_board.work_task_subscribed(&task.id);
        header = header.push(action(
            Icon::Eye,
            i18n.__(if subscribed { "取消订阅" } else { "订阅任务" }),
            TaskBoardMessage::ToggleWorkSubscription(task.id.clone()),
        ));
    }
    let header = header
        .push(toolbar_action(Icon::ArrowRepeat, i18n.__("刷新")).on_press_maybe(
            (!app.task_board.detail.write_pending()).then_some(event(Event::Reload)),
        ))
        .spacing(6)
        .align_y(Alignment::Center);
    let header = container(header)
        .padding([0.0, PANEL_INSET - 8.0])
        .width(Length::Fill)
        .height(HEADER_HEIGHT)
        .align_y(Alignment::Center)
        .style(super::style::sidebar_surface);

    let identity = row![
        task_status_marker(task.status),
        muted(&task.id).wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut content = column![
        column![
            identity,
            heading(task_title(task), if wide { 30 } else { 25 })
                .line_height(1.2)
                .wrapping(text::Wrapping::WordOrGlyph),
        ]
        .spacing(8),
    ]
    .spacing(22)
    .width(Length::Fill);
    if !task.prompt.trim().is_empty() {
        content = content.push(
            column![
                heading(i18n.__("任务需求"), 15),
                text(task.prompt.trim())
                    .size(14)
                    .line_height(1.55)
                    .wrapping(text::Wrapping::WordOrGlyph),
            ]
            .spacing(8),
        );
    }
    let reason = match task.status {
        TaskStatus::Failed => task.last_error.as_deref(),
        TaskStatus::Paused => task.pause_reason.as_deref(),
        _ => None,
    };
    if let Some(reason) = reason.filter(|reason| !reason.trim().is_empty()) {
        content = content.push(
            container(
                row![
                    task_status_marker(task.status),
                    text(reason).size(13).wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(surface),
        );
    }
    if let Some(dependencies) = app.task_board.blocked_task_dependencies.get(&task.id) {
        let label = i18n
            .format("等待任务依赖 · %s", &[dependencies.join("、").into()])
            .expect("valid dependency message");
        content = content.push(text(label).size(13).wrapping(text::Wrapping::WordOrGlyph));
    }
    content = content.push(
        column![
            settings_divider(),
            activity(app, i18n, task),
            discussion::comments(app, i18n, task)
        ]
        .spacing(14)
        .width(Length::Fill),
    );

    let properties_header = sidebar::header(app, i18n);
    let sidebar = sidebar_body(app, task, project, project_name, workflow);
    let composer = discussion::composer(app, i18n, task);
    let page: Element<'_, Message> = if wide {
        row![
            column![
                header,
                settings_divider(),
                scroll(content_lane(content, [28.0, CONTENT_INSET])),
                container(content_lane(
                    composer,
                    Padding { top: 8.0, bottom: 16.0, left: CONTENT_INSET, right: CONTENT_INSET }
                ))
                .padding([0.0, SCROLL_INSET])
                .width(Length::Fill),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
            container(Space::new()).width(1).height(Length::Fill).style(settings_divider_style),
            container(column![
                container(properties_header)
                    .height(HEADER_HEIGHT)
                    .align_y(Alignment::Center)
                    .padding([0.0, PANEL_INSET]),
                settings_divider(),
                scroll(container(sidebar).padding([14.0, PANEL_INSET - SCROLL_INSET])),
            ])
            .width(PROPERTIES_WIDTH)
            .height(Length::Fill)
            .style(super::style::sidebar_surface),
        ]
        .height(Length::Fill)
        .into()
    } else {
        let content = content
            .push(composer)
            .push(column![settings_divider(), properties_header, sidebar].spacing(14));
        column![
            header,
            settings_divider(),
            scroll(content_lane(content, [20.0, PANEL_INSET - SCROLL_INSET])),
        ]
        .height(Length::Fill)
        .into()
    };

    container(page).width(Length::Fill).height(Length::Fill).clip(true).into()
}

fn content_lane<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: impl Into<Padding>,
) -> iced::widget::Container<'a, Message> {
    container(container(content).width(Length::Fill).max_width(CONTENT_WIDTH).padding(padding))
        .center_x(Length::Fill)
}

fn surface(theme: &Theme) -> container::Style {
    let ink = theme.palette().text;
    container::Style {
        background: Some(ink.scale_alpha(0.018).into()),
        border: Border { color: ink.scale_alpha(0.11), width: 1.0, radius: 10.0.into() },
        ..Default::default()
    }
}

fn scroll<'a>(content: impl Into<Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(container(content).width(Length::Fill).padding([0.0, SCROLL_INSET]))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .width(Length::Fill)
        .height(Length::Fill)
}

fn heading<'a>(label: impl Into<String>, size: u16) -> Text<'a> {
    text(label.into())
        .size(f32::from(size))
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
}

fn muted<'a>(label: impl Into<String>) -> Text<'a> {
    text(label.into()).size(12).style(settings_muted_text_style)
}

fn icon(icon: Icon) -> Svg<'static> {
    icon_svg(icon, 14.0).style(muted_icon)
}

fn toolbar_action(glyph: Icon, label: &str) -> button::Button<'_, Message> {
    button(row![icon(glyph), text(label).size(13)].spacing(6).align_y(Alignment::Center))
        .padding([6, 8])
        .style(quiet_action)
}

fn action(glyph: Icon, label: &str, message: TaskBoardMessage) -> button::Button<'_, Message> {
    toolbar_action(glyph, label).on_press(message.into())
}

fn time(timestamp: u64) -> String {
    if timestamp == 0 {
        "—".into()
    } else {
        desktop_i18n::chat_time::format_chat_time_label(timestamp)
    }
}

fn event(message: Event) -> Message {
    TaskBoardMessage::Detail(message).into()
}

fn activity<'a>(app: &'a App, i18n: I18n, task: &'a Task) -> Element<'a, Message> {
    let state = &app.task_board.detail;
    let toggle = if state.activity_expanded { Icon::ChevronDown } else { Icon::ChevronRight };
    let mut entries = column![
        row![
            heading(i18n.__("动态"), 16).width(Length::Fill),
            button(
                row![
                    icon(toggle),
                    muted(i18n.__("状态与执行动态")).wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
            )
            .style(quiet_action)
            .padding([5, 8])
            .on_press(event(Event::ToggleActivity)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(10);
    if state.activity_expanded {
        let log_entries = task.logs.iter().rev().take(30).map(|entry| {
            let lead = entry
                .status_to
                .map_or_else(|| Element::from(icon(Icon::Journals)), task_status_marker);
            row![
                lead,
                text(truncate_for_ui(&localized_log_message(i18n, entry), 1000))
                    .size(13)
                    .width(Length::Fill)
                    .wrapping(text::Wrapping::WordOrGlyph),
                muted(time(entry.timestamp_ms)),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        });
        let created_at = state.data.as_ref().map_or(task.created_at_ms, |detail| {
            u64::try_from(detail.created_at_ms.0).unwrap_or_default()
        });
        let timeline = column(log_entries).spacing(9).push(
            row![
                icon(Icon::Clock),
                text(i18n.__("任务创建")).size(13).width(Length::Fill),
                muted(time(created_at))
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        entries = entries.push(container(timeline).padding(12).width(Length::Fill).style(surface));
    }
    entries.into()
}

pub(super) fn display_author<'a>(i18n: I18n, id: &'a str) -> &'a str {
    if id == vw_api_transport::id::DEFAULT_USER_ID { i18n.__("本地用户") } else { id }
}

fn field<'a>(
    label: impl Into<String>,
    value: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    row![
        muted(label).width(66).wrapping(text::Wrapping::WordOrGlyph),
        container(value).width(Length::Fill),
    ]
    .spacing(4)
    .padding([0, 7])
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}

fn property_text<'a>(value: impl Into<String>) -> iced::widget::Container<'a, Message> {
    container(text(value.into()).size(13).wrapping(text::Wrapping::WordOrGlyph))
        .padding([5.0, PROPERTY_VALUE_INSET])
}

fn property_grid<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    project_name: String,
    workflow: Option<TaskWorkflow>,
    editable: bool,
) -> Element<'a, Message> {
    use property_rows::{mark, value};

    #[derive(Clone, Copy)]
    enum PropertyRow<'a> {
        Assignee,
        Project,
        Workflow,
        Priority,
        Model,
        Date(Field, Option<&'a str>),
        Labels,
        Custom(&'a AgentSchedulerTaskPropertyDto),
    }

    let data = app.task_board.detail.data.as_ref();
    let assignee = data.and_then(|detail| detail.assignee.as_deref()).unwrap_or(&task.assignee);
    let priority = data.and_then(|detail| detail.priority).unwrap_or(task.priority);
    let active = !task.archived
        && !task.deleted
        && !workflow
            .as_ref()
            .and_then(|flow| flow.status_definition(task.status))
            .is_some_and(|status| status.is_terminal)
        && task.status != TaskStatus::Completed;

    responsive(move |size| {
        const OUTER_PADDING_X: f32 = 5.0;
        const CELL_PADDING_X: f32 = 2.0;

        let columns_width = (size.width - 2.0 * OUTER_PADDING_X - 4.0 * CELL_PADDING_X).max(0.0);
        let label_limit = (columns_width * 0.44).min(176.0);
        let title_cell = |label: &str| {
            container(muted(label).wrapping(text::Wrapping::WordOrGlyph)).max_width(label_limit)
        };
        let readonly =
            |icon, name: String| container(value(mark(icon), name, false)).padding([5, 7]);
        let builtin = [
            (i18n.__("负责人"), PropertyRow::Assignee),
            (i18n.__("项目"), PropertyRow::Project),
            (i18n.__("工作流"), PropertyRow::Workflow),
            (i18n.__("优先级"), PropertyRow::Priority),
            (i18n.__("模型"), PropertyRow::Model),
            (
                i18n.__("开始日期"),
                PropertyRow::Date(
                    Field::StartDate,
                    data.and_then(|detail| detail.collaboration.start_date.as_deref()),
                ),
            ),
            (
                i18n.__("截止日期"),
                PropertyRow::Date(
                    Field::DueDate,
                    data.and_then(|detail| detail.collaboration.due_date.as_deref()),
                ),
            ),
            (i18n.__("标签"), PropertyRow::Labels),
        ];
        let custom = app
            .task_board
            .task_properties
            .iter()
            .filter(|property| !property.archived || task.properties.contains_key(&property.id))
            .map(|property| (property.name.as_str(), PropertyRow::Custom(property)));
        let columns = [
            table::column(title_cell(i18n.__("状态")), |(label, _)| title_cell(label))
                .align_y(Alignment::Center),
            table::column(
                property_rows::status(app, i18n, task, workflow.as_ref(), editable),
                |(_, property)| {
                    let cell: Element<'a, Message> = match property {
                        PropertyRow::Assignee => {
                            property_rows::assignee(app, i18n, assignee, editable)
                        }
                        PropertyRow::Project => {
                            readonly(Icon::FolderClosed, project_name.clone()).into()
                        }
                        PropertyRow::Workflow => {
                            let name = workflow.as_ref().map_or_else(
                                || "—".into(),
                                |workflow| i18n.__(workflow.label()).to_owned(),
                            );
                            property_rows::trigger(
                                value(mark(Icon::GitBranch), name, workflow.is_none()),
                                Some(Message::View(
                                    crate::app::message::ViewMessage::OpenWorkflowManager,
                                )),
                                false,
                            )
                        }
                        PropertyRow::Priority => {
                            property_rows::priority(app, i18n, priority, editable)
                        }
                        PropertyRow::Model => readonly(
                            Icon::Robot,
                            desktop_task_board::model_selector::model_display_label(
                                i18n,
                                &task.model,
                            )
                            .to_owned(),
                        )
                        .into(),
                        PropertyRow::Date(field, date) => property_rows::date(
                            app,
                            i18n,
                            date,
                            field,
                            editable && data.is_some(),
                            active,
                        ),
                        PropertyRow::Labels => property_rows::labels(app, i18n, task, editable),
                        PropertyRow::Custom(property) => {
                            custom_properties::editor(app, task, i18n, property, editable)
                        }
                    };
                    container(cell).width(Length::Fill)
                },
            )
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ];
        container(
            table(columns, builtin.into_iter().chain(custom))
                .padding_x(CELL_PADDING_X)
                .padding_y(1.5)
                .separator(0),
        )
        .padding([0.0, OUTER_PADDING_X])
        .into()
    })
    .height(Length::Shrink)
    .into()
}

fn sidebar_body<'a>(
    app: &'a App,
    task: &'a Task,
    project: &str,
    project_name: String,
    workflow: Option<TaskWorkflow>,
) -> Column<'a, Message> {
    use desktop_ui_controls::text_editor_context_menu::TextContextEffect;

    let i18n = I18n::new(app.general_settings.desktop_locale);
    let state = &app.task_board.detail;
    let editable = !task.archived && !task.deleted && !state.write_pending();
    let data = state.data.as_ref();
    let mut sidebar = column![].spacing(14).width(Length::Fill);
    if !state.properties_collapsed {
        sidebar = sidebar.push(
            column![
                property_grid(app, task, i18n, project_name, workflow, editable),
                custom_properties::add(app, i18n, editable),
            ]
            .spacing(3),
        );
    }

    let personal =
        app.task_board.personal_tasks.get(project).is_some_and(|ids| ids.contains(&task.id));
    let actions = sidebar::quick_actions(app, i18n, &task.id, personal);

    let mut pull_requests = column![
        row![
            heading("Pull Request", 14).width(Length::Fill),
            toolbar_action(Icon::Plus, i18n.__("关联 PR")).on_press_maybe(
                (editable && data.is_some())
                    .then_some(event(Event::EditField(Some(Field::PullRequest))))
            ),
        ]
        .align_y(Alignment::Center)
    ]
    .spacing(7);
    if let Some(detail) = data {
        for link in &detail.collaboration.pull_requests {
            let open = crate::app::components::text_editor_context_menu::text_context_message(
                TextContextEffect::OpenUrl(link.clone()),
            );
            pull_requests = pull_requests.push(
                row![
                    button(
                        row![
                            icon(Icon::Link),
                            text(link)
                                .size(12)
                                .width(Length::Fill)
                                .wrapping(text::Wrapping::WordOrGlyph)
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    )
                    .width(Length::Fill)
                    .padding([6, 8])
                    .style(rounded_action_btn_style)
                    .on_press(open),
                    button(text(i18n.__("解除关联")).size(12))
                        .padding([6, 8])
                        .style(rounded_action_btn_style)
                        .on_press_maybe(
                            editable.then(|| event(Event::UnlinkPullRequest(link.clone())))
                        ),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            );
        }
    }

    let logs = action(
        Icon::Journals,
        i18n.__("查看日志"),
        TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Logs),
    );
    let mut execution = column![
        heading(i18n.__("执行日志"), 14),
        logs,
        action(
            Icon::ChevronRight,
            i18n.__("查看执行过程"),
            TaskBoardMessage::Detail(Event::ShowExecution)
        ),
    ]
    .spacing(6);
    if let Some(duration_ms) = task.display_execution_duration_ms(runtime_time::now_ms()) {
        let duration = display_format::format_duration((duration_ms / 1000) as i64);
        let duration = if duration.is_empty() { "0s".into() } else { duration };
        execution = execution.push(field(i18n.__("执行时长"), property_text(duration)));
    }
    if let Some(branch) =
        task.selected_worktree_branch.as_deref().filter(|branch| !branch.is_empty())
    {
        execution = execution.push(field(i18n.__("工作树"), property_text(branch)));
    }
    let mut details = column![sidebar::disclosure(
        i18n.__(SidebarSection::Details.label()),
        14,
        state.details_collapsed,
        None,
        Event::ToggleDetails,
    )]
    .spacing(4)
    .width(Length::Fill);
    if !state.details_collapsed && let Some(detail) = data {
        details = details
            .push(field(
                i18n.__("创建者"),
                property_text(
                    detail.created_by.as_deref().map_or("—", |id| display_author(i18n, id)),
                ),
            ))
            .push(field(
                i18n.__("创建时间"),
                property_text(time(u64::try_from(detail.created_at_ms.0).unwrap_or_default())),
            ))
            .push(field(
                i18n.__("更新时间"),
                property_text(time(
                    task.updated_at_ms
                        .max(u64::try_from(detail.updated_at_ms.0).unwrap_or_default()),
                )),
            ));
    }
    let mut sections = [
        (SidebarSection::QuickActions, Some(actions)),
        (SidebarSection::PullRequests, Some(pull_requests)),
        (SidebarSection::Execution, Some(execution)),
        (SidebarSection::Details, Some(details)),
    ];
    let preferences = &app.task_board.detail_sidebar;
    let mut needs_divider = !state.properties_collapsed;
    for section in preferences.sections() {
        if preferences.visible(section)
            && let Some(content) = sections
                .iter_mut()
                .find(|(key, _)| *key == section)
                .and_then(|(_, content)| content.take())
        {
            if needs_divider {
                sidebar = sidebar.push(settings_divider());
            }
            sidebar = sidebar.push(content);
            needs_divider = true;
        }
    }
    sidebar
}

fn related_task<'a>(app: &App, project: &str, id: &str, icon: Icon) -> Element<'a, Message> {
    let task = app.task_board.task_board_tasks.iter().find(|task| task.id == id);
    property_rows::trigger(
        property_rows::value(
            property_rows::mark(icon),
            task.map_or_else(|| id.to_owned(), task_title),
            false,
        ),
        task.map(|_| TaskBoardMessage::OpenTaskDetail {
            project_path: project.to_owned(),
            task_id: id.to_owned(),
        }.into()),
        false,
    )
}

pub(super) fn with_field_modal<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    use desktop_ui_controls::system_settings_common::panels::settings_modal_overlay_with_escape;
    let state = &app.task_board.detail;
    let Some((field, task)) = state.editor.zip(app.task_board.task_board_viewing_logs.as_ref())
    else {
        return base;
    };
    if state.task_id != task.id
        || app.navigation_tabs.project_path.as_deref() != Some(state.project.as_str())
        || app.navigation_panels.show_system_settings
    {
        return base;
    }
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = event(Event::EditField(None));
    let (title, placeholder) = match field {
        Field::PullRequest => ("关联 PR", "粘贴 PR 链接"),
        Field::Attachment => ("添加附件链接", "粘贴链接"),
        Field::PropertyDefinition => {
            return crate::app::components::system_settings::task_settings::properties::overlay(
                app, base,
            );
        }
        Field::LabelDefinition => {
            return crate::app::components::system_settings::task_settings::labels::overlay(
                app, base,
            );
        }
        _ => return base,
    };
    let header =
        settings_modal_header(heading(i18n.__(title), 17), settings_close_button(close.clone()));
    let card = match field {
        Field::Attachment => {
            let valid = crate::app::message::task_board::attachment_link(&state.input).is_some();
            let mut input = settings_text_input(i18n.__(placeholder), &state.input)
                .id(ATTACHMENT_INPUT_ID)
                .width(Length::Fill)
                .on_input(|value| event(Event::FieldInput(value)));
            if valid {
                input = input.on_submit(event(Event::AddAttachment));
            }
            let mut body = column![header, input].spacing(12);
            if !valid && !state.input.trim().is_empty() {
                body =
                    body.push(settings_error_banner(i18n.__("请输入有效的 HTTP 或 HTTPS 链接。")));
            }
            settings_modal_card(body.push(row![
                    Space::new().width(Length::Fill),
                    button(text(i18n.__("添加")).size(13))
                        .padding([7, 12])
                        .style(primary_action_btn_style)
                        .on_press_maybe(valid.then_some(event(Event::AddAttachment)))
                ]))
        }
        _ => {
            let pending = state.write_pending();
            let valid = !state.input.trim().is_empty();
            let mut input =
                settings_text_input(i18n.__(placeholder), &state.input).width(Length::Fill);
            if !pending {
                input = input.on_input(|value| event(Event::FieldInput(value)));
                if valid {
                    input = input.on_submit(event(Event::SaveField));
                }
            }
            settings_modal_card(
                column![
                    header,
                    input,
                    row![
                        Space::new().width(Length::Fill),
                        button(text(i18n.__("关联")).size(13))
                            .padding([7, 12])
                            .style(primary_action_btn_style)
                            .on_press_maybe((!pending && valid).then_some(event(Event::SaveField))),
                    ],
                ]
                .spacing(14),
            )
        }
    };
    settings_modal_overlay_with_escape(base, close, card.width(Length::Fill).max_width(460))
}
