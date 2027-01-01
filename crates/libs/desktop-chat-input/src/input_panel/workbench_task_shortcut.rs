use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::popovers::{
    MentionModelEvent as Action, MentionTarget, WorkbenchNativeEvent as Event, WorkbenchTaskAgent,
    WorkbenchTaskAgentCatalog as Catalog, WorkbenchTaskMode as Mode,
    WorkbenchTaskSchedulerPage as Page,
};
use desktop_settings_providers::state::{ModelSettingsState, ModelSummary, ProviderModelsSummary};
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_muted_text_style,
    settings_text_input_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Id, column, container, scrollable, text, text_input};
use iced::{Element, Length};
use vw_api_acp_model::acp_model_source::AcpModelSource;

use super::execution_model_picker::focusable_trigger;
use super::media_shortcuts::{shortcut_item, submenu_header};
use super::model_popover::model_matches_query;
use super::quick_message::Message;
use super::suggestions::{MentionPage, MentionPicker};

pub const FIRST_MODE_ID: &str = "mention-first-mode";
pub const FIXED_MODEL_ID: &str = "mention-fixed-model";
pub const CONFIRM_ID: &str = "mention-confirm";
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
            let controls =
                picker.native_controls(i18n, SEARCH_ID, true).map(|action| match action {
                    Action::Native(change) => Message::WorkbenchTaskNative(Event::Change(change)),
                    _ => Message::WorkbenchTaskSchedulerPageChanged(None),
                });
            let ready = agent
                .native_scope
                .as_ref()
                .is_some_and(|scope| state.can_confirm_draft(&scope.backend));
            column![
                submenu_header(&agent.label, Some(open_agents(Mode::NATIVE_ACP))),
                text_input(i18n.__("搜索模型…"), query)
                    .id(Id::new(SEARCH_ID))
                    .on_input(|query| Message::WorkbenchTaskNative(Event::Search(query)))
                    .padding(SETTINGS_CONTROL_PADDING)
                    .size(SETTINGS_CONTROL_TEXT_SIZE)
                    .style(settings_text_input_style),
                container(scrollable(controls).id(Id::new(RESULTS_ID)).direction(
                    Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7),)
                ))
                .max_height(224),
                confirm(
                    i18n,
                    ready.then(|| level
                        .map_or_else(|| model.clone(), |level| format!("{model} · {level}"))),
                    Message::WorkbenchTaskNative(Event::Confirm),
                ),
            ]
            .spacing(5)
            .width(Length::Fill)
            .into()
        }
        Page::Modes => modes(i18n),
        Page::Agents { mode, catalog } => agents(i18n, *mode, catalog),
        Page::Managed(agent) => managed(i18n, agent),
        Page::Models { agent, query } => {
            let back =
                Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Managed(agent.clone())));
            let header = submenu_header(i18n.__("指定模型"), Some(back));
            model_picker(i18n, scheduler.models, agent, query, header, None)
        }
    }
}

fn mode_item<M: Clone + 'static>(i18n: I18n, mode: Mode, action: M) -> Element<'static, M> {
    let (label, detail, icon) = match mode {
        Mode::Acp(AcpModelSource::SessionModel) => ("ACP", "客户端模型", Icon::Code),
        Mode::Acp(AcpModelSource::CliLocal) => ("ACP", "智能体原生模型", Icon::Code),
        Mode::Tui => ("TUI", "智能体原生模型", Icon::Terminal),
    };
    shortcut_item(label, Some(i18n.__(detail).into()), icon, Some(action))
}

fn confirm<M: Clone + 'static>(
    i18n: I18n,
    summary: Option<String>,
    action: M,
) -> Element<'static, M> {
    let enabled = summary.is_some();
    let item =
        shortcut_item(i18n.__("确认"), summary, Icon::Check, enabled.then(|| action.clone()));
    if enabled { focusable_trigger(item, Id::new(CONFIRM_ID), action) } else { item }
}

/// Keep all @ actions local to the mention until the user confirms.
pub fn mention_models<'a>(
    i18n: I18n,
    picker: &'a MentionPicker,
    models: &'a ModelSettingsState,
    current: Option<String>,
) -> Element<'a, Action> {
    let map = |message| match message {
        Message::WorkbenchTaskSchedulerPageChanged(Some(Page::Models { query, .. })) => {
            Action::Search(query)
        }
        Message::WorkbenchTaskModelSelected(model) => Action::Client(model),
        Message::WorkbenchTaskNative(event) => Action::Native(event),
        _ => Action::Back,
    };
    let body: Element<'_, Action> = match &picker.page {
        MentionPage::Modes => {
            let mut rows = column![submenu_header(picker.targets[0].label(), Some(Action::Back))]
                .spacing(5)
                .width(Length::Fill);
            for (index, target) in picker.targets.iter().enumerate() {
                let action = Action::Mode(index);
                let item = match target {
                    MentionTarget::Workbench(c) => mode_item(i18n, c.mode(), action.clone()),
                    MentionTarget::Project(agent) => shortcut_item(
                        if agent.runtime == "acp" { "ACP" } else { i18n.__("原生") },
                        Some(i18n.__("智能体配置").into()),
                        Icon::Code,
                        Some(action.clone()),
                    ),
                };
                let id = if index == 0 {
                    Id::new(FIRST_MODE_ID)
                } else {
                    Id::from(format!("mention-mode-{index}"))
                };
                rows = rows.push(focusable_trigger(item, id, action));
            }
            rows.into()
        }
        MentionPage::Fixed { index, selected } => {
            let target = &picker.targets[*index];
            let (label, model) = match target {
                MentionTarget::Project(agent) => (
                    i18n.__("智能体配置"),
                    agent.effective_model.clone().unwrap_or_else(|| i18n.__("继承").into()),
                ),
                MentionTarget::Workbench(_) => {
                    (i18n.__("智能体原生模型"), i18n.__("默认模型").into())
                }
            };
            let item = shortcut_item(
                label,
                Some(model.clone()),
                if *selected { Icon::Check } else { Icon::Code },
                Some(Action::FixedModel),
            );
            column![
                submenu_header(target.label(), Some(Action::Back)),
                focusable_trigger(item, Id::new(FIXED_MODEL_ID), Action::FixedModel),
                confirm(i18n, selected.then_some(model), Action::Confirm),
            ]
            .spacing(5)
            .width(Length::Fill)
            .into()
        }
        MentionPage::Models { picker: Page::Models { agent, query }, selected, .. } => {
            let back = Message::WorkbenchTaskSchedulerPageChanged(None);
            let mut header = column![submenu_header(&agent.label, Some(back))].spacing(5);
            if let Some(model) = current {
                let action = Message::WorkbenchTaskModelSelected(None);
                let item = shortcut_item(
                    i18n.__("使用当前模型"),
                    Some(model.clone()),
                    if selected.as_ref() == Some(&model) { Icon::Check } else { Icon::Code },
                    Some(action.clone()),
                );
                header =
                    header.push(focusable_trigger(item, Id::new("mention-current-model"), action));
            }
            column![
                model_picker(i18n, models, agent, query, header.into(), selected.as_deref())
                    .map(map),
                confirm(i18n, selected.clone(), Action::Confirm),
            ]
            .spacing(5)
            .width(Length::Fill)
            .into()
        }
        MentionPage::Models { picker: page, .. } => view(i18n, Scheduler { page, models }).map(map),
    };
    super::execution_model_picker::picker_scope(
        container(body).width(360).padding(10).style(super::styles::popover_style).into(),
    )
}

#[cfg(test)]
#[path = "workbench_task_shortcut_tests.rs"]
mod tests;

fn modes(i18n: I18n) -> Element<'static, Message> {
    let header = submenu_header(
        i18n.__("工作台任务调度"),
        Some(Message::WorkbenchTaskSchedulerPageChanged(None)),
    );
    column![header]
        .extend(Mode::ALL.into_iter().map(|mode| mode_item(i18n, mode, open_agents(mode))))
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

pub fn selectable_models(
    settings: &ModelSettingsState,
) -> impl Iterator<Item = (&ProviderModelsSummary, &ModelSummary)> {
    settings
        .providers
        .iter()
        .filter(|provider| {
            provider.id != "acp"
                && desktop_settings_providers::provider_state::provider_visible(&provider.id)
        })
        .flat_map(|provider| {
            provider
                .models
                .iter()
                .filter(|model| model.enabled && model.toolcall)
                .map(move |model| (provider, model))
        })
}

fn model_picker<'a>(
    i18n: I18n,
    settings: &'a ModelSettingsState,
    agent: &WorkbenchTaskAgent,
    query: &str,
    header: Element<'a, Message>,
    selected: Option<&str>,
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
    let mut first = None;
    for (provider, model) in selectable_models(settings) {
        let reference = format!("{}/{}", provider.id, model.id);
        if model_matches_query(&query, &provider.id, &provider.name, &model.id, &model.name)
            || reference.to_ascii_lowercase().contains(&query)
        {
            let icon = if selected == Some(reference.as_str()) { Icon::Check } else { Icon::Code };
            let select = Message::WorkbenchTaskModelSelected(Some(reference));
            if first.is_none() && !query.is_empty() {
                first = Some(select.clone());
            }
            let item = shortcut_item(
                &model.name,
                Some(format!("{} · {}", provider.name, model.id)),
                icon,
                Some(select.clone()),
            );
            let id = Id::from(format!("{RESULTS_ID}:{}/{}", provider.id, model.id));
            rows.push(focusable_trigger(item, id, select));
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
    column![header, search.on_submit_maybe(first), results,].spacing(5).width(Length::Fill).into()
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
        "先用 shiju workbench list 核对当前项目和工作目录。为每项独立任务使用以下命令启动 ACP 会话。使用各自的会话 ID 和请求 ID 投递，先发送互不依赖的任务，再用 wait 和 read 核对并汇总结果。配置或模型来源不可用时，报告具体问题并停止该任务。缺少任务内容时，请先询问。\n\n```sh\n%s\n```",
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
