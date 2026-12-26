use super::{EDITOR_PICKER_SCROLL_ID, EDITOR_REFERENCE_SEARCH_ID, ViewData};
use crate::message::{Message, SettingsMessage as S};
use crate::state::{
    CronEditorPicker as Picker, CronEditorPickerAction as Action, CronEditorReference as Reference,
    CronExecutionCatalog, CronJobDraft,
};
use desktop_chat_input::input_panel::{
    attachment::{reference_trigger, selection_menu},
    composer::{Picker as Popover, Toolbar, focusable_trigger},
    panel::session_tool_tab_picker,
    surface_styles::BOTTOM_BAR_ICON_SIZE,
};
use desktop_chat_tools::{
    state::{SessionToolSelectorTab, localized_tool_name},
    tool_selector::{
        AgentChoice, agent_list, matches_query, picker_panel, picker_search, selector_list,
        skill_option, tool_option,
    },
};
use desktop_i18n::I18n;
use desktop_ui_controls::composer_icons::ComposerIcon;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use iced::Element;
use iced::keyboard::{Key, key::Named};
use iced::widget::{Id, button, column, text};

const CATEGORIES: [(Reference, ComposerIcon, &str); 3] = [
    (Reference::Agent, ComposerIcon::Agent, "智能体"),
    (Reference::Tool, ComposerIcon::Tools, "工具"),
    (Reference::Skill, ComposerIcon::Skill, "技能"),
];

pub(super) fn controls<'a>(
    app: &ViewData<'_>,
    draft: &CronJobDraft,
    editing: bool,
) -> Toolbar<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let agent_id = draft.agent_id();
    let agent = app.agents.iter().find(|agent| agent.id == agent_id.as_ref());
    let agent_label = agent.map_or_else(
        || if agent_id == "main" { i18n.__("智能体").to_owned() } else { agent_id.to_string() },
        |agent| i18n.__(&agent.label).to_owned(),
    );
    let backend = agent
        .and_then(|agent| agent.presentation.backend.as_deref())
        .unwrap_or(draft.acp_agent.trim());
    let context =
        CronExecutionCatalog::model_context(app.cron_settings.execution_catalog.as_ref(), backend);
    let model_control = draft
        .model_picker(context)
        .view(context, i18n, crate::state::model_picker_id(editing))
        .map(move |event| action(editing, Action::Model(event)));

    let close = action(editing, Action::Close);
    let menu = |reference| reference_panel(i18n, app, draft, &agent_id, reference, editing);
    let toggle = |open, picker| {
        if open { close.clone() } else { action(editing, Action::Open(picker)) }
    };
    let categories = match draft.editor_picker {
        Some(Picker::References(reference)) => Some(reference),
        _ => None,
    };
    let add_open = categories.is_some();
    let add_action = toggle(add_open, Picker::References(None));
    let add_id = Id::from("cron-editor-add-reference");
    let add = focusable_trigger(
        reference_trigger(i18n, add_open, add_action.clone()),
        add_id,
        add_action,
    );
    let add = Popover::new(
        categories.map(|selected| {
            selection_menu(
                i18n,
                CATEGORIES,
                selected,
                |reference| action(editing, Action::Open(Picker::References(Some(reference)))),
                menu,
                None,
            )
        }),
        close.clone(),
    )
    .on_key_press(move |key| {
        let current = categories?;
        let reference = match key {
            Key::Named(Named::Enter | Named::ArrowRight) if current.is_none() => {
                Some(Reference::Agent)
            }
            Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                let forward = matches!(key, Key::Named(Named::ArrowDown));
                let next = current
                    .and_then(|kind| CATEGORIES.iter().position(|entry| entry.0 == kind))
                    .map_or_else(
                        || if forward { 0 } else { CATEGORIES.len() - 1 },
                        |index| {
                            (index + if forward { 1 } else { CATEGORIES.len() - 1 })
                                % CATEGORIES.len()
                        },
                    );
                Some(CATEGORIES[next].0)
            }
            Key::Named(Named::ArrowLeft) if current.is_some() => None,
            _ => return None,
        };
        Some(action(editing, Action::Open(Picker::References(reference))))
    })
    .view(add);

    let agent_open = draft.editor_picker == Some(Picker::Agent);
    let agent_icon = agent.map(|agent| agent.presentation.icon(&agent_id)).or_else(|| {
        (!backend.is_empty())
            .then(|| desktop_ui_controls::icons::acp_agent_icon(backend, BOTTOM_BAR_ICON_SIZE))
    });
    let agent_control = session_tool_tab_picker(
        i18n,
        SessionToolSelectorTab::Agent,
        agent_open,
        agent_label,
        agent_icon,
        None,
        toggle(agent_open, Picker::Agent),
        Popover::new(agent_open.then(|| menu(Reference::Agent)), close.clone()),
        Some(Id::from("cron-editor-agent")),
    );
    let reference_control = |tab, picker, reference, id| {
        let open = draft.editor_picker == Some(picker);
        session_tool_tab_picker(
            i18n,
            tab,
            open,
            String::new(),
            None,
            None,
            toggle(open, picker),
            Popover::new(open.then(|| menu(reference)), close.clone()),
            Some(Id::from(id)),
        )
    };
    let tools = reference_control(
        SessionToolSelectorTab::Tools,
        Picker::Tools,
        Reference::Tool,
        "cron-editor-tools",
    );
    let skills = reference_control(
        SessionToolSelectorTab::Skills,
        Picker::Skills,
        Reference::Skill,
        "cron-editor-skills",
    );
    Toolbar::desktop(Some(add), [agent_control, tools, skills], [model_control])
}

fn action(editing: bool, action: Action) -> Message {
    Message::Settings(S::CronEditorPickerChanged { editing, action })
}

fn reference_panel<'a>(
    i18n: I18n,
    app: &ViewData<'_>,
    draft: &CronJobDraft,
    selected_agent: &str,
    reference: Reference,
    editing: bool,
) -> Element<'a, Message> {
    let query = draft.editor_picker_query.trim().to_lowercase();
    let placeholder = match reference {
        Reference::Agent => "搜索智能体",
        Reference::Tool => "搜索工具",
        Reference::Skill => "搜索技能",
    };
    let search = picker_search(
        i18n.__(placeholder),
        &draft.editor_picker_query,
        Some(Id::from(EDITOR_REFERENCE_SEARCH_ID)),
        move |query| action(editing, Action::Search(query)),
    );
    let scroll = Some(Id::from(EDITOR_PICKER_SCROLL_ID));
    let list = match reference {
        Reference::Agent => {
            let choices = app.agents.iter().filter_map(|agent| {
                if (cfg!(target_arch = "wasm32") || !desktop_ui_controls::shiju_cloud_enabled()) && agent.requires_employee_target {
                    return None;
                }
                let label = i18n.__(&agent.label).to_owned();
                if !matches_query(&query, &[&agent.id, &label, &agent.presentation.subtitle]) {
                    return None;
                }
                let mut presentation = agent.presentation.clone();
                let on_pick = if agent.requires_employee_target {
                    presentation.subtitle = i18n
                        .__(if editing {
                            "可在员工排程中编辑已保存的数字员工任务。"
                        } else {
                            "选择共享员工和流程，创建数字员工排程。"
                        })
                        .to_owned();
                    (!editing).then_some(Message::Settings(S::CronOpenEmployeeSchedule))
                } else {
                    (agent.installed != Some(false)).then(|| {
                        action(
                            editing,
                            Action::AgentSelected {
                                id: agent.id.clone(),
                                backend: presentation.backend.clone(),
                            },
                        )
                    })
                };
                Some(AgentChoice {
                    key: agent.id.clone(),
                    label,
                    presentation,
                    selected: agent.id == selected_agent && !agent.requires_employee_target,
                    on_pick,
                })
            });
            agent_list(i18n, &query, choices, true, scroll, false)
        }
        Reference::Tool => {
            selector_list(tool_list(i18n, app, draft, &query, editing), true, scroll)
        }
        Reference::Skill => {
            selector_list(skill_list(i18n, app, draft, &query, editing), true, scroll)
        }
    };
    picker_panel(Some(search), list)
}

fn skill_list<'a>(
    i18n: I18n,
    app: &ViewData<'_>,
    draft: &CronJobDraft,
    query: &str,
    editing: bool,
) -> iced::widget::Column<'a, Message> {
    let available = app
        .skills
        .iter()
        .map(|skill| (skill.id.as_str(), skill.label.as_str(), skill.description.as_str()));
    let saved = draft
        .skills
        .iter()
        .filter(|id| !app.skills.iter().any(|skill| &skill.id == *id))
        .map(|id| (id.as_str(), id.as_str(), ""));
    let mut list = column![].spacing(4);
    let mut any = false;
    for (id, label, description) in available.chain(saved) {
        if !matches_query(query, &[id, label, description]) {
            continue;
        }
        any = true;
        list = list.push(skill_option(
            ComposerIcon::Skill,
            label.to_owned(),
            if description.trim().is_empty() { id } else { description }.to_owned(),
            draft.skills.iter().any(|saved| saved == id),
            false,
            Message::Settings(S::CronEditorSkillToggled { editing, id: id.to_owned() }),
        ));
    }
    let empty = if app.cron_settings.skill_catalog_request.is_some() {
        Some(i18n.__("正在刷新技能目录 ..."))
    } else if app.cron_settings.skill_catalog_failed {
        Some(i18n.__("技能目录加载失败"))
    } else if !any {
        Some(if query.is_empty() {
            i18n.__("没有可添加的技能")
        } else {
            i18n.__("没有匹配的技能。")
        })
    } else {
        None
    };
    if let Some(empty) = empty {
        list = list.push(text(empty).size(13).style(settings_muted_text_style));
    }
    list
}

fn tool_list<'a>(
    i18n: I18n,
    app: &ViewData<'_>,
    draft: &CronJobDraft,
    query: &str,
    editing: bool,
) -> iced::widget::Column<'a, Message> {
    let directory = app.cron_settings.execution_catalog.as_ref();
    let available = directory
        .and_then(|result| result.as_ref().ok())
        .and_then(|catalog| catalog.tools.as_deref());
    let selected = draft.tool_ids.as_deref().unwrap_or_default();
    let tools = available.unwrap_or_default();
    let mut list = column![].spacing(4);
    if draft.tool_ids.is_some() {
        list = list.push(
            button(text(i18n.__("使用智能体默认工具")).size(12))
                .padding([6, 10])
                .style(|theme, status| {
                    let mut style = rounded_action_btn_style(theme, status);
                    style.border = style.border.rounded(8);
                    style
                })
                .on_press(action(editing, Action::ResetTools)),
        );
    }
    let mut matched = false;
    for id in tools.iter().chain(selected.iter().filter(|id| !tools.contains(id))) {
        let label = localized_tool_name(i18n, id);
        if matches_query(query, &[id, &label]) {
            matched = true;
            list = list.push(tool_option(
                label,
                selected.contains(id),
                false,
                action(editing, Action::ToggleTool(id.clone())),
            ));
        }
    }
    if !matched {
        let status = match (directory, available) {
            (None, _) => "加载中…",
            (_, None) => "不可用",
            _ => "没有匹配的工具。",
        };
        list = list.push(text(i18n.__(status)).size(13).style(settings_muted_text_style));
    }
    list
}
