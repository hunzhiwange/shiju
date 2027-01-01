use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_modal_header, settings_muted_text_style,
};
use crate::app::i18n::I18n;
use crate::app::message::ViewMessage;
use crate::app::message::task_quick_actions::{self as domain, Origin};
use crate::app::views::task_board::style::{muted_icon, quiet_action};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_chat_input::input_panel::quick_actions::task_quick_action_draft;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::panels::{
    settings_modal_layout_with_scroll_id, settings_modal_overlay_with_escape,
};
use iced::widget::{button, column, container, operation, row, scrollable, text};
use iced::{Alignment, Element, Length, Task};
use task_file_store::task_quick_actions::{self as catalog, TaskQuickAction};
use vw_api_project::ProjectDto;
use vw_api_transport::ProjectId;

const TITLE: &str = "任务快捷操作";
const TASK_UNAVAILABLE: &str = "任务已不可访问，未打开快捷操作草稿";
const ACTION_UNAVAILABLE: &str = "快捷操作已更新或归档，请重新选择";
const BODY_SCROLL: &str = "task-quick-action-preview";

#[derive(Clone, Debug)]
pub enum Event {
    Open { project_path: String, task_id: String, action_id: Option<u64> },
    Loaded(u64, Result<Choices, &'static str>),
    RetryCatalog,
    CatalogLoaded(u64, CatalogResult),
    Select(u64),
    Confirm,
    Confirmed(u64, Result<ProjectDto, &'static str>),
    Close,
}

#[derive(Default)]
pub(crate) struct State {
    request: u64,
    dialog: Option<Dialog>,
    catalog_request: u64,
    sidebar: Option<Sidebar>,
}

impl State {
    pub(crate) fn close(&mut self) {
        self.dialog = None;
        self.sidebar = None;
    }
}

type CatalogResult = Result<Vec<(u64, String)>, &'static str>;

struct Sidebar {
    origin: Origin,
    task_id: String,
    gateway_user_generation: u64,
    actions: Option<CatalogResult>,
}

struct Dialog {
    origin: Origin,
    task_id: String,
    stage: Stage,
}

enum Stage {
    Loading(Option<u64>),
    Choose(Choices),
    Preview { choices: Choices, action: TaskQuickAction, draft: String, verifying: bool },
}

#[derive(Clone, Debug)]
pub struct Choices {
    project_id: ProjectId,
    context: Context,
    actions: Vec<TaskQuickAction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Context {
    title: Option<String>,
    description: String,
}

fn message(event: Event) -> Message {
    Message::TaskQuickActions(Box::new(domain::Event::Board(event)))
}

fn detail_open(app: &App, task_id: &str) -> bool {
    app.task_board_active()
        && !app.navigation_panels.show_system_settings
        && !app.task_board.task_board_create_modal_open
        && !app.task_board.task_board_settings_modal_open
        && app.task_board.task_board_viewing_logs.as_ref().is_some_and(|task| task.id == task_id)
}

fn current(dialog: &Dialog, app: &App) -> bool {
    detail_open(app, &dialog.task_id)
        && dialog.origin.matches(app, app.resource_tabs.boards.project(&app.navigation_tabs).as_deref())
}

async fn task_context(
    origin: &Origin,
    task_id: &str,
) -> Result<(ProjectDto, Context), &'static str> {
    let (client, project) = origin.resolve().await?;
    let scope = desktop_session::session_gateway::active_agent_scheduler_scope(
        client.endpoint().clone(),
        project.id.clone(),
    )
    .map_err(|_| TASK_UNAVAILABLE)?;
    let snapshot = gateway_scheduler::GatewaySchedulerClient::new(client.transport().clone())
        .agent_scheduler_status(&scope)
        .await
        .map_err(|_| TASK_UNAVAILABLE)?;
    if snapshot.project_id != project.id {
        return Err(TASK_UNAVAILABLE);
    }
    let task = snapshot
        .tasks
        .into_iter()
        .find(|task| task.task_id.as_ref() == task_id && task.project_id == project.id)
        .ok_or(TASK_UNAVAILABLE)?;
    Ok((project, Context { title: task.read_model.title, description: task.prompt }))
}

pub(crate) fn load_sidebar(app: &mut App) -> Task<Message> {
    let (Some(project_path), Some(task)) = (
        app.resource_tabs.boards.project(&app.navigation_tabs).as_deref(),
        app.task_board.task_board_viewing_logs.as_ref(),
    ) else {
        return Task::none();
    };
    if !app.task_board_active() {
        return Task::none();
    }
    let origin = Origin::new(app, project_path);
    let state = &mut app.task_quick_actions.board;
    state.catalog_request = state.catalog_request.wrapping_add(1);
    let request = state.catalog_request;
    state.sidebar = Some(Sidebar {
        origin: origin.clone(),
        task_id: task.id.clone(),
        gateway_user_generation: app.session_state.gateway_user_generation,
        actions: None,
    });
    Task::perform(
        async move {
            let (_, project) = origin.resolve().await?;
            let actions = origin.catalog(&project, catalog::list).await?;
            Ok(actions.into_iter().map(|action| (action.id, action.name)).collect())
        },
        move |result| message(Event::CatalogLoaded(request, result)),
    )
}

fn open(
    app: &mut App,
    project_path: String,
    task_id: String,
    action_id: Option<u64>,
) -> Task<Message> {
    let origin = Origin::new(app, &project_path);
    let dialog = Dialog {
        origin: origin.clone(),
        task_id: task_id.clone(),
        stage: Stage::Loading(action_id),
    };
    if !current(&dialog, app) {
        return domain::warning(app, "项目已切换，未打开快捷操作草稿");
    }
    app.task_board.detail.toolbar = None;

    let state = &mut app.task_quick_actions.board;
    state.request = state.request.wrapping_add(1);
    let request = state.request;
    state.dialog = Some(dialog);
    Task::perform(
        async move {
            let (project, context) = task_context(&origin, &task_id).await?;
            let actions = origin.catalog(&project, catalog::list).await?;
            Ok(Choices { project_id: project.id, context, actions })
        },
        move |result| message(Event::Loaded(request, result)),
    )
}

fn preview(i18n: I18n, task_id: &str, choices: Choices, id: u64) -> Option<Stage> {
    let action = choices.actions.iter().find(|action| action.id == id)?.clone();
    let draft = task_quick_action_draft(
        i18n,
        task_id,
        choices.context.title.as_deref(),
        &choices.context.description,
        &action.prompt,
    );
    Some(Stage::Preview { choices, action, draft, verifying: false })
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    match event {
        Event::Open { project_path, task_id, action_id } => {
            return open(app, project_path, task_id, action_id);
        }
        Event::RetryCatalog => return load_sidebar(app),
        Event::CatalogLoaded(request, result) => {
            let board = &mut app.task_quick_actions.board;
            if board.catalog_request == request
                && let Some(sidebar) = &mut board.sidebar
            {
                sidebar.actions = Some(result);
            }
            return Task::none();
        }
        Event::Close => {
            app.task_quick_actions.board.dialog = None;
            return Task::none();
        }
        Event::Loaded(request, _) | Event::Confirmed(request, _)
            if request != app.task_quick_actions.board.request =>
        {
            return Task::none();
        }
        _ => {}
    }

    let Some(dialog) = app.task_quick_actions.board.dialog.as_ref() else {
        return Task::none();
    };
    if !current(dialog, app) {
        app.task_quick_actions.board.dialog = None;
        return domain::warning(app, "项目或页面已切换，未打开快捷操作草稿");
    }

    let i18n = I18n::new(app.general_settings.desktop_locale);
    let state = &mut app.task_quick_actions.board;
    let Some(dialog) = &mut state.dialog else {
        return Task::none();
    };
    match event {
        Event::Loaded(_, result) => {
            let Stage::Loading(action_id) = dialog.stage else {
                return Task::none();
            };
            let stage = result.and_then(|choices| {
                if let Some(id) = action_id {
                    preview(i18n, &dialog.task_id, choices, id).ok_or(ACTION_UNAVAILABLE)
                } else {
                    Ok(Stage::Choose(choices))
                }
            });
            match stage {
                Ok(stage) => dialog.stage = stage,
                Err(error) => {
                    state.dialog = None;
                    if error == ACTION_UNAVAILABLE {
                        return Task::batch([load_sidebar(app), domain::warning(app, error)]);
                    }
                    return domain::warning(app, error);
                }
            }
        }
        Event::Select(id) => {
            if let Stage::Choose(choices) = &dialog.stage
                && let Some(stage) = preview(i18n, &dialog.task_id, choices.clone(), id)
            {
                dialog.stage = stage;
                return operation::snap_to(BODY_SCROLL, scrollable::RelativeOffset::START);
            }
        }
        Event::Confirm => {
            let Stage::Preview { choices, action, verifying, .. } = &mut dialog.stage else {
                return Task::none();
            };
            if *verifying {
                return Task::none();
            }
            *verifying = true;
            let (origin, task_id) = (dialog.origin.clone(), dialog.task_id.clone());
            let (project_id, context, action) =
                (choices.project_id.clone(), choices.context.clone(), action.clone());
            let request = state.request;
            return Task::perform(
                async move {
                    let (project, fresh_context) = task_context(&origin, &task_id).await?;
                    if project.id != project_id || fresh_context != context {
                        return Err("任务已更新，请重新预览快捷操作");
                    }
                    let actions = origin.catalog(&project, catalog::list).await?;
                    if !actions.contains(&action) {
                        return Err(ACTION_UNAVAILABLE);
                    }
                    Ok(project)
                },
                move |result| message(Event::Confirmed(request, result)),
            );
        }
        Event::Confirmed(_, result) => {
            let Some(Dialog {
                origin, stage: Stage::Preview { draft, verifying: true, .. }, ..
            }) = state.dialog.take()
            else {
                return Task::none();
            };
            return match result {
                Ok(project) => crate::app::message::chat::session::run_task_quick_action(
                    app,
                    origin.path,
                    project,
                    draft,
                ),
                Err(ACTION_UNAVAILABLE) => {
                    Task::batch([load_sidebar(app), domain::warning(app, ACTION_UNAVAILABLE)])
                }
                Err(error) => domain::warning(app, error),
            };
        }
        Event::Open { .. } | Event::Close | Event::RetryCatalog | Event::CatalogLoaded(..) => {}
    }
    Task::none()
}

pub(crate) fn entry<'a>(app: &App, task_id: &str) -> Option<Element<'a, Message>> {
    if !detail_open(app, task_id) {
        return None;
    }
    let project_path = app.resource_tabs.boards.project(&app.navigation_tabs).clone()?;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    Some(
        button(text(i18n.__(TITLE)).size(13))
            .padding([8, 12])
            .style(rounded_action_btn_style)
            .on_press(message(Event::Open {
                project_path,
                task_id: task_id.to_owned(),
                action_id: None,
            }))
            .into(),
    )
}

pub(in crate::app::views::task_board) fn sidebar_entries<'a>(
    app: &App,
    task_id: &str,
) -> (Option<usize>, Option<Element<'a, Message>>) {
    catalog_entries(app, task_id, app.task_board.detail.quick_actions_collapsed)
}

pub(in crate::app::views::task_board) fn toolbar_entries<'a>(
    app: &App,
    task_id: &str,
) -> Option<Element<'a, Message>> {
    catalog_entries(app, task_id, false).1
}

fn catalog_entries<'a>(
    app: &App,
    task_id: &str,
    collapsed: bool,
) -> (Option<usize>, Option<Element<'a, Message>>) {
    if !detail_open(app, task_id) {
        return (None, None);
    }
    let sidebar = app.task_quick_actions.board.sidebar.as_ref().filter(|sidebar| {
        sidebar.task_id == task_id
            && sidebar.gateway_user_generation == app.session_state.gateway_user_generation
            && sidebar.origin.visible_in(app, app.resource_tabs.boards.project(&app.navigation_tabs).as_deref())
    });
    let Some(sidebar) = sidebar else {
        return (None, entry(app, task_id));
    };
    if collapsed {
        let count = match &sidebar.actions {
            Some(Ok(actions)) if !actions.is_empty() => Some(actions.len()),
            _ => None,
        };
        return (count, None);
    }
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let status = |label: &'static str| {
        container(
            text(i18n.__(label))
                .size(12)
                .style(settings_muted_text_style)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .padding([5, 7])
    };
    let (count, content) = match &sidebar.actions {
        None => (None, status("正在加载快捷操作…").into()),
        Some(Err(error)) => (
            None,
            column![
                status(error),
                sidebar_action(Icon::ArrowClockwise, i18n.__("重试"), message(Event::RetryCatalog)),
            ]
            .spacing(2)
            .into(),
        ),
        Some(Ok(actions)) if actions.is_empty() => (
            None,
            sidebar_action(
                Icon::Gear,
                i18n.__("管理快捷操作"),
                Message::View(Box::new(ViewMessage::OpenSystemSettingsTab(
                    desktop_settings_shell::SystemTab::TaskQuickActions,
                ))),
            ),
        ),
        Some(Ok(actions)) => {
            let items = actions.iter().map(|(id, name)| {
                sidebar_action(
                    Icon::Play,
                    name,
                    message(Event::Open {
                        project_path: sidebar.origin.path.clone(),
                        task_id: task_id.to_owned(),
                        action_id: Some(*id),
                    }),
                )
            });
            (Some(actions.len()), column(items).spacing(2).width(Length::Fill).into())
        }
    };
    (count, Some(content))
}

fn sidebar_action(icon: Icon, label: &str, message: Message) -> Element<'static, Message> {
    button(
        row![
            icon_svg(icon, 14.0).style(muted_icon),
            SingleLineLabel::new(label.to_owned(), 13.0),
            icon_svg(Icon::ChevronRight, 12.0).style(muted_icon),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 7])
    .style(quiet_action)
    .on_press(message)
    .into()
}

pub(crate) fn view_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some(dialog) = app.task_quick_actions.board.dialog.as_ref() else {
        return base;
    };
    if !detail_open(app, &dialog.task_id)
        || !dialog.origin.visible_in(app, app.resource_tabs.boards.project(&app.navigation_tabs).as_deref())
    {
        return base;
    }
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close = message(Event::Close);
    let header =
        settings_modal_header(text(i18n.__(TITLE)).size(18), settings_close_button(close.clone()));
    let mut body =
        column![text(&dialog.task_id).size(13).style(settings_muted_text_style)].spacing(12);
    let mut footer = row![
        button(text(i18n.__("取消")).size(13))
            .padding([8, 12])
            .style(rounded_action_btn_style)
            .on_press(close.clone())
    ]
    .spacing(8);
    match &dialog.stage {
        Stage::Loading(_) => body = body.push(text(i18n.__("正在加载快捷操作…"))),
        Stage::Choose(choices) => {
            if let Some(title) = &choices.context.title {
                body = body.push(text(title));
            }
            if choices.actions.is_empty() {
                body = body.push(text(i18n.__("请在任务池的「配置」中为当前项目添加快捷操作。")));
            }
            for action in &choices.actions {
                body = body.push(
                    button(text(&action.name).size(13))
                        .padding([8, 12])
                        .style(rounded_action_btn_style)
                        .on_press(message(Event::Select(action.id))),
                );
            }
        }
        Stage::Preview { action, draft, verifying, .. } => {
            body = column![
                text(&action.name).size(16),
                text(i18n.__("确认后将在新会话中运行。")).size(13).style(settings_muted_text_style),
                text(draft),
            ]
            .spacing(12);
            footer = footer.push(
                button(
                    text(i18n.__(if *verifying {
                        "正在核对任务…"
                    } else {
                        "运行快捷操作"
                    }))
                    .size(13),
                )
                .padding([8, 12])
                .style(primary_action_btn_style)
                .on_press_maybe((!*verifying).then_some(message(Event::Confirm))),
            );
        }
    }
    let card =
        settings_modal_layout_with_scroll_id(header, body, Some(footer.into()), Some(BODY_SCROLL))
            .width(Length::Fill)
            .max_width(640)
            .height(Length::Fill)
            .max_height(520);
    settings_modal_overlay_with_escape(base, close, card)
}
