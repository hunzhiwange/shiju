//! 项目发布目录和发布编辑表单。

use super::catalog;
use crate::app::components::system_settings_common::*;
use crate::app::i18n::I18n;
use crate::app::message::task_board::{
    next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope,
};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_model::TaskVersionField;
use desktop_task_board::{creation, detail, message::TaskBoardMessage};
use desktop_ui_controls::system_settings_common::panels::settings_responsive_row;
use iced::widget::{column, container, operation, row, text, text_editor};
use iced::{Alignment, Color, Element, Length, Task};
use vw_api_agent_scheduler::{
    AgentSchedulerTaskReleaseCatalog as Catalog, AgentSchedulerTaskReleaseDto as Release,
    AgentSchedulerTaskReleaseFields as Fields, AgentSchedulerTaskReleaseMutation as Mutation,
    AgentSchedulerTaskReleaseProgress as Progress, AgentSchedulerTaskReleaseStatus as Status,
};

const NAME_INPUT: &str = "task-release-setting-name";

#[derive(Default)]
pub(in crate::app) struct State {
    project_path: Option<String>,
    catalog: Catalog,
    query: String,
    status: Status,
    show_archived: bool,
    draft: Option<Draft>,
    pending: Option<u64>,
    saving: bool,
    error: Option<String>,
}

impl State {
    pub(super) fn saving(&self) -> bool {
        self.saving
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Target {
    Settings,
    Draft(TaskVersionField),
    Task(String, TaskVersionField),
}

struct Draft {
    target: Target,
    id: Option<String>,
    fields: Fields,
    description: text_editor::Content,
    start_date: String,
    release_date: String,
    picker_open: bool,
}

impl Draft {
    fn new(target: Target, name: String) -> Self {
        Self {
            target,
            id: None,
            fields: Fields { name, color: catalog::DEFAULT_COLOR.to_owned(), ..Fields::default() },
            description: text_editor::Content::new(),
            start_date: String::new(),
            release_date: String::new(),
            picker_open: false,
        }
    }

    fn edit(release: &Release) -> Self {
        Self {
            target: Target::Settings,
            id: Some(release.definition.id.clone()),
            fields: Fields {
                name: release.definition.name.clone(),
                color: release.definition.color.clone(),
                owner: release.owner.clone(),
                status: release.status,
                ..Fields::default()
            },
            description: text_editor::Content::with_text(&release.definition.description),
            start_date: release.start_date.clone().unwrap_or_default(),
            release_date: release.release_date.clone().unwrap_or_default(),
            picker_open: false,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Event {
    Open,
    Refresh,
    New,
    NewForDraft { name: String },
    NewForTask { name: String, task_id: String },
    Edit(String),
    Search(String),
    Tab(Status),
    ShowArchived(bool),
    Name(String),
    Description(text_editor::Action),
    Color(String),
    ColorPicker(bool),
    Owner(String),
    Status(Status),
    StartDate(String),
    ReleaseDate(String),
    Close,
    Save,
    Archive(String),
    Loaded { project_path: String, request_id: u64, changed: bool, result: Result<Catalog, String> },
}

fn active_target(app: &App) -> Option<Target> {
    let board = &app.task_board;
    if app.navigation_panels.show_system_settings {
        (super::active_tab(app) == Some(desktop_settings_shell::SystemTab::TaskReleases))
            .then_some(Target::Settings)
    } else if board.task_board_create_modal_open {
        match board.create.editor {
            Some(creation::Field::ReleaseDefinition(field)) => Some(Target::Draft(field)),
            _ => None,
        }
    } else {
        match board.detail.editor {
            Some(detail::Field::ReleaseDefinition(field)) => Some(Target::Task(board.detail.task_id.clone(), field)),
            _ => None,
        }
    }
}

pub(in crate::app) fn can_create(releases: &[Release], name: &str) -> bool {
    let name = name.trim().to_lowercase();
    !name.is_empty()
        && !releases.iter().any(|release| release.definition.name.to_lowercase() == name)
}

fn leave_editor(app: &mut App, target: &Target) -> Task<Message> {
    match target {
        Target::Settings => Task::none(),
        Target::Draft(field) => {
            app.task_board.create.editor = Some(creation::Field::Versions(*field));
            operation::focus(creation::INPUT_ID)
        }
        Target::Task(_, field) => {
            app.task_board.detail.editor = Some(detail::Field::Versions(*field));
            operation::focus(detail::PROPERTY_INPUT_ID)
        }
    }
}

pub(in crate::app) fn update(app: &mut App, event: Event) -> Task<Message> {
    let target = active_target(app);
    let project = super::project_path(app).map(str::to_owned);
    let state = &mut app.task_release_settings;
    if let Event::Loaded { project_path, request_id, changed, result } = event {
        if state.pending != Some(request_id) || state.project_path.as_ref() != Some(&project_path) {
            return Task::none();
        }
        state.pending = None;
        state.saving = false;
        let selected = project.as_ref() == Some(&project_path);
        let catalog = match result {
            Ok(catalog) => catalog,
            Err(_) if state.draft.is_some() && !changed => return Task::none(),
            Err(error) => {
                state.error = Some(error.clone());
                return if changed && selected {
                    app.show_error_toast(error)
                } else {
                    Task::none()
                };
            }
        };
        let board = &mut app.task_board;
        let generation =
            if changed { next_agent_scheduler_status_generation() } else { request_id };
        if app.navigation_tabs.project_path.as_ref() == Some(&project_path)
            && generation >= board.task_releases_generation
        {
            board.task_releases.clone_from(&catalog.releases);
            board.task_releases_generation = generation;
        }
        if board.task_board_create_modal_open
            && board.create.project_path.as_ref() == Some(&project_path)
        {
            board.create.releases.clone_from(&catalog.releases);
            for field in TaskVersionField::ALL {
                if let Some(ids) = board.task_board_draft.version_ids_mut(field) {
                    ids.retain(|id| {
                        catalog.releases.iter().any(|release| {
                            release.definition.id == *id && !release.definition.archived
                        })
                    });
                }
            }
        }
        state.catalog = catalog;
        if !changed {
            return Task::none();
        }
        let draft = state.draft.take();
        if !selected {
            return Task::none();
        }
        let followup = if let Some(draft) =
            draft.filter(|draft| target.as_ref() == Some(&draft.target))
        {
            state.status = draft.fields.status;
            let created = state
                .catalog
                .releases
                .iter()
                .find(|release| {
                    !release.definition.archived
                        && release.definition.name == draft.fields.name.trim()
                })
                .map(|release| (release.definition.id.clone(), release.status));
            let focus = leave_editor(app, &draft.target);
            match (draft.target, created) {
                (Target::Draft(field), Some((id, status))) => {
                    app.task_board.create.input.clear();
                    app.task_board.create.release_status = status;
                    let ids =
                        app.task_board.task_board_draft.version_ids_mut(field).get_or_insert_with(Vec::new);
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    focus
                }
                (Target::Task(task_id, field), Some((release_id, status))) => {
                    app.task_board.detail.input.clear();
                    app.task_board.detail.release_status = status;
                    Task::batch([
                        focus,
                        Task::done(
                            TaskBoardMessage::Detail(detail::Event::ReleaseCreated {
                                task_id,
                                release_id,
                                field,
                            })
                            .into(),
                        ),
                    ])
                }
                _ => focus,
            }
        } else {
            Task::none()
        };
        let toast = app.show_localized_toast(
            crate::app::state::ToastKind::Success,
            "发布版本已保存",
            vec![],
        );
        return Task::batch([toast, followup]);
    }

    let (Some(project_path), Some(target)) = (project, target) else { return Task::none() };
    if state.project_path.as_ref() != Some(&project_path) {
        *state = State { project_path: Some(project_path.clone()), ..State::default() };
    }
    match event {
        Event::Search(value) => {
            state.query = value;
            return Task::none();
        }
        Event::Tab(status) => {
            state.status = status;
            return Task::none();
        }
        Event::ShowArchived(show) => {
            state.show_archived = show;
            return Task::none();
        }
        _ => {}
    }
    if state.saving {
        return Task::none();
    }

    let mutation = match event {
        Event::Open => {
            state.status = Status::Unreleased;
            state.draft = None;
            None
        }
        Event::Refresh if state.pending.is_none() => None,
        Event::New if target == Target::Settings => {
            let mut draft = Draft::new(target, String::new());
            draft.fields.status = state.status;
            state.draft = Some(draft);
            state.error = None;
            return operation::focus(NAME_INPUT);
        }
        Event::NewForDraft { name } if matches!(target, Target::Draft(_)) => {
            state.draft = Some(Draft::new(target, name));
            state.error = None;
            return Task::batch([operation::focus(NAME_INPUT), request(state, project_path, None)]);
        }
        Event::NewForTask { name, task_id } if matches!(&target, Target::Task(id, _) if id == &task_id) =>
        {
            state.draft = Some(Draft::new(target, name));
            state.error = None;
            return Task::batch([operation::focus(NAME_INPUT), request(state, project_path, None)]);
        }
        Event::Edit(id) if target == Target::Settings => {
            let Some(release) = state
                .catalog
                .releases
                .iter()
                .find(|release| release.definition.id == id && !release.definition.archived)
            else {
                return Task::none();
            };
            state.draft = Some(Draft::edit(release));
            state.error = None;
            return operation::focus(NAME_INPUT);
        }
        Event::Archive(id) if target == Target::Settings => Some(Mutation::Archive { id }),
        Event::Close => {
            state.draft = None;
            state.error = None;
            return leave_editor(app, &target);
        }
        event => {
            let Some(draft) = state.draft.as_mut().filter(|draft| draft.target == target) else {
                return Task::none();
            };
            match event {
                Event::Name(value) => draft.fields.name = value,
                Event::Description(action) => draft.description.perform(action),
                Event::Color(value) => draft.fields.color = value,
                Event::ColorPicker(open) => draft.picker_open = open,
                Event::Owner(value) => draft.fields.owner = (!value.is_empty()).then_some(value),
                Event::Status(status) => draft.fields.status = status,
                Event::StartDate(value) => draft.start_date = value,
                Event::ReleaseDate(value) => draft.release_date = value,
                Event::Save if valid(draft) => {
                    let mut fields = draft.fields.clone();
                    fields.description = draft.description.text().trim().to_owned();
                    fields.start_date = optional_input(&draft.start_date);
                    fields.release_date = optional_input(&draft.release_date);
                    let mutation = match &draft.id {
                        Some(id) => Mutation::Update { id: id.clone(), fields },
                        None => Mutation::Create { fields },
                    };
                    return request(state, project_path, Some(mutation));
                }
                _ => {}
            }
            return Task::none();
        }
    };
    request(state, project_path, mutation)
}

fn request(state: &mut State, project_path: String, mutation: Option<Mutation>) -> Task<Message> {
    let request_id = next_agent_scheduler_status_generation();
    state.pending = Some(request_id);
    state.error = None;
    let changed = mutation.is_some();
    state.saving = changed;
    let result_project_path = project_path.clone();
    Task::perform(
        async move {
            let scope = resolve_task_board_scheduler_scope(&project_path).await?;
            let client = crate::app::config::gateway_client()?;
            if let Some(mutation) = mutation {
                client.agent_scheduler_mutate_task_releases(&scope, &mutation).await
            } else {
                client.agent_scheduler_task_releases(&scope).await
            }
        },
        move |result| {
            message(Event::Loaded {
                project_path: result_project_path.clone(),
                request_id,
                changed,
                result,
            })
        },
    )
}

fn optional_input(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn valid(draft: &Draft) -> bool {
    !draft.fields.name.trim().is_empty() && catalog::palette_color(&draft.fields.color).is_some()
}

fn message(event: Event) -> Message {
    Message::TaskReleaseSettings(event)
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let state = &app.task_release_settings;
    let mut content = column![settings_page_heading(
        i18n.__("发布"),
        i18n.__("管理项目发布版本及关联任务的进度。")
    )]
    .spacing(16);
    if super::project_path(app).is_none() {
        return content.into();
    }
    let loading = state.pending.is_some();
    let enabled = !loading && state.project_path.as_deref() == super::project_path(app);
    let search = settings_text_input(i18n.__("按名称或描述搜索"), &state.query)
        .on_input(|query| message(Event::Search(query)));
    let actions = row![
        catalog::action(i18n.__("刷新"), (!loading).then_some(message(Event::Refresh))),
        catalog::primary(
            i18n.__("新建发布版本"),
            Some(Icon::Plus),
            enabled.then_some(message(Event::New))
        ),
    ]
    .spacing(8);
    content = content.push(catalog::toolbar(search.into(), actions));
    content = content.push(
        row![
            desktop_task_board::board::release_tabs(i18n, TaskVersionField::Release, state.status, |status| message(
                Event::Tab(status)
            )),
            settings_toggle(state.show_archived)
                .label(i18n.__("显示已归档"))
                .text_size(13)
                .on_toggle(|show| message(Event::ShowArchived(show))),
        ]
        .spacing(16)
        .align_y(Alignment::Center)
        .wrap(),
    );
    if let Some(error) = &state.error {
        content = content.push(settings_error_banner(i18n.__(error)));
    }
    let mut list = column![catalog::record(
        [
            (catalog::cell(i18n.__("版本")).into(), 3),
            (catalog::cell(i18n.__("状态")).into(), 2),
            (catalog::cell(i18n.__("进度")).into(), 3),
            (catalog::cell(i18n.__("开始日期")).into(), 2),
            (catalog::cell(i18n.__("发布日期")).into(), 2),
            (catalog::cell(i18n.__("负责人")).into(), 2),
            (catalog::cell(i18n.__("描述")).into(), 3),
        ],
        None
    )];
    let query = state.query.trim().to_lowercase();
    let mut has_results = false;
    for release in &state.catalog.releases {
        let definition = &release.definition;
        let owner = release.owner.as_deref().unwrap_or("");
        if release.status != state.status
            || (definition.archived && !state.show_archived)
            || ![definition.name.as_str(), &definition.description, owner]
                .into_iter()
                .any(|value| catalog::matches_search(value, &query))
        {
            continue;
        }
        has_results = true;
        let mut name = row![].spacing(7).align_y(Alignment::Center);
        if let Some(color) = catalog::palette_color(&definition.color) {
            name = name.push(catalog::color_dot(color, 10.0));
        }
        name = name.push(text(&definition.name).size(14).wrapping(text::Wrapping::WordOrGlyph));
        let status = if definition.archived {
            i18n.__("已归档")
        } else {
            i18n.__(desktop_task_board::board::release_status_label(release.status))
        };
        let menu = (!definition.archived).then(|| {
            catalog::menu(
                vec![
                    (i18n.__("编辑"), message(Event::Edit(definition.id.clone()))),
                    (i18n.__("归档"), message(Event::Archive(definition.id.clone()))),
                ],
                enabled,
            )
        });
        let progress = state.catalog.progress.get(&definition.id).cloned().unwrap_or_default();
        list = list.push(settings_divider()).push(catalog::record(
            [
                (name.into(), 3),
                (catalog::cell(status).into(), 2),
                (progress_bar(progress), 3),
                (catalog::cell(release.start_date.as_deref().unwrap_or("—")).into(), 2),
                (catalog::cell(release.release_date.as_deref().unwrap_or("—")).into(), 2),
                (catalog::cell(release.owner.as_deref().unwrap_or("—")).into(), 2),
                (catalog::cell(catalog::preview(&definition.description)).into(), 3),
            ],
            menu,
        ));
    }
    if !has_results {
        let empty =
            if loading { "正在加载发布版本…" } else { "没有匹配的发布版本" };
        list = list
            .push(settings_divider())
            .push(container(catalog::cell(i18n.__(empty))).padding([14, 0]));
    }
    content.push(settings_group_card(list)).into()
}

fn progress_bar<'a>(progress: Progress) -> Element<'a, Message> {
    let total = progress.done + progress.started + progress.unstarted + progress.closed;
    if total == 0 {
        return catalog::cell("—").into();
    }
    let segments = [
        (progress.done, Color::from_rgb8(37, 154, 92)),
        (progress.started, Color::from_rgb8(193, 128, 20)),
        (progress.unstarted, Color::from_rgb8(67, 120, 211)),
        (progress.closed, Color::from_rgb8(121, 131, 149)),
    ];
    let bar = row(segments.into_iter().filter(|(count, _)| *count > 0).map(|(count, color)| {
        let width = ((count as f32 / total as f32) * 1000.0).round().max(1.0) as u16;
        container(iced::widget::Space::new())
            .width(Length::FillPortion(width))
            .height(6)
            .style(move |_| {
                container::Style::default().background(color).border(iced::border::rounded(2))
            })
            .into()
    }))
    .width(Length::Fill)
    .spacing(1);
    column![catalog::cell(format!("{}/{}", progress.done, total)), bar].spacing(4).into()
}

pub(in crate::app) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.task_release_settings;
    let Some(draft) = state.draft.as_ref().filter(|draft| {
        super::project_path(app) == state.project_path.as_deref()
            && active_target(app).as_ref() == Some(&draft.target)
    }) else {
        return base;
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let enabled = !state.saving;
    let title = if draft.id.is_some() { "编辑发布版本" } else { "新建发布版本" };
    let mut owners =
        state.catalog.owners.iter().cloned().collect::<std::collections::BTreeSet<_>>();
    if let Some(owner) = &draft.fields.owner {
        owners.insert(owner.clone());
    }
    let board = &app.task_board;
    let tasks: &[desktop_task_model::Task] = match &draft.target {
        Target::Draft(_) => &board.create.candidate_tasks,
        Target::Task(_, _) => &board.task_board_tasks,
        Target::Settings => &[],
    };
    if app.navigation_tabs.project_path.as_deref() == state.project_path.as_deref() {
        owners.extend(board.work_viewer_id.iter().cloned());
    }
    owners.extend(tasks.iter().filter_map(|task| optional_input(&task.assignee)));
    owners.insert(String::new());
    let field = |label: &'static str, value: &'a str, change: fn(String) -> Event| {
        settings_responsive_row(i18n.__(label), "", move || {
            settings_text_input("YYYY-MM-DD", value)
                .width(Length::Fill)
                .on_input_maybe(enabled.then_some(move |value| message(change(value))))
        })
    };
    let mut body = column![
        settings_responsive_row(i18n.__("版本名称"), "", move || {
            settings_text_input(i18n.__("版本名称"), &draft.fields.name)
                .id(NAME_INPUT)
                .width(Length::Fill)
                .on_input_maybe(enabled.then_some(|value| message(Event::Name(value))))
        }),
        settings_responsive_row(i18n.__("颜色"), "", move || {
            catalog::color_control(
                i18n,
                &draft.fields.color,
                true,
                enabled && draft.picker_open,
                enabled.then_some(message(Event::ColorPicker(!draft.picker_open))),
                message(Event::ColorPicker(false)),
                |value| message(Event::Color(value)),
            )
        }),
        settings_responsive_row(i18n.__("状态"), "", move || {
            settings_select(
                [0, 1],
                Some(if draft.fields.status == Status::Released { 1 } else { 0 }),
                |index| {
                    message(Event::Status(if index == 0 {
                        Status::Unreleased
                    } else {
                        Status::Released
                    }))
                },
            )
            .format_labels(move |index| {
                i18n.__(if *index == 0 { "未发布" } else { "已发布" }).to_owned()
            })
            .width(Length::Fill)
            .disabled(!enabled)
        }),
        settings_responsive_row(i18n.__("负责人"), "", move || {
            settings_select(
                owners.iter().cloned(),
                Some(draft.fields.owner.clone().unwrap_or_default()),
                |value| message(Event::Owner(value)),
            )
            .format_labels(move |owner| {
                if owner.is_empty() { i18n.__("无负责人").to_owned() } else { owner.clone() }
            })
            .width(Length::Fill)
            .disabled(!enabled)
        }),
        field("开始日期", &draft.start_date, Event::StartDate),
        field("发布日期", &draft.release_date, Event::ReleaseDate),
        settings_responsive_row(i18n.__("描述"), "", move || {
            let input = settings_text_editor(&draft.description).height(82);
            if enabled {
                input.on_action(|action| message(Event::Description(action)))
            } else {
                input
            }
        }),
    ]
    .spacing(8);
    if let Some(error) = &state.error {
        body = body.push(settings_error_banner(i18n.__(error)));
    }
    catalog::modal(
        i18n,
        base,
        i18n.__(title),
        body,
        620.0,
        message(Event::Close),
        (enabled && valid(draft)).then_some(message(Event::Save)),
    )
}
