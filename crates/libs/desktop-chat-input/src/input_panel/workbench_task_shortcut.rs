use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::popovers::{
    WorkbenchTaskAgent, WorkbenchTaskAgentCatalog as Catalog, WorkbenchTaskSchedulerPage as Page,
};
use desktop_settings_providers::state::{ModelSettingsState, ProviderModelsSummary};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_muted_text_style,
    primary_action_btn_style, settings_text_editor, settings_text_input_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Id, button, column, container, scrollable, text, text_editor, text_input};
use iced::{Element, Length};
use vw_api_acp_model::acp_model_source::AcpModelSource;

use super::media_shortcuts::{shortcut_item, submenu_header};
use super::model_popover::model_matches_query;
use super::quick_message::Message;

pub const SEARCH_ID: &str = "workbench-task-model-search";
pub const RESULTS_ID: &str = "workbench-task-model-results";
pub const NATIVE_TASK_EDITOR_ID: &str = "workbench-native-task-editor";

#[derive(Clone, Copy)]
pub struct Scheduler<'a> {
    pub page: &'a Page,
    pub models: &'a ModelSettingsState,
}

pub(super) fn view(i18n: I18n, scheduler: Scheduler<'_>) -> Element<'_, Message> {
    match scheduler.page {
        Page::Modes => modes(i18n),
        Page::Agents { source, catalog } => agents(i18n, *source, catalog),
        Page::Managed(agent) => managed(i18n, agent),
        Page::Models { agent, query } => model_picker(i18n, scheduler.models, agent, query),
        Page::NativeCodex { editor, submission } => native_task(i18n, editor, submission.is_some()),
    }
}

fn modes(i18n: I18n) -> Element<'static, Message> {
    column![
        submenu_header(
            i18n.__("工作台任务调度"),
            Some(Message::WorkbenchTaskSchedulerPageChanged(None)),
        ),
        shortcut_item(
            i18n.__("受管 ACP"),
            Some(i18n.__("网关模型").into()),
            Icon::ChevronRight,
            Some(open_agents(AcpModelSource::SessionModel)),
        ),
        shortcut_item(
            i18n.__("原生 ACP"),
            Some(i18n.__("CLI 本地模型").into()),
            Icon::ChevronRight,
            Some(open_agents(AcpModelSource::CliLocal)),
        ),
        shortcut_item(
            i18n.__("Codex 原生终端"),
            Some(i18n.__("发布后直接执行").into()),
            Icon::Terminal,
            Some(Message::WorkbenchTaskSchedulerPageChanged(Some(Page::NativeCodex {
                editor: text_editor::Content::new(),
                submission: None,
            }))),
        ),
    ]
    .spacing(5)
    .width(Length::Fill)
    .into()
}

fn native_task<'a>(i18n: I18n, content: &'a text_editor::Content, submitting: bool) -> Element<'a, Message> {
    let editor = settings_text_editor(content)
        .id(Id::new(NATIVE_TASK_EDITOR_ID))
        .placeholder(i18n.__("输入任务内容"))
        .height(112);
    let editor = if submitting { editor } else { editor.on_action(Message::WorkbenchNativeTaskEdited) };
    let label = if submitting { "正在发布…" } else { "发布并执行" };
    let publish = button(text(i18n.__(label)))
        .padding([7, 12])
        .style(primary_action_btn_style)
        .on_press_maybe((!submitting && !content.text().trim().is_empty()).then_some(Message::PublishWorkbenchNativeTask));
    column![
        submenu_header(
            i18n.__("Codex 原生终端"),
            (!submitting).then_some(Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Modes))),
        ),
        editor,
        publish,
    ]
    .spacing(7)
    .width(Length::Fill)
    .into()
}

fn open_agents(source: AcpModelSource) -> Message {
    Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Agents {
        source,
        catalog: Catalog::Loading(Id::unique()),
    }))
}

fn agents(i18n: I18n, source: AcpModelSource, catalog: &Catalog) -> Element<'_, Message> {
    let title = match source {
        AcpModelSource::SessionModel => "受管 ACP",
        AcpModelSource::CliLocal => "原生 ACP",
    };
    let header = submenu_header(
        i18n.__(title),
        Some(Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Modes))),
    );
    let body: Element<'_, Message> = match catalog {
        Catalog::Ready(agents) if !agents.is_empty() => {
            let mut rows = column![].spacing(3).width(Length::Fill);
            for agent in agents {
                let message = match source {
                    AcpModelSource::SessionModel => Message::WorkbenchTaskSchedulerPageChanged(
                        Some(Page::Managed(agent.clone())),
                    ),
                    AcpModelSource::CliLocal => {
                        Message::MediaPromptSelected(acp_task_prompt(i18n, &agent.key, None))
                    }
                };
                let id = (agent.label != agent.key).then(|| agent.key.clone());
                rows = rows.push(shortcut_item(&agent.label, id, Icon::Code, Some(message)));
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
        submenu_header(&agent.label, Some(open_agents(AcpModelSource::SessionModel))),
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
    for provider in settings.providers.iter().filter(|provider| provider.id != "acp") {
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
    let agent = agent.replace('\'', "'\"'\"'");
    let source = match model {
        Some(model) => {
            let model = model.replace('\'', "'\"'\"'");
            format!("session-model --model='{model}'")
        }
        None => "cli-local".into(),
    };
    let command = format!("shiju workbench start acp '{agent}' --model-source {source} --yes");
    task_prompt(
        i18n,
        "请使用 shiju-cli-workbench 技能处理本条消息中的任务。先用 shiju workbench list 核对当前项目和工作目录。为每项独立任务使用以下命令启动 ACP 会话。使用各自的会话 ID 和请求 ID 投递，先发送互不依赖的任务，再用 wait 和 read 核对并汇总结果。配置或模型来源不可用时，报告具体问题并停止该任务。缺少任务内容时，请先询问。\n\n```sh\n%s\n```",
        &command,
    )
}

fn task_prompt(i18n: I18n, template: &str, command: &str) -> String {
    let prompt = i18n.sprintf(template, &[command.into()]);
    format!("{prompt}\n\n{}\n", i18n.__("任务清单"))
}
