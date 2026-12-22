use super::style::{
    HEADER_HEIGHT, PANEL_INSET, SCROLL_INSET, muted_icon, quiet_action, toolbar_icon_action,
};
use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_divider, settings_modal_card, settings_modal_header, settings_muted_text_style,
    settings_text_input, settings_text_input_style,
};
use crate::app::i18n::I18n;
use crate::app::message::{TaskBoardMessage, ViewMessage};
use crate::app::state::TaskBoardDetailTab;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_navigation::view_layout::drag::HorizontalPane;
use desktop_task_board::board::{
    full_task_title, numbered_title, task_status_marker, task_title, task_title_color,
};
use desktop_task_board::detail::subtasks::editable;
use desktop_task_board::detail::{
    AttachmentPasteTarget, Event, Field, SidebarSection, State, TITLE_INPUT_ID,
};
use desktop_task_board::task_type;
use desktop_task_board::work_views::TaskFlag;
use desktop_task_model::{Task, TaskStatus, TaskVersionField, TaskWorkflow};
use desktop_ui_controls::selectable_text::markdown_selection::{
    FragmentId, FragmentStyle, Selection, fragment_with_layout, read_only_area,
};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    danger_action_btn_style, settings_divider_style,
};
use desktop_ui_controls::text_input_blur::on_blur;
use iced::widget::{
    Column, Space, Svg, Text, button, column, container, keyed_column, mouse_area, responsive, row,
    scrollable, span, stack, table, text, text_input, tooltip,
};
use iced::{Alignment, Border, Element, Font, Length, Padding, Pixels, Theme};
use std::hash::{DefaultHasher, Hash, Hasher};
use vw_api_agent_scheduler::AgentSchedulerTaskPropertyDto;

#[path = "detail/discussion.rs"]
pub(super) mod discussion;

#[path = "detail/prompt.rs"]
pub(super) mod prompt;

#[path = "detail/activity.rs"]
pub(super) mod activity;

#[path = "detail/execution_sessions.rs"]
pub(super) mod execution_sessions;

#[path = "detail/property_rows.rs"]
pub(super) mod property_rows;

#[path = "detail/custom_properties.rs"]
pub(super) mod custom_properties;

#[path = "detail/subscription.rs"]
mod subscription;

#[path = "detail/sidebar.rs"]
mod sidebar;

#[path = "detail/toolbar.rs"]
pub(super) mod toolbar;

#[path = "detail/reactions.rs"]
mod reactions;

#[path = "detail/attachments.rs"]
pub(super) mod attachments;

#[path = "detail/subtasks.rs"]
pub(super) mod subtasks;

#[path = "detail/issue_links.rs"]
mod issue_links;

#[path = "detail/time_tracking.rs"]
mod time_tracking;

#[path = "detail/selection.rs"]
mod selection;

use selection::{TextBlock, TextRow};

const WIDE_LAYOUT_MIN_WIDTH: f32 = 680.0;
const DEFAULT_PROPERTIES_WIDTH: f32 = 248.0;
const PROPERTIES_MIN_WIDTH: f32 = 224.0;
const DETAIL_MIN_WIDTH: f32 = 280.0;
const DIVIDER_HIT_WIDTH: f32 = 9.0;
const PROPERTY_VALUE_INSET: f32 = 7.0;
const CONTENT_INSET: f32 = 24.0;

pub(super) fn view<'a>(app: &'a App, task: &'a Task) -> Element<'a, Message> {
    let mut hasher = DefaultHasher::new();
    task.id.hash(&mut hasher);
    keyed_column([(hasher.finish(), responsive(move |size| layout(app, task, size.width)).into())])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn layout<'a>(app: &'a App, task: &'a Task, viewport_width: f32) -> Element<'a, Message> {
    let wide = viewport_width >= WIDE_LAYOUT_MIN_WIDTH;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let workflow = app.task_board.task_board_settings.workflow();
    let show_properties = !app.task_board.detail_sidebar.collapsed;
    let project = app.navigation_tabs.project_path.as_deref().unwrap_or("");
    let project_name = if project.is_empty() {
        i18n.__("项目").to_owned()
    } else {
        desktop_workspace::basic::display_name_for_path(
            &app.workspace_state.recent_projects_meta,
            project,
        )
    };
    let kind =
        app.task_board.detail.data.as_ref().map_or(task.task_type, |detail| detail.task_type);
    let task_label = numbered_title(&task.id, &task_title(task));
    let title_color = task_title_color(task);
    let breadcrumb_project = project_name.clone();
    let breadcrumb = responsive(move |size| {
        let project_link = row![
            property_rows::project_marker(app, Some(project), &breadcrumb_project),
            container(SingleLineLabel::new(breadcrumb_project.clone(), 13.0).shrink())
                .max_width((size.width * 0.4).min(220.0))
                .padding(Padding::ZERO.bottom(4))
                .style(|theme| container::Style {
                    text_color: settings_muted_text_style(theme).color,
                    ..Default::default()
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        row![
            button(project_link)
                .padding([4, 6])
                .style(quiet_action)
                .on_press(TaskBoardMessage::BackToProjectTasks.into()),
            icon(Icon::ChevronRight),
            task_type::marker(i18n, kind),
            container(
                SingleLineLabel::new(task_label.clone(), 13.0)
                    .color_maybe(title_color)
                    .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT }),
            )
            .padding(Padding::ZERO.top(2)),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .clip(true)
        .into()
    })
    .height(Length::Shrink);
    let header = row![breadcrumb]
        .push(discussion::with_tooltip(
            button(icon(Icon::ArrowRepeat)).padding(8).style(quiet_action).on_press_maybe(
                (!app.task_board.detail.write_pending()).then_some(event(Event::Reload)),
            ),
            i18n.__("刷新"),
        ))
        .push(toolbar::header_menu(app, i18n, task, workflow.as_ref()))
        .push(discussion::with_tooltip(
            button(icon_svg(Icon::LayoutSidebarReverse, 17.0).style(muted_icon))
                .padding(8)
                .style(move |theme, status| {
                    let mut style = quiet_action(theme, status);
                    if show_properties && status == button::Status::Active {
                        style.background = Some(theme.palette().text.scale_alpha(0.07).into());
                    }
                    style
                })
                .on_press(event(Event::ToggleSidebar)),
            i18n.__(if show_properties { "隐藏属性栏" } else { "显示属性栏" }),
        ))
        .spacing(6)
        .align_y(Alignment::Center);
    let header = container(header)
        .padding([0.0, PANEL_INSET - 8.0])
        .width(Length::Fill)
        .height(HEADER_HEIGHT)
        .align_y(Alignment::Center)
        .style(super::style::sidebar_surface);

    let content = || task_content(app, task, i18n, wide, workflow.as_ref());
    let content_inset = if wide { CONTENT_INSET } else { PANEL_INSET - SCROLL_INSET };
    let composer = || {
        container(content_lane(
            discussion::composer(app, i18n, task),
            Padding { top: 8.0, bottom: 16.0, left: content_inset, right: content_inset },
        ))
        .padding([0.0, SCROLL_INSET])
        .width(Length::Fill)
    };
    let properties = || {
        (
            sidebar::header(app, i18n),
            sidebar_body(app, task, project, project_name.clone(), workflow.clone()),
        )
    };
    let wide_content = || {
        column![
            scroll(content_lane(content(), [28.0, content_inset])).id(super::comment_scroll::ID),
            composer(),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
    };
    let page: Element<'_, Message> = if !wide {
        let mut content = content();
        if show_properties {
            let (properties_header, sidebar) = properties();
            content =
                content.push(column![settings_divider(), properties_header, sidebar].spacing(14));
        }
        column![
            scroll(content_lane(content, [20.0, content_inset])).id(super::comment_scroll::ID),
            composer(),
        ]
        .height(Length::Fill)
        .into()
    } else if show_properties {
        let max_width = viewport_width - DETAIL_MIN_WIDTH - DIVIDER_HIT_WIDTH;
        let width = app
            .layout_drag
            .task_board_properties_width
            .unwrap_or(DEFAULT_PROPERTIES_WIDTH)
            .clamp(PROPERTIES_MIN_WIDTH, max_width);
        let line =
            container(Space::new()).width(1).height(Length::Fill).style(settings_divider_style);
        let divider = mouse_area(container(line).center_x(DIVIDER_HIT_WIDTH))
            .interaction(iced::mouse::Interaction::ResizingHorizontally)
            .on_press(Message::View(ViewMessage::HorizontalPaneDragStarted {
                pane: HorizontalPane::TaskBoardProperties,
                width,
                min_width: PROPERTIES_MIN_WIDTH,
                max_width,
            }));
        let (properties_header, sidebar) = properties();
        let sidebar = container(column![
            container(properties_header)
                .height(HEADER_HEIGHT)
                .align_y(Alignment::Center)
                .padding([0.0, PANEL_INSET]),
            settings_divider(),
            scroll(container(sidebar).padding([14.0, PANEL_INSET - SCROLL_INSET])),
        ])
        .width(width)
        .height(Length::Fill)
        .style(super::style::sidebar_surface)
        .clip(true);
        row![container(wide_content()).width(Length::Fill).clip(true), divider, sidebar]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        wide_content().into()
    };

    container(column![header, settings_divider(), page])
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .into()
}

fn task_content<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    wide: bool,
    workflow: Option<&TaskWorkflow>,
) -> Column<'a, Message> {
    let state = &app.task_board.detail;
    let parent_id = state.data.as_ref().and_then(|detail| detail.parent_task_id.as_deref());
    let title_row = task_heading(state, task, i18n, if wide { 30 } else { 25 });
    let mut title = column![title_row].spacing(8);
    if let Some(parent) = parent_id {
        title = title.push(parent_summary(app, i18n, parent, workflow));
    }
    let title = title.push(toolbar::view(app, i18n, task, workflow));
    let mut content = column![title].spacing(22).width(Length::Fill);
    if let Some(original) =
        state.data.as_ref().and_then(|detail| detail.duplicate_of_task_id.as_deref())
    {
        let relation = row![
            container(muted(i18n.__("原任务"))).padding([0, 7]),
            related_task(app, original, Icon::Link45Deg),
        ]
        .align_y(Alignment::Center);
        content = content.push(container(relation).style(surface).max_width(380));
    }
    let tools = reactions::view(app, i18n, task);
    let editable = !task.archived && !task.deleted;
    let files = attachments::view(state, i18n, editable);
    let can_drop_body = editable && !state.load_failed && state.data.is_some();
    let body_section = super::drop_zone::detail_zone(
        column![prompt::view(app, i18n, task)]
            .spacing(8)
            .width(Length::Fill)
            .extend(tools)
            .extend(files),
        10.0,
        can_drop_body.then_some(AttachmentPasteTarget::TaskBody),
    );
    content = content.push(body_section);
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
    if parent_id.is_some()
        && let Some(&phase) = app.task_board.blocked_subtask_phases.get(&task.id)
    {
        content = content.push(muted(super::phases::waiting(i18n, phase)).size(13));
    }
    if let Some(dependencies) = app.task_board.blocked_task_dependencies.get(&task.id) {
        let label = i18n
            .format("等待任务依赖 · %s", &[dependencies.join("、").into()])
            .expect("valid dependency message");
        content = content.push(text(label).size(13).wrapping(text::Wrapping::WordOrGlyph));
    }
    if let Some(detail) = &state.data {
        content = content.push(subtasks::view(app, i18n, task, &detail.child_task_ids, workflow));
    }
    content = content.push(issue_links::view(app, i18n, task, workflow));
    content.push(
        column![settings_divider(), activity::view(app, i18n, task, workflow),]
            .spacing(14)
            .width(Length::Fill),
    )
}

fn content_lane<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: impl Into<Padding>,
) -> iced::widget::Container<'a, Message> {
    container(content).width(Length::Fill).padding(padding)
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

fn task_heading<'a>(
    state: &'a State,
    task: &'a Task,
    i18n: I18n,
    size: u16,
) -> Element<'a, Message> {
    let editable = !task.archived && !task.deleted;
    let pending = state.write_pending();
    let color_action = title_color_action(i18n, state, task, state.editor != Some(Field::Title));
    if editable && state.editor == Some(Field::InlineTitle) {
        let save = (!pending && !state.input.trim().is_empty()).then(|| event(Event::SaveField));
        let input = title_input(i18n, state, task)
            .on_input_maybe((!pending).then_some(|value| event(Event::FieldInput(value))))
            .on_submit_maybe(save.clone());
        return row![
            on_blur(input, event(Event::InlineTitleBlurred)),
            color_action,
            button(text(i18n.__("保存")).size(13))
                .padding([7, 12])
                .style(primary_action_btn_style)
                .on_press_maybe(save),
            button(text(i18n.__("取消")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe((!pending).then(|| event(Event::EditField(None)))),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into();
    }

    let title = full_task_title(task);
    let copy_text = numbered_title(&task.id, title);
    let copied =
        state.title_copy.as_ref().is_some_and(|copy| copy.copied && copy.text == copy_text);
    let copying = state.title_copy.as_ref().is_some_and(|copy| !copy.copied);
    let selection = Selection::default();
    let size = f32::from(size);
    let line_height = text::LineHeight::Relative(1.2);
    let text = fragment_with_layout(
        selection.clone(),
        FragmentId { section: 0, row: 0, column: 0 },
        vec![span(title)],
        FragmentStyle {
            size,
            color: task_title_color(task),
            font: Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT },
            width: Length::Shrink,
            align: text::Alignment::Left,
        },
        line_height,
        text::Wrapping::WordOrGlyph,
        |()| Message::None,
    );
    let edit = (editable && !pending).then(|| event(Event::EditField(Some(Field::InlineTitle))));
    let title = read_only_area(text, selection, copy_text, i18n, edit);
    let title = if editable && !pending {
        discussion::with_tooltip_at(title, i18n.__("点击编辑"), tooltip::Position::Bottom)
    } else {
        title
    };
    let (copy_icon, copy_label) =
        if copied { (Icon::Check, "已复制") } else { (Icon::Copy, "复制") };
    let copy_action = toolbar_icon_action(
        copy_icon,
        i18n.__(copy_label),
        false,
        (!copying).then(|| event(Event::CopyTitle)),
    );
    let actions = row![copy_action, color_action].spacing(8).align_y(Alignment::Center);
    let first_line_height = line_height.to_absolute(Pixels(size)).0;
    row![container(title).width(Length::Fill), container(actions).center_y(first_line_height)]
        .spacing(8)
        .align_y(Alignment::Start)
        .into()
}

fn title_input<'a>(
    i18n: I18n,
    state: &'a State,
    task: &Task,
) -> text_input::TextInput<'a, Message> {
    let color = task_title_color(task);
    settings_text_input(i18n.__("任务标题"), &state.input)
        .id(TITLE_INPUT_ID)
        .width(Length::Fill)
        .style(move |theme, status| {
            let mut style = settings_text_input_style(theme, status);
            if let Some(color) = color {
                style.value = color;
            }
            style
        })
}

fn title_color_action<'a>(
    i18n: I18n,
    state: &'a State,
    task: &Task,
    active: bool,
) -> Element<'a, Message> {
    let editable = active && state.task_id == task.id && !task.archived && !task.deleted;
    let value = state.title_color_input.as_deref().filter(|_| editable);
    super::title_color::control(
        i18n,
        value,
        editable && !state.write_pending(),
        event(Event::ShowTitleColor(true)),
        event(Event::ShowTitleColor(false)),
        |value| event(Event::TitleColorInput(value)),
        |color| event(Event::SetTitleColor(color)),
    )
}

fn muted<'a>(label: impl Into<String>) -> Text<'a> {
    text(label.into()).size(12).style(settings_muted_text_style)
}

fn icon<'a>(icon: Icon) -> Svg<'a> {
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

pub(super) fn time(timestamp: u64) -> String {
    if timestamp == 0 {
        "—".into()
    } else {
        desktop_i18n::chat_time::format_chat_time_label(timestamp)
    }
}

pub(super) fn event(message: Event) -> Message {
    TaskBoardMessage::Detail(message).into()
}

pub(super) fn display_author<'a>(i18n: I18n, id: &'a str) -> &'a str {
    if id == vw_api_transport::id::DEFAULT_USER_ID { i18n.__("本地用户") } else { id }
}

pub(super) fn activity_author<'a>(app: &'a App, i18n: I18n, id: &'a str) -> &'a str {
    if id == vw_api_transport::id::DEFAULT_USER_ID
        && let Some(profile) = app.account.active_account().and_then(|account| account.profile())
    {
        let settings = &app.gateway_client_settings;
        if settings.servers.iter().any(|server| {
            server.id == settings.selected_server_id
                && server.user_id == id
                && crate::app::config::is_native_loopback_gateway(
                    &gateway_endpoint::GatewayEndpoint::new(&server.host, server.port),
                )
        }) {
            return profile.name();
        }
    }
    display_author(i18n, id)
}

pub(super) fn activity_author_avatar(app: &App, i18n: I18n, id: &str) -> Element<'static, Message> {
    if id == vw_api_transport::id::DEFAULT_USER_ID {
        discussion::avatar_with_size(activity_author(app, i18n, id), 20)
    } else {
        property_rows::assignee_avatar(app, i18n, id)
    }
}

fn field<'a>(
    selected: &TextRow,
    label: impl Into<String>,
    value: impl Into<String>,
) -> Element<'a, Message> {
    let label: String = label.into();
    let value: String = value.into();
    row![
        selected.muted(label, 12.0, Length::Fixed(66.0)),
        container(selected.text(value, 13.0, Length::Shrink))
            .padding([5.0, PROPERTY_VALUE_INSET])
            .width(Length::Fill),
    ]
    .spacing(4)
    .padding([0, 7])
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}

fn property_grid<'a>(
    app: &'a App,
    task: &'a Task,
    i18n: I18n,
    project_name: String,
    workflow: Option<TaskWorkflow>,
    editable: bool,
) -> Element<'a, Message> {
    use property_rows::{mark, selectable_value};

    #[derive(Clone, Copy)]
    enum PropertyRow<'a> {
        Status,
        Assignee,
        Subscribers,
        Project,
        Workflow,
        Phase(&'a str, Option<u16>),
        Priority,
        Date(Field, Option<&'a str>),
        Flag(TaskFlag),
        Labels,
        Versions(TaskVersionField),
        Modules,
        Custom(&'a AgentSchedulerTaskPropertyDto),
    }

    let data = app.task_board.detail.data.as_ref();
    let kind = data.map_or(task.task_type, |detail| detail.task_type);
    let phase = data.and_then(|detail| {
        let parent = detail.parent_task_id.as_deref()?;
        Some((i18n.__("阶段"), PropertyRow::Phase(parent, detail.subtask_phase)))
    });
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
        let selection = TextBlock::default();
        let title_cell = |index, label: &str| {
            container(selection.row_at(index, 0).muted(label.to_owned(), 12.0, Length::Shrink))
                .max_width(label_limit)
        };
        let readonly = |value: Element<'a, Message>| container(value).padding([5, 7]);
        let builtin = [
            (i18n.__("状态"), PropertyRow::Status),
            (i18n.__("负责人"), PropertyRow::Assignee),
            (i18n.__("订阅人"), PropertyRow::Subscribers),
            (i18n.__("项目"), PropertyRow::Project),
            (i18n.__("工作流"), PropertyRow::Workflow),
            (i18n.__("优先级"), PropertyRow::Priority),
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
            (i18n.__("解决结果"), PropertyRow::Flag(TaskFlag::Resolution)),
            (i18n.__("是否归档"), PropertyRow::Flag(TaskFlag::Archive)),
            (i18n.__("标签"), PropertyRow::Labels),
            (
                i18n.__(TaskVersionField::Affected.label()),
                PropertyRow::Versions(TaskVersionField::Affected),
            ),
            (
                i18n.__(TaskVersionField::Release.label()),
                PropertyRow::Versions(TaskVersionField::Release),
            ),
            (i18n.__("模块"), PropertyRow::Modules),
        ];
        let custom = custom_properties::visible(app, task)
            .map(|property| (property.name.as_str(), PropertyRow::Custom(property)));
        let columns = [
            table::column(title_cell(0, i18n.__("任务类型")), |(index, (label, _))| {
                title_cell(index, label)
            })
            .align_y(Alignment::Center),
            table::column(
                property_rows::task_type_editor(app, i18n, kind, editable, &selection.row_at(0, 1)),
                |(index, (_, property))| {
                    let selected = selection.row_at(index, 1);
                    let catalog = |field| {
                        property_rows::catalog_field_with_selection(
                            app,
                            i18n,
                            task,
                            editable,
                            field,
                            Some(&selected),
                        )
                    };
                    let cell: Element<'a, Message> = match property {
                        PropertyRow::Status => property_rows::status(
                            app,
                            i18n,
                            task,
                            workflow.as_ref(),
                            editable,
                            &selected,
                        ),
                        PropertyRow::Assignee => {
                            property_rows::assignee(app, i18n, assignee, editable, &selected)
                        }
                        PropertyRow::Subscribers => {
                            subscription::property(app, task, i18n, &selected)
                        }
                        PropertyRow::Project => {
                            let marker = property_rows::project_marker(
                                app,
                                app.navigation_tabs.project_path.as_deref(),
                                &project_name,
                            );
                            let name = container(selected.text(
                                project_name.clone(),
                                13.0,
                                Length::Shrink,
                            ))
                            .padding(Padding::ZERO.bottom(4));
                            readonly(property_rows::value_row(marker, name)).into()
                        }
                        PropertyRow::Workflow => {
                            let name = workflow.as_ref().map_or_else(
                                || "—".into(),
                                |workflow| i18n.__(workflow.label()).to_owned(),
                            );
                            property_rows::trigger(
                                selectable_value(
                                    &selected,
                                    mark(Icon::GitBranch),
                                    name,
                                    workflow.is_none(),
                                ),
                                Some(Message::View(
                                    crate::app::message::ViewMessage::OpenWorkflowManager,
                                )),
                                false,
                            )
                        }
                        PropertyRow::Phase(parent, phase) => phase_property(
                            app,
                            i18n,
                            parent,
                            phase,
                            editable && task.status != TaskStatus::Running,
                            &selected,
                        ),
                        PropertyRow::Priority => {
                            property_rows::priority(app, i18n, priority, editable, &selected)
                        }
                        PropertyRow::Date(field, date) => property_rows::date(
                            app,
                            i18n,
                            date,
                            field,
                            editable && data.is_some(),
                            active,
                            &selected,
                        ),
                        PropertyRow::Flag(flag) => {
                            task_flag_property(app, i18n, task, flag, &selected)
                        }
                        PropertyRow::Labels => catalog(Field::Labels),
                        PropertyRow::Versions(field) => catalog(Field::Versions(field)),
                        PropertyRow::Modules => catalog(Field::Modules),
                        PropertyRow::Custom(property) => custom_properties::editor(
                            app, task, i18n, property, editable, &selected,
                        ),
                    };
                    container(cell).width(Length::Fill)
                },
            )
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ];
        let rows = builtin
            .into_iter()
            .chain(phase)
            .chain(custom)
            .enumerate()
            .map(|(index, property)| (index + 1, property));
        selection.view(
            i18n,
            container(table(columns, rows).padding_x(CELL_PADDING_X).padding_y(1.5).separator(0))
                .padding([0.0, OUTER_PADDING_X]),
        )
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
                custom_properties::add(app, task, i18n, editable),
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
    let mut execution = column![heading(i18n.__("执行日志"), 14), logs].spacing(6);
    let execution_selection = TextBlock::default();
    if let Some(duration_ms) = task.display_execution_duration_ms(runtime_time::now_ms()) {
        let duration = display_format::format_duration((duration_ms / 1000) as i64);
        let duration = if duration.is_empty() { "0s".into() } else { duration };
        execution =
            execution.push(field(&execution_selection.row(), i18n.__("执行时长"), duration));
    }
    if let Some(branch) =
        task.selected_worktree_branch.as_deref().filter(|branch| !branch.is_empty())
    {
        execution = execution.push(field(&execution_selection.row(), i18n.__("工作树"), branch));
    }
    let details_selection = TextBlock::default();
    let mut details = column![sidebar::disclosure(
        i18n.__(SidebarSection::Details.label()),
        state.details_collapsed,
        None,
        Event::ToggleDetails,
    )]
    .spacing(4)
    .width(Length::Fill);
    if !state.details_collapsed
        && let Some(detail) = data
    {
        details = details
            .push(field(
                &details_selection.row(),
                i18n.__("创建者"),
                detail.created_by.as_deref().map_or("—", |id| activity_author(app, i18n, id)),
            ))
            .push(field(
                &details_selection.row(),
                i18n.__("创建时间"),
                time(u64::try_from(detail.created_at_ms.0).unwrap_or_default()),
            ))
            .push(field(
                &details_selection.row(),
                i18n.__("更新时间"),
                time(
                    task.updated_at_ms
                        .max(u64::try_from(detail.updated_at_ms.0).unwrap_or_default()),
                ),
            ));
    }
    let mut sections = [
        (SidebarSection::QuickActions, Some(actions.into())),
        (SidebarSection::PullRequests, Some(pull_requests.into())),
        (SidebarSection::TimeTracking, Some(time_tracking::section(i18n, state, editable))),
        (SidebarSection::Execution, Some(execution_selection.view(i18n, execution))),
        (SidebarSection::Details, Some(details_selection.view(i18n, details))),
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

fn parent_summary<'a>(
    app: &'a App,
    i18n: I18n,
    parent_id: &'a str,
    workflow: Option<&TaskWorkflow>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let enabled = !board.detail.write_pending();
    let parent = board.task_board_tasks.iter().find(|task| task.id == parent_id);
    let label = parent.map_or_else(
        || parent_id.to_owned(),
        |parent| numbered_title(parent_id, &task_title(parent)),
    );
    let (done, total) = board
        .task_board_tasks
        .iter()
        .filter(|candidate| {
            editable(candidate)
                && board.task_parent_ids.get(&candidate.id).is_some_and(|id| id == parent_id)
        })
        .fold((0, 0), |(done, total), candidate| {
            (done + usize::from(subtasks::completed(candidate, workflow)), total + 1)
        });

    responsive(move |size| {
        let status: Element<'_, Message> = parent
            .map_or_else(|| icon(Icon::ArrowUp).into(), |parent| task_status_marker(parent.status));
        let details = row(parent.map(|parent| task_type::marker(i18n, parent.task_type)))
            .push(status)
            .push(
                container(
                    SingleLineLabel::new(label.clone(), 13.0)
                        .color_maybe(parent.and_then(task_title_color))
                        .shrink(),
                )
                .max_width((size.width * 0.52).min(400.0)),
            )
            .spacing(6)
            .align_y(Alignment::Center);
        let link = button(details)
            .padding([4, 6])
            .style(quiet_action)
            .on_press_maybe(enabled.then(|| event(Event::OpenRelated(parent_id.to_owned()))));
        row![
            muted(i18n.__("属于父任务")).size(13).wrapping(text::Wrapping::None),
            discussion::with_tooltip(link, i18n.__("打开父任务")),
        ]
        .extend((total > 0).then(|| subtasks::progress_badge(done, total)))
        .spacing(4)
        .align_y(Alignment::Center)
        .clip(true)
        .into()
    })
    .height(Length::Shrink)
    .into()
}

fn task_flag_property(
    app: &App,
    i18n: I18n,
    task: &Task,
    flag: TaskFlag,
    selected: &TextRow,
) -> Element<'static, Message> {
    let enabled = !task.deleted && !app.task_board.detail.write_pending();
    let current = flag.value(task);
    let marker = super::work_filter_scope::field_icon(flag.scope());
    let value =
        property_rows::selectable_value(selected, icon(marker), i18n.__(current.label()), false);
    property_rows::editor(app, Field::Flag(flag), value, enabled, 210.0, || {
        let choices =
            column(property_rows::task_flag_choices(i18n, task, flag, enabled)).spacing(2);
        property_rows::options(choices, 240.0)
    })
}

fn phase_property<'a>(
    app: &App,
    i18n: I18n,
    parent_id: &str,
    phase: Option<u16>,
    enabled: bool,
    selected: &TextRow,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let state = &board.detail;
    let open = state.phase_picker_open && enabled;
    let control = property_rows::trigger(
        property_rows::selectable_value(
            selected,
            icon(Icon::Signpost),
            super::phases::label(i18n, phase),
            phase.is_none(),
        ),
        enabled.then(|| event(Event::ShowSubtaskPhase(!open))),
        open,
    );
    if open {
        let highest = board
            .task_parent_ids
            .iter()
            .filter(|(_, parent)| parent.as_str() == parent_id)
            .filter_map(|(id, _)| board.task_subtask_phases.get(id).copied())
            .max()
            .unwrap_or_default();
        property_rows::picker_popup(
            control,
            super::phases::options(i18n, phase, highest, |phase| {
                event(Event::SetSubtaskPhase(phase))
            }),
            184.0,
            event(Event::ShowSubtaskPhase(false)),
            false,
        )
    } else {
        control
    }
}

fn related_task<'a>(app: &App, id: &str, icon: Icon) -> Element<'a, Message> {
    let task = app.task_board.task_board_tasks.iter().find(|task| task.id == id);
    property_rows::trigger(
        property_rows::value(
            property_rows::mark(icon),
            task.map_or_else(|| id.to_owned(), task_title),
            false,
        ),
        (!app.task_board.detail.write_pending()).then(|| event(Event::OpenRelated(id.to_owned()))),
        false,
    )
}

pub(super) fn with_field_modal<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    use desktop_ui_controls::system_settings_common::panels::{
        settings_inactive_view, settings_modal_overlay_with_escape,
    };
    let state = &app.task_board.detail;
    let Some(task) = app.task_board.task_board_viewing_logs.as_ref() else {
        return base;
    };
    if state.task_id != task.id
        || app.navigation_tabs.project_path.as_deref() != Some(state.project.as_str())
        || app.navigation_panels.show_system_settings
    {
        return base;
    }
    let i18n = I18n::new(app.general_settings.desktop_locale);
    if state.deleting_comment.is_some() && !task.archived && !task.deleted {
        return discussion::delete_modal(state, i18n, base);
    }
    if state.subtasks.menu == Some(desktop_task_board::detail::subtasks::Menu::Delete) {
        return subtasks::delete_modal(app, i18n, base);
    }
    if let Some(draft) = &state.issue_link_draft {
        return issue_links::modal(app, i18n, task, draft, base);
    }
    if let Some(deletion) = state.deleting_work_log.as_ref().filter(|_| !task.deleted) {
        use desktop_task_board::detail::time_tracking::Event as TimeTrackingEvent;
        return super::work_log::delete::modal(
            i18n,
            deletion,
            event(Event::TimeTracking(TimeTrackingEvent::CancelDelete)),
            event(Event::TimeTracking(TimeTrackingEvent::ConfirmDelete)),
            base,
        );
    }
    if let Some(editor) = &state.time_tracking_editor {
        return stack![settings_inactive_view(base), time_tracking::modal(app, i18n, task, editor)]
            .into();
    }
    let base = stack![base].into();
    if let Some(draft) = &state.prompt_draft
        && state.editor.is_none()
        && !task.archived
        && !task.deleted
        && !app.task_board.task_board_create_modal_open
        && !app.task_board.task_board_settings_modal_open
    {
        return prompt::modal(app, i18n, draft, base);
    }
    let Some(field) = state.editor else { return base };
    let close = event(Event::EditField(None));
    let (title, placeholder) = match field {
        Field::Title => ("重命名任务", "任务标题"),
        Field::Delete => ("删除任务", ""),
        Field::PullRequest => ("关联 PR", "粘贴 PR 链接"),
        Field::LabelDefinition => {
            return crate::app::components::system_settings::task_settings::labels::overlay(
                app, base,
            );
        }
        Field::ReleaseDefinition(_) => {
            return crate::app::components::system_settings::task_settings::releases::overlay(
                app, base,
            );
        }
        Field::ModuleDefinition => {
            return crate::app::components::system_settings::task_settings::modules::overlay(
                app, base,
            );
        }
        _ => return base,
    };
    let header =
        settings_modal_header(heading(i18n.__(title), 17), settings_close_button(close.clone()));
    let card = match field {
        Field::Title => {
            let pending = state.write_pending();
            let valid = !state.input.trim().is_empty();
            let save = event(Event::SaveField);
            let mut input = title_input(i18n, state, task);
            if !pending {
                input = input.on_input(|value| event(Event::FieldInput(value)));
                if valid {
                    input = input.on_submit(save.clone());
                }
            }
            settings_modal_card(
                column![
                    header,
                    row![input, title_color_action(i18n, state, task, true)]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    row![
                        Space::new().width(Length::Fill),
                        button(text(i18n.__("取消")).size(13))
                            .padding([7, 12])
                            .style(rounded_action_btn_style)
                            .on_press_maybe((!pending).then(|| close.clone())),
                        button(text(i18n.__("保存")).size(13))
                            .padding([7, 12])
                            .style(primary_action_btn_style)
                            .on_press_maybe((!pending && valid).then_some(save)),
                    ]
                    .spacing(8),
                ]
                .spacing(14),
            )
        }
        Field::Delete => settings_modal_card(
            column![
                column![
                    heading(i18n.__(title), 17),
                    muted(i18n.__("删除后，任务和评论将从看板移除。恢复任务后可重新查看。"))
                        .size(14)
                        .line_height(1.45)
                        .wrapping(text::Wrapping::WordOrGlyph),
                ]
                .spacing(8),
                settings_divider(),
                row![
                    Space::new().width(Length::Fill),
                    button(text(i18n.__("取消")).size(13))
                        .padding([7, 12])
                        .style(rounded_action_btn_style)
                        .on_press(close.clone()),
                    button(text(i18n.__("删除")).size(13))
                        .padding([7, 12])
                        .style(danger_action_btn_style)
                        .on_press(event(Event::ConfirmDelete)),
                ]
                .spacing(8),
            ]
            .spacing(14),
        ),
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
