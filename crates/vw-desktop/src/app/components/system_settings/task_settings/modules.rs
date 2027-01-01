use super::catalog;
use crate::app::components::system_settings_common::*;
use crate::app::i18n::I18n;
use crate::app::message::task_board::{
    next_agent_scheduler_status_generation, resolve_task_board_scheduler_scope,
};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_ui_controls::system_settings_common::panels::settings_responsive_row;
use iced::widget::{column, container, operation, row, text, text_editor};
use iced::{Alignment, Element, Length, Task};
use std::collections::BTreeSet;
use vw_api_agent_scheduler::{AgentSchedulerTaskModuleDto, AgentSchedulerTaskModuleMutation};

const NAME_INPUT: &str = "task-module-setting-name";

#[derive(Default)]
pub(in crate::app) struct State {
    project_path: Option<String>,
    modules: Vec<AgentSchedulerTaskModuleDto>,
    owners: BTreeSet<String>,
    query: String,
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

struct Draft {
    original: Option<AgentSchedulerTaskModuleDto>,
    task_id: Option<String>,
    name: String,
    color: String,
    description: text_editor::Content,
    owner: String,
    picker_open: bool,
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    New,
    NewForTask {
        name: String,
        task_id: String,
    },
    Edit(String),
    NameChanged(String),
    ColorChanged(String),
    DescriptionChanged(text_editor::Action),
    OwnerChanged(String),
    ColorPicker(bool),
    Search(String),
    ShowArchived(bool),
    Close,
    Save,
    Archive(String),
    Loaded {
        project_path: String,
        request_id: u64,
        changed: bool,
        result: Result<LoadedDirectory, String>,
    },
}

#[derive(Debug, Clone)]
pub struct LoadedDirectory {
    modules: Vec<AgentSchedulerTaskModuleDto>,
    owners: Option<BTreeSet<String>>,
}

pub(in crate::app) fn update(app: &mut App, event: Event) -> Task<Message> {
    if let Event::Loaded { project_path, request_id, changed, result } = event {
        let selected = super::project_path(app) == Some(project_path.as_str());
        let state = &mut app.task_module_settings;
        if state.pending != Some(request_id)
            || state.project_path.as_deref() != Some(project_path.as_str())
        {
            return Task::none();
        }
        state.pending = None;
        state.saving = false;
        match result {
            Ok(LoadedDirectory { modules, owners }) => {
                if let Some(owners) = owners {
                    state.owners = owners;
                }
                use desktop_task_board::detail::{Event as DetailEvent, Field};
                let return_to_task = changed
                    && selected
                    && app.task_board.detail.editor == Some(Field::ModuleDefinition)
                    && app.task_board.detail.project == project_path
                    && !app.navigation_panels.show_system_settings;
                let created = if return_to_task {
                    state.draft.as_ref().and_then(|draft| {
                        let task_id = draft.task_id.as_ref()?;
                        let tag = modules.iter().find(|tag| {
                            tag.definition.name == draft.name.trim() && !tag.definition.archived
                        })?;
                        Some((task_id.clone(), tag.definition.id.clone()))
                    })
                } else {
                    None
                };
                state.modules = modules;
                if app.task_board.task_board_create_modal_open
                    && app.task_board.create.project_path.as_deref() == Some(project_path.as_str())
                {
                    app.task_board.create.modules.clone_from(&state.modules);
                    if let Some(ids) = app.task_board.task_board_draft.module_ids.as_mut() {
                        ids.retain(|id| {
                            state.modules.iter().any(|module| {
                                &module.definition.id == id && !module.definition.archived
                            })
                        });
                    }
                }
                if changed {
                    state.draft = None;
                }
                let catalog_generation =
                    if changed { next_agent_scheduler_status_generation() } else { request_id };
                if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == Some(project_path.as_str())
                    && catalog_generation >= app.task_board.task_modules_generation
                {
                    app.task_board.task_modules.clone_from(&state.modules);
                    app.task_board.task_modules_generation = catalog_generation;
                }
                if changed && selected {
                    let toast = app.show_localized_toast(
                        crate::app::state::ToastKind::Success,
                        "模块目录已保存",
                        vec![],
                    );
                    if let Some((task_id, module_id)) = created {
                        let message = crate::app::message::TaskBoardMessage::Detail(
                            DetailEvent::ModuleCreated { task_id, module_id },
                        );
                        return Task::batch([toast, Task::done(message.into())]);
                    }
                    return toast;
                }
            }
            Err(error) => {
                state.error = Some(error.clone());
                if changed && selected {
                    return app.show_error_toast(error);
                }
            }
        }
        return Task::none();
    }

    let Some(project_path) = super::project_path(app).map(str::to_owned) else {
        return Task::none();
    };
    let state = &mut app.task_module_settings;
    if state.project_path.as_ref() != Some(&project_path) {
        if !matches!(&event, Event::Refresh | Event::NewForTask { .. }) {
            return Task::none();
        }
        *state = State { project_path: Some(project_path.clone()), ..State::default() };
    }
    match event {
        Event::Search(value) => {
            state.query = value;
            return Task::none();
        }
        Event::ShowArchived(show) => {
            state.show_archived = show;
            return Task::none();
        }
        _ => {}
    }
    if state.pending.is_some() {
        return Task::none();
    }

    let mutation = match event {
        Event::Refresh => None,
        Event::New | Event::NewForTask { .. } => {
            let (name, task_id) = if let Event::NewForTask { name, task_id } = event {
                (name, Some(task_id))
            } else {
                (String::new(), None)
            };
            state.error = None;
            state.draft = Some(Draft {
                original: None,
                task_id,
                name,
                color: catalog::DEFAULT_COLOR.to_owned(),
                description: text_editor::Content::new(),
                owner: String::new(),
                picker_open: false,
            });
            return operation::focus(NAME_INPUT);
        }
        Event::Edit(id) => {
            if let Some(module) = state
                .modules
                .iter()
                .find(|module| module.definition.id == id && !module.definition.archived)
            {
                state.error = None;
                state.draft = Some(Draft {
                    original: Some(module.clone()),
                    task_id: None,
                    name: module.definition.name.clone(),
                    color: module.definition.color.clone(),
                    description: text_editor::Content::with_text(&module.definition.description),
                    owner: module.owner.clone().unwrap_or_default(),
                    picker_open: false,
                });
                return operation::focus(NAME_INPUT);
            }
            return Task::none();
        }
        Event::NameChanged(value) => {
            if let Some(draft) = state.draft.as_mut() {
                draft.name = value;
            }
            return Task::none();
        }
        Event::ColorChanged(value) => {
            if let Some(draft) = state.draft.as_mut() {
                draft.color = value;
            }
            return Task::none();
        }
        Event::DescriptionChanged(action) => {
            if let Some(draft) = state.draft.as_mut() {
                draft.description.perform(action);
            }
            return Task::none();
        }
        Event::OwnerChanged(owner) => {
            if let Some(draft) = state.draft.as_mut() {
                draft.owner = owner;
            }
            return Task::none();
        }
        Event::ColorPicker(open) => {
            if let Some(draft) = state.draft.as_mut() {
                draft.picker_open = open;
            }
            return Task::none();
        }
        Event::Close => {
            state.draft = None;
            state.error = None;
            use desktop_task_board::detail::{Field, PROPERTY_INPUT_ID};
            if app.task_board.detail.editor == Some(Field::ModuleDefinition)
                && app.task_board.detail.project == project_path
                && !app.navigation_panels.show_system_settings
            {
                app.task_board.detail.editor = Some(Field::Modules);
                return operation::focus(PROPERTY_INPUT_ID);
            }
            return Task::none();
        }
        Event::Save => {
            let Some(draft) = state.draft.as_ref() else {
                return Task::none();
            };
            let name = draft.name.trim().to_owned();
            let color = draft.color.trim().to_ascii_uppercase();
            if name.is_empty() || catalog::palette_color(&color).is_none() {
                return Task::none();
            }
            let description = draft.description.text().trim().to_owned();
            let owner = (!draft.owner.is_empty()).then(|| draft.owner.clone());
            Some(match draft.original.as_ref() {
                Some(original) => AgentSchedulerTaskModuleMutation::Update {
                    id: original.definition.id.clone(),
                    name,
                    color,
                    description,
                    owner,
                },
                None => {
                    AgentSchedulerTaskModuleMutation::Create { name, color, description, owner }
                }
            })
        }
        Event::Archive(id) => Some(AgentSchedulerTaskModuleMutation::Archive { id }),
        Event::Loaded { .. } | Event::Search(_) | Event::ShowArchived(_) => return Task::none(),
    };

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
                let modules = client.agent_scheduler_mutate_task_modules(&scope, &mutation).await?;
                Ok(LoadedDirectory { modules, owners: None })
            } else {
                let snapshot = client.agent_scheduler_status(&scope).await?;
                let owners = snapshot
                    .tasks
                    .iter()
                    .flat_map(|task| {
                        [task.read_model.assignee.as_deref(), task.read_model.created_by.as_deref()]
                    })
                    .flatten()
                    .chain(snapshot.read_model.viewer_id.as_deref())
                    .filter(|id| !id.trim().is_empty())
                    .map(str::to_owned)
                    .collect();
                Ok(LoadedDirectory { modules: snapshot.read_model.modules, owners: Some(owners) })
            }
        },
        move |result| {
            Message::TaskModuleSettings(Box::new(Event::Loaded {
                project_path: result_project_path.clone(),
                request_id,
                changed,
                result,
            }))
        },
    )
}

fn message(event: Event) -> Message {
    Message::TaskModuleSettings(Box::new(event))
}

pub(super) fn view(app: &App) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let title = settings_page_heading(i18n.__("模块"), i18n.__("为项目任务维护可复用的模块。"));
    let mut content = column![title].spacing(18);
    let Some(project) = super::project_path(app) else {
        return content.into();
    };
    let state = &app.task_module_settings;
    if state.project_path.as_deref() != Some(project) {
        return content
            .push(catalog::action(i18n.__("加载模块"), Some(message(Event::Refresh))))
            .into();
    }
    let enabled = state.pending.is_none();
    let query = state.query.trim().to_lowercase();
    let search = settings_text_input(i18n.__("按名称、负责人或描述搜索"), &state.query)
        .on_input(|value| message(Event::Search(value)));
    let create = catalog::primary(
        i18n.__("新建模块"),
        Some(Icon::Plus),
        enabled.then_some(message(Event::New)),
    );
    content = content.push(catalog::toolbar(search.into(), create));
    content = content.push(
        settings_toggle(state.show_archived)
            .label(i18n.__("显示已归档"))
            .text_size(13)
            .on_toggle(|show| message(Event::ShowArchived(show))),
    );
    if let Some(error) = state.error.as_ref() {
        content = content.push(
            row![
                container(settings_error_banner(error)).width(Length::Fill),
                catalog::action(i18n.__("刷新"), enabled.then_some(message(Event::Refresh))),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    let mut list = column![catalog::record(
        [
            (catalog::cell(i18n.__("名称")).into(), 2),
            (catalog::cell(i18n.__("负责人")).into(), 2),
            (catalog::cell(i18n.__("描述")).into(), 3),
        ],
        None
    )];
    let mut has_results = false;
    for record in &state.modules {
        let module = &record.definition;
        let owner = record.owner.as_deref().unwrap_or("");
        if (module.archived && !state.show_archived)
            || !(catalog::matches_search(&module.name, &query)
                || catalog::matches_search(&module.description, &query)
                || catalog::matches_search(owner, &query))
        {
            continue;
        }
        has_results = true;
        let mut name = row![].spacing(9).align_y(Alignment::Center);
        if let Some(color) = catalog::palette_color(&module.color) {
            name = name.push(catalog::color_dot(color, 10.0));
        }
        name = name.push(text(&module.name).size(14));
        let name: Element<'_, Message> = if module.archived {
            column![name, catalog::cell(i18n.__("已归档"))].spacing(3).into()
        } else {
            name.into()
        };
        let menu = (!module.archived).then(|| {
            catalog::menu(
                vec![
                    (i18n.__("编辑"), message(Event::Edit(module.id.clone()))),
                    (i18n.__("归档"), message(Event::Archive(module.id.clone()))),
                ],
                enabled,
            )
        });
        let description = if module.description.is_empty() { "—" } else { &module.description };
        list = list.push(settings_divider()).push(catalog::record(
            [
                (name, 2),
                (
                    catalog::cell(if owner.is_empty() { i18n.__("无负责人") } else { owner })
                        .into(),
                    2,
                ),
                (catalog::cell(catalog::preview(description)).into(), 3),
            ],
            menu,
        ));
    }
    if !has_results {
        let status = if !enabled {
            "正在加载模块…"
        } else if state.modules.is_empty() && query.is_empty() {
            "项目暂无模块"
        } else {
            "没有匹配的结果"
        };
        list = list
            .push(settings_divider())
            .push(container(catalog::cell(i18n.__(status))).padding([18, 0]));
    }
    content.push(settings_group_card(list)).into()
}

pub(in crate::app) fn overlay<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.task_module_settings;
    let Some(draft) =
        state.draft.as_ref().filter(|_| super::project_path(app) == state.project_path.as_deref())
    else {
        return base;
    };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let title = if draft.original.is_some() { "编辑模块" } else { "新建模块" };
    let enabled = state.pending.is_none();
    let mut owners = state.owners.clone();
    if app.resource_tabs.boards.project(&app.navigation_tabs).as_deref() == state.project_path.as_deref() {
        owners.extend(app.task_board.work_viewer_id.iter().cloned());
        owners.extend(
            app.task_board
                .task_board_tasks
                .iter()
                .filter(|task| !task.assignee.is_empty())
                .map(|task| task.assignee.clone()),
        );
    }
    owners.extend(state.modules.iter().filter_map(|module| module.owner.clone()));
    owners.insert(draft.owner.clone());
    owners.insert(String::new());
    let mut body = column![
        settings_responsive_row(i18n.__("名称"), "", move || {
            let input = settings_text_input(i18n.__("模块名称"), &draft.name).id(NAME_INPUT);
            if enabled { input.on_input(|value| message(Event::NameChanged(value))) } else { input }
        }),
        settings_divider(),
        settings_responsive_row(i18n.__("描述"), "", move || {
            let input = settings_text_editor(&draft.description)
                .height(80)
                .placeholder(i18n.__("说明何时使用这个模块"));
            let input = if enabled {
                input.on_action(|action| message(Event::DescriptionChanged(action)))
            } else {
                input
            };
            desktop_ui_controls::selectable_text::with_text_area_menu(i18n, &draft.description, input)
        }),
        settings_divider(),
        settings_responsive_row(i18n.__("负责人"), "", move || {
            settings_select(owners.iter().cloned(), Some(draft.owner.clone()), |owner| {
                message(Event::OwnerChanged(owner))
            })
            .format_labels(move |owner| {
                if owner.is_empty() { i18n.__("无负责人").to_owned() } else { owner.clone() }
            })
            .width(Length::Fill)
            .disabled(!enabled)
        }),
        settings_divider(),
        settings_responsive_row(i18n.__("颜色"), "", move || {
            catalog::color_control(
                i18n,
                &draft.color,
                true,
                enabled && draft.picker_open,
                enabled.then_some(message(Event::ColorPicker(!draft.picker_open))),
                message(Event::ColorPicker(false)),
                |value| message(Event::ColorChanged(value)),
            )
        }),
    ]
    .spacing(8);
    if let Some(error) = state.error.as_ref() {
        body = body.push(settings_error_banner(error));
    }
    let valid =
        enabled && !draft.name.trim().is_empty() && catalog::palette_color(&draft.color).is_some();
    catalog::modal(
        i18n,
        base,
        i18n.__(title),
        body,
        460.0,
        message(Event::Close),
        valid.then_some(message(Event::Save)),
    )
}
