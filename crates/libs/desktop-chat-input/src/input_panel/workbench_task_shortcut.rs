use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::popovers::{
    WorkbenchNativeEvent as Event, WorkbenchTaskAgent, WorkbenchTaskAgentCatalog as Catalog, WorkbenchTaskMode as Mode,
    WorkbenchTaskSchedulerPage as Page,
};
use desktop_settings_providers::state::{ModelSettingsState, ProviderModelsSummary};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_muted_text_style,
    settings_text_input_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Id, column, container, scrollable, text, text_input};
use iced::{Element, Length};
use vw_api_acp_model::acp_model_source::AcpModelSource;

use super::media_shortcuts::{shortcut_item, submenu_header};
use super::model_popover::model_matches_query;
use super::quick_message::Message;

pub const SEARCH_ID: &str = "workbench-task-model-search";
pub const RESULTS_ID: &str = "workbench-task-model-results";

#[derive(Clone, Copy)]
pub struct Scheduler<'a> {
    pub page: &'a Page,
    pub models: &'a ModelSettingsState,
}

pub(super) fn view(i18n: I18n, scheduler: Scheduler<'_>) -> Element<'_, Message> {
    match scheduler.page {
        Page::Native { agent, state, query } => {
            use super::execution_model_picker::{Action, Picker};
            let picker = Picker::for_chat(state, query);
            let (model, level) = picker.native_summary(i18n);
            let controls = picker.native_controls(i18n, SEARCH_ID, true).map(|action| {
                match action {
                    Action::Native(change) => Message::WorkbenchTaskNative(Event::Change(change)),
                    _ => Message::WorkbenchTaskSchedulerPageChanged(None),
                }
            });
            let ready = agent.native_scope.as_ref().is_some_and(|scope| state.ready(&scope.backend));
            column![
                submenu_header(&agent.label, Some(open_agents(Mode::NATIVE_ACP))),
                text_input(i18n.__("搜索模型…"), query)
                    .id(Id::new(SEARCH_ID))
                    .on_input(|query| Message::WorkbenchTaskNative(Event::Search(query)))
                    .padding(SETTINGS_CONTROL_PADDING)
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
                    .style(settings_text_input_style),
                container(scrollable(controls).id(Id::new(RESULTS_ID)).direction(Direction::Vertical(
                    Scrollbar::new().width(4).scroller_width(4).spacing(7),
                ))).max_height(224),
                shortcut_item(
                    i18n.__("确认"),
                    Some(level.map_or_else(|| model.clone(), |level| format!("{model} · {level}"))),
                    Icon::Code,
                    ready.then_some(Message::WorkbenchTaskNative(Event::Confirm)),
                ),
            ].spacing(5).width(Length::Fill).into()
        }
        Page::Collaboration | Page::Modes => modes(i18n),
        Page::Agents { mode, catalog } => agents(i18n, *mode, catalog),
        Page::Managed(agent) => managed(i18n, agent),
        Page::Models { agent, query } => model_picker(i18n, scheduler.models, agent, query),
    }
}

#[cfg(test)]
#[path = "workbench_task_shortcut_tests.rs"]
mod tests;

fn collaborate() -> Message {
    Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Collaboration))
}

fn modes(i18n: I18n) -> Element<'static, Message> {
    column![
        submenu_header(
            i18n.__("工作台任务调度"),
            Some(Message::WorkbenchTaskSchedulerPageChanged(None)),
        ),
        shortcut_item(i18n.__("协作任务"), None, Icon::Code, Some(collaborate())),
        shortcut_item(
            "ACP",
            Some(i18n.__("客户端模型").into()),
            Icon::Code,
            Some(open_agents(Mode::CLIENT_ACP)),
        ),
        shortcut_item(
            "ACP",
            Some(i18n.__("智能体原生模型").into()),
            Icon::Code,
            Some(open_agents(Mode::NATIVE_ACP)),
        ),
        shortcut_item(
            "TUI",
            Some(i18n.__("智能体原生模型").into()),
            Icon::Terminal,
            Some(open_agents(Mode::Tui)),
        ),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn open_agents(mode: Mode) -> Message {
    Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Agents {
        mode,
        catalog: Catalog::Loading(Id::unique()),
    }))
}

fn agents(i18n: I18n, mode: Mode, catalog: &Catalog) -> Element<'_, Message> {
    let icon = if mode == Mode::Tui { Icon::Terminal } else { Icon::Code };
    let header = submenu_header(
        i18n.__(mode.label()),
        Some(Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Modes))),
    );
    let body: Element<'_, Message> = match catalog {
        Catalog::Ready(agents) if !agents.is_empty() => {
            let mut rows = column![].spacing(3).width(Length::Fill);
            for agent in agents {
                if !desktop_ui_controls::shiju_cloud_enabled() && agent.key == desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE {
                    continue;
                }
                let message = match mode {
                    Mode::Acp(AcpModelSource::SessionModel) => Message::WorkbenchTaskSchedulerPageChanged(
                        Some(Page::Managed(agent.clone())),
                    ),
                    Mode::Acp(AcpModelSource::CliLocal) => {
                        Message::WorkbenchTaskNative(Event::Open(agent.key.clone()))
                    }
                    Mode::Tui => Message::WorkbenchTaskTuiSelected(agent.key.clone()),
                };
                let id = (agent.label != agent.key).then(|| agent.key.clone());
                rows = rows.push(shortcut_item(&agent.label, id, icon, Some(message)));
            }
            container(scrollable(rows).direction(Direction::Vertical(
                Scrollbar::new().width(4).scroller_width(4).spacing(7),
            )))
            .max_height(224)
            .into()
        }
        _ => {
            let status = match catalog {
                Catalog::Loading(_) => "加载中…",
                Catalog::Ready(_) if mode == Mode::Tui => "此工作台暂无支持任务投递的原生终端",
                Catalog::Failed if mode == Mode::Tui => "无法读取原生终端，请返回后重试",
                Catalog::Ready(_) => "此项目暂无支持该模型来源的 ACP 配置",
                Catalog::Failed => "无法读取 ACP 配置，请返回后重试",
            };
            container(text(i18n.__(status)).size(12).style(settings_muted_text_style))
                .padding([8, 10])
                .into()
        }
    };
    column![header, body].spacing(5).width(Length::Fill).into()
}

fn managed(i18n: I18n, agent: &WorkbenchTaskAgent) -> Element<'_, Message> {
    let choose_model = Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Models {
        agent: agent.clone(),
        query: String::new(),
    }));
    column![
        submenu_header(&agent.label, Some(open_agents(Mode::Acp(AcpModelSource::SessionModel)))),
        shortcut_item(
            i18n.__("使用当前模型"),
            Some(i18n.__("自动投递并回收结果").into()),
            Icon::Code,
            Some(Message::WorkbenchTaskModelSelected(None)),
        ),
        shortcut_item(i18n.__("指定模型"), None, Icon::ChevronRight, Some(choose_model)),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn model_picker<'a>(
    i18n: I18n,
    settings: &'a ModelSettingsState,
    agent: &WorkbenchTaskAgent,
    query: &str,
) -> Element<'a, Message> {
    let selected_agent = agent.clone();
    let search = text_input(i18n.__("搜索模型…"), query)
        .id(Id::new(SEARCH_ID))
        .on_input(move |query| {
            Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Models {
                agent: selected_agent.clone(),
                query,
            }))
        })
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style);
    let query = query.trim().to_ascii_lowercase();
    let mut rows = Vec::new();
    for provider in settings.providers.iter().filter(|provider| provider.id != "acp"
        && desktop_settings_providers::provider_state::provider_visible(&provider.id)) {
        for model in provider.models.iter().filter(|model| model.enabled && model.toolcall) {
            let reference = format!("{}/{}", provider.id, model.id);
            if model_matches_query(&query, &provider.id, &provider.name, &model.id, &model.name)
                || reference.to_ascii_lowercase().contains(&query)
            {
                rows.push(shortcut_item(
                    &model.name,
                    Some(format!("{} · {}", provider.name, model.id)),
                    Icon::Code,
                    Some(Message::WorkbenchTaskModelSelected(Some(reference))),
                ));
            }
        }
    }
    let results: Element<'_, Message> =
        if rows.is_empty() {
            let status = if settings.loading {
                "加载中…"
            } else if query.is_empty() {
                "暂无可选模型（请先在系统设置里启用模型）"
            } else {
                "没有匹配的模型"
            };
            container(text(i18n.__(status)).size(12).style(settings_muted_text_style))
                .padding([8, 10])
                .into()
        } else {
            let rows = iced::widget::Column::with_children(rows).spacing(3).width(Length::Fill);
            container(scrollable(rows).id(Id::new(RESULTS_ID)).direction(Direction::Vertical(
                Scrollbar::new().width(4).scroller_width(4).spacing(7),
            )))
            .max_height(224)
            .into()
        };
    column![
        submenu_header(
            i18n.__("指定模型"),
            Some(Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Managed(agent.clone())))),
        ),
        search,
        results,
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

pub fn model_reference(model: &str, providers: &[ProviderModelsSummary]) -> Option<String> {
    let model = model.trim();
    if model.is_empty()
        || model.chars().any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return None;
    }
    if let Some((provider, id)) = model.split_once('/') {
        return (!provider.is_empty() && provider != "acp" && !id.is_empty())
            .then(|| model.to_owned());
    }
    let mut matches = providers.iter().filter(|provider| {
        provider.id != "acp"
            && provider.models.iter().any(|entry| entry.enabled && entry.id == model)
    });
    let provider = matches.next()?;
    matches.next().is_none().then(|| format!("{}/{model}", provider.id))
}

pub fn acp_task_prompt(i18n: I18n, agent: &str, model: Option<&str>) -> String {
    acp_prompt(i18n, agent, model, None)
}

pub fn native_task_prompt(i18n: I18n, agent: &str, encoded: Option<&str>) -> Option<String> {
    if agent.chars().any(char::is_control) || encoded.is_some_and(|arg| {
        arg.is_empty() || arg.len() > 256 * 1024
            || !arg.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    }) {
        return None;
    }
    Some(acp_prompt(i18n, agent, None, encoded))
}

fn acp_prompt(i18n: I18n, agent: &str, model: Option<&str>, encoded: Option<&str>) -> String {
    let agent = agent.replace('\'', "'\"'\"'");
    let source = match model {
        Some(model) => {
            let model = model.replace('\'', "'\"'\"'");
            format!("session-model --model='{model}'")
        }
        None => match encoded {
            Some(value) => format!("cli-local --acp-native-selection={value}"),
            None => "cli-local".into(),
        },
    };
    let command = format!("shiju workbench start acp '{agent}' --model-source {source} --yes");
    task_prompt(
        i18n,
        "请使用 shiju-cli-workbench 技能处理本条消息中的任务。先用 shiju workbench list 核对当前项目和工作目录。为每项独立任务使用以下命令启动 ACP 会话。使用各自的会话 ID 和请求 ID 投递，先发送互不依赖的任务，再用 wait 和 read 核对并汇总结果。配置或模型来源不可用时，报告具体问题并停止该任务。缺少任务内容时，请先询问。\n\n```sh\n%s\n```",
        &command,
    )
}

pub fn tui_task_prompt(i18n: I18n, app_id: &str, directory: &str) -> String {
    let app_id = app_id.replace('\'', "'\"'\"'");
    let directory = directory.replace('\'', "'\"'\"'");
    let command = format!("shiju workbench start native-cli '{app_id}' --directory='{directory}' --prompt-stdin --yes");
    task_prompt(
        i18n,
        "请将本条消息中的任务投递到工作台。先用 shiju workbench list 和下方相同的 --directory 核对项目。根据本轮需求和会话上下文，为每项独立任务编写可执行的正文，通过标准输入交给下方命令，在工作台新建的原生终端中执行。启动后回报会话 ID 和工作目录，供我在工作台查看。缺少任务内容时，请先询问。\n\n```sh\n%s\n```",
        &command,
    )
}

fn task_prompt(i18n: I18n, template: &str, command: &str) -> String {
    let prompt = i18n.sprintf(template, &[command.into()]);
    format!("{prompt}\n\n{}\n", i18n.__("任务清单"))
}
