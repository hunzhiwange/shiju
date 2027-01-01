use super::{CommentDraft, CommentTarget, I18n, Message, comment_execution, event, muted};
use crate::app::App;
use crate::app::views::task_board::{agent_choices, configure_composer_agent};
use desktop_chat_input::input_panel::{
    agent_models::Agents,
    attachment::{menu_row, reference_trigger, selection_menu},
    composer::{Picker, focusable_trigger},
    execution_model_picker::Action as ModelAction,
    panel::{
        AgentPickerAction, selected_context_card, selected_context_summary, session_tool_tab_picker,
    },
    reasoning_selector::localized_reasoning_effort_label,
};
use desktop_chat_tools::{
    state::{SessionToolSelectorTab, localized_tool_name, tool_group},
    tool_selector::{picker_panel, picker_search, selector_list, skill_option, tool_option},
};
use desktop_task_board::creation::AiAgent;
use desktop_task_board::detail::reply::{
    Action, ReferenceKind, ReferencePicker, ReplyDraft, picker_id,
};
use desktop_task_board::detail::{CommentDelivery, Event};
use desktop_ui_controls::composer_icons::ComposerIcon;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_muted_text_style,
};
use iced::Element;
use iced::keyboard::{Key, key::Named};
use iced::widget::{Id, button, column, text};
use vw_api_agent_scheduler::TASK_REPLY_PROFILE_PREFIX;

pub(super) fn summary(i18n: I18n, draft: &CommentDraft) -> Option<Element<'static, Message>> {
    if draft.delivery == CommentDelivery::CommentOnly {
        return None;
    }
    let reply = &draft.reply;
    let options = reply.options();
    let mut labels = Vec::new();
    if options.acp_model_source
        == Some(vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
    {
        let (model, level) = reply.model.native_summary(i18n);
        labels.push(model);
        labels.extend(level);
    } else if let Some(model) = &options.model {
        labels.push(model.clone());
    } else if let Some(source) = options.acp_model_source {
        use vw_api_acp_model::acp_model_source::AcpModelSource;
        let label = match source {
            AcpModelSource::SessionModel => "客户端模型",
            AcpModelSource::CliLocal => "智能体原生模型",
        };
        labels.push(i18n.__(label).to_owned());
    }
    if let Some(effort) = options.reasoning_effort {
        labels.push(localized_reasoning_effort_label(i18n, Some(effort)).to_owned());
    }
    (!labels.is_empty())
        .then(|| muted(labels.join(" · ")).wrapping(text::Wrapping::WordOrGlyph).into())
}

pub(super) fn context_card(
    i18n: I18n,
    target: &CommentTarget,
    draft: &CommentDraft,
    agent: Option<&str>,
    chrome: &desktop_theme::ChromeStyleOverrides,
) -> Option<Element<'static, Message>> {
    if draft.delivery == CommentDelivery::CommentOnly {
        return None;
    }
    let reply = &draft.reply;
    let kind = [ReferenceKind::Skill, ReferenceKind::Tool, ReferenceKind::Mcp]
        .into_iter()
        .find(|kind| kind.ids(&reply.resources).is_some())?;
    let names = |kind: ReferenceKind| {
        kind.ids(&reply.resources).unwrap_or_default().iter().map(move |id| {
            if kind == ReferenceKind::Tool {
                localized_tool_name(i18n, id)
            } else {
                reply
                    .directory
                    .as_ref()
                    .and_then(|directory| {
                        directory.references.iter().find(|item| item.kind == kind && &item.id == id)
                    })
                    .map_or_else(|| id.clone(), |item| item.label.clone())
            }
        })
    };
    let tools = names(ReferenceKind::Tool).chain(names(ReferenceKind::Mcp)).collect::<Vec<_>>();
    let skills = names(ReferenceKind::Skill).collect::<Vec<_>>();
    let mut summary =
        selected_context_summary(i18n, &tools, &skills, &[]).into_iter().collect::<Vec<_>>();
    for kind in ReferenceKind::ALL {
        if kind.ids(&reply.resources).is_some_and(<[_]>::is_empty) {
            summary.push(format!("{} · {}", i18n.__(kind.label()), i18n.__("无")));
        }
    }
    let action = |action| event(Event::ReplyOptions(target.clone(), action));
    let adjust = if reply.can_pick_references(agent) {
        action(Action::OpenReferencePicker(kind))
    } else if reply.request.is_some() {
        Message::None
    } else {
        action(Action::Load)
    };
    Some(selected_context_card(
        i18n,
        summary.join("\n"),
        chrome,
        adjust,
        action(Action::ClearReferences),
    ))
}

#[derive(Default)]
pub(super) struct Controls<'a> {
    pub add: Option<Element<'a, Message>>,
    pub tools: Vec<Element<'a, Message>>,
    pub skills: Option<Element<'a, Message>>,
    pub model: Option<Element<'a, Message>>,
    pub context: Vec<Element<'a, Message>>,
}

pub(super) fn controls<'a>(
    app: &App,
    i18n: I18n,
    target: &CommentTarget,
    draft: &'a CommentDraft,
    agent: Option<&str>,
    pending: bool,
    attachment: Option<Message>,
) -> Controls<'a> {
    let comment_only = app.task_board.detail.is_comment_only(draft);
    let reply = &draft.reply;
    let id = picker_id(target);
    let state = &app.task_board.detail;
    let live = reply.session_id.is_some();
    let editable = state.session_editable(draft);
    let resume = agent.and_then(|agent| {
        let execution = reply.directory.as_ref()?.execution.as_ref()?;
        state.resumable_turn(target, agent, execution.acp_backend.as_deref()?)
    });
    let target = target.clone();
    let action = move |action| event(Event::ReplyOptions(target.clone(), action));
    let mut controls = Controls::default();
    let loading = reply.request.is_some();
    if live && !comment_only {
        controls.context.push(
            control(
                i18n.__("新建会话"),
                (!pending && !loading && !reply.model.native_pending())
                    .then(|| action(Action::NewSession)),
            )
            .into(),
        );
    }
    if loading && reply.model.open && !comment_only {
        let label = agent.map_or_else(
            || i18n.__("任务默认智能体").to_owned(),
            |agent| comment_execution::agent_label(i18n, agent),
        );
        controls.model =
            Some(Agents::loading(i18n, &id, label, action(Action::Model(ModelAction::Close))));
    } else if let Some(directory) = reply.directory.as_ref().filter(|_| !comment_only) {
        let default =
            AiAgent { id: String::new(), label: i18n.__("任务默认智能体").to_owned() };
        let current = reply
            .agent
            .as_deref()
            .and_then(|id| id.strip_prefix(TASK_REPLY_PROFILE_PREFIX))
            .filter(|id| directory.agents.iter().any(|agent| agent.id == *id))
            .unwrap_or_default();
        let agents = std::iter::once(default).chain(directory.agents.iter().cloned());
        let choices = agent_choices(app, i18n, agents, current, |id| {
            action(Action::PickAgent((!id.is_empty()).then_some(id)))
        });
        let picker = action.clone();
        let model_available = reply.loaded_agent.as_deref() == agent && !pending && !loading;
        if let Some(execution) = directory.execution.as_ref().filter(|_| model_available) {
            let agents = Agents::new(choices)
                .locked(live)
                .search(&reply.agent_picker.query, move |query| {
                    picker(Action::AgentPicker(AgentPickerAction::Search(query)))
                })
                .configure(configure_composer_agent(action(Action::Model(ModelAction::Close))));
            let model = action.clone();
            let emit = move |value| model(Action::Model(value));
            controls.model = Some(if live {
                reply.model.session_view(i18n, &id, editable, agents, emit)
            } else {
                if let Some(turn) = resume.filter(|_| reply.supports_native()) {
                    controls.context.push(
                        control(
                            i18n.__("恢复会话"),
                            (editable && !reply.model.native_pending())
                                .then(|| action(Action::Resume(turn.session_id.clone()))),
                        )
                        .into(),
                    );
                }
                reply.model.view_with_agents(
                    execution.model_context(),
                    i18n,
                    &id,
                    Some(agents),
                    emit,
                )
            });
            if !live
                && execution.acp_backend.is_some()
                && (reply.model.model.is_some() || reply.model.reasoning_effort.is_some())
            {
                controls.context.push(
                    control(i18n.__("使用智能体默认设置"), Some(action(Action::InheritModel)))
                        .into(),
                );
            }
        } else {
            // A default task without an executor needs an agent before a catalog exists.
            controls.model = Some(reply.agent_picker.view(
                i18n,
                &id,
                choices,
                !pending && !loading && !live,
                move |event| picker(Action::AgentPicker(event)),
                configure_composer_agent(action(Action::AgentPicker(AgentPickerAction::Close))),
            ));
            if let Some(agent) = agent.filter(|_| model_available) {
                controls.context.push(muted(comment_execution::agent_label(i18n, agent)).into());
            }
        }
    }
    if !pending && !comment_only && reply.can_pick_references(agent) {
        controls.add = Some(references(i18n, reply, &id, action.clone(), attachment));
        controls.tools.push(direct_reference(
            i18n,
            reply,
            &id,
            ReferenceKind::Tool,
            SessionToolSelectorTab::Tools,
            action.clone(),
        ));
        controls.skills = Some(direct_reference(
            i18n,
            reply,
            &id,
            ReferenceKind::Skill,
            SessionToolSelectorTab::Skills,
            action.clone(),
        ));
    }
    if loading {
        controls.context.push(muted(i18n.__("加载中…")).into());
    } else if reply.directory.is_none()
        || reply.loaded_agent.as_deref() != agent
        || (!comment_only
            && reply.directory.as_ref().is_some_and(|directory| {
                !directory.unavailable.is_empty()
                    || directory.execution.as_ref().is_some_and(|agent| {
                        (agent.models.is_none() && !reply.supports_native())
                            || agent.acp_backend.is_some() && agent.acp_sources.is_none()
                    })
            }))
    {
        if reply.error.is_some() {
            controls.context.push(muted(i18n.__("无法加载回复选项。")).into());
        }
        controls.context.push(
            control(
                i18n.__(if reply.directory.is_none() && reply.error.is_none() {
                    "加载回复选项"
                } else {
                    "重试"
                }),
                (!pending).then(|| action(Action::Load)),
            )
            .into(),
        );
    }
    controls
}

fn references<'a>(
    i18n: I18n,
    draft: &ReplyDraft,
    id: &str,
    action: impl Fn(Action) -> Message + Clone + 'a,
    attachment: Option<Message>,
) -> Element<'a, Message> {
    let categories = match draft.reference_picker {
        Some(ReferencePicker::Categories(category)) => Some(category),
        _ => None,
    };
    let open = categories.is_some();
    let toggle = action(if open { Action::CloseReferences } else { Action::OpenReferences });
    let trigger = focusable_trigger(
        reference_trigger(i18n, open, toggle.clone()),
        Id::from(format!("{id}-add-reference")),
        toggle,
    );
    let popup = categories.map(|category| {
        let entries = [
            (ReferenceKind::Tool, ComposerIcon::Tools, "工具"),
            (ReferenceKind::Skill, ComposerIcon::Skill, "技能"),
            (ReferenceKind::Mcp, ComposerIcon::Connector, "MCP 工具"),
        ];
        let file: Option<Element<'a, Message>> = attachment.map(|attachment| {
            menu_row(
                i18n,
                ComposerIcon::Attachment,
                "添加文件",
                false,
                false,
                Message::Batch(vec![action(Action::CloseReferences), attachment]),
            )
            .into()
        });
        let agent = menu_row(
            i18n,
            ComposerIcon::Agent,
            "智能体",
            false,
            false,
            action(Action::AgentPicker(AgentPickerAction::Open)),
        );
        selection_menu(
            i18n,
            entries,
            category,
            |kind| action(Action::ReferenceKind(kind)),
            |kind| reference_list(i18n, draft, id, kind).map(action.clone()),
            Some(column![agent, file].spacing(3).into()),
        )
    });
    reference_popup(draft, popup, action).view(trigger)
}

fn direct_reference<'a>(
    i18n: I18n,
    draft: &ReplyDraft,
    id: &str,
    kind: ReferenceKind,
    tab: SessionToolSelectorTab,
    action: impl Fn(Action) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let open = draft.reference_picker == Some(ReferencePicker::Direct(kind));
    let toggle =
        action(if open { Action::CloseReferences } else { Action::OpenReferencePicker(kind) });
    let popup = open.then(|| reference_list(i18n, draft, id, kind).map(action.clone()));
    session_tool_tab_picker(
        i18n,
        tab,
        open,
        String::new(),
        None,
        None,
        toggle,
        reference_popup(draft, popup, action),
        Some(Id::from(format!("{id}-{tab:?}"))),
    )
}

fn reference_popup<'a>(
    draft: &ReplyDraft,
    popup: Option<Element<'a, Message>>,
    action: impl Fn(Action) -> Message + 'a,
) -> Picker<'a, Message> {
    let active = draft.reference_picker;
    let selected = draft.selected;
    Picker::new(popup, action(Action::CloseReferences)).on_key_press(move |key| {
        let event = match key {
            Key::Named(Named::ArrowDown) => Action::Navigate(true),
            Key::Named(Named::ArrowUp) => Action::Navigate(false),
            Key::Named(Named::Enter | Named::ArrowRight)
                if active == Some(ReferencePicker::Categories(None)) =>
            {
                Action::ReferenceKind(*ReferenceKind::ALL.get(selected)?)
            }
            Key::Named(Named::ArrowLeft)
                if matches!(active, Some(ReferencePicker::Categories(Some(_)))) =>
            {
                Action::CloseReferenceKind
            }
            Key::Named(Named::Enter) => Action::SelectCurrent,
            _ => return None,
        };
        Some(action(event))
    })
}

fn reference_list(
    i18n: I18n,
    draft: &ReplyDraft,
    id: &str,
    kind: ReferenceKind,
) -> Element<'static, Action> {
    let search = picker_search(
        i18n.__(match kind {
            ReferenceKind::Tool => "搜索工具",
            ReferenceKind::Skill => "搜索技能",
            ReferenceKind::Mcp => "搜索当前列表",
        }),
        &draft.query,
        Some(Id::from(format!("{id}-reference-search"))),
        Action::Search,
    );
    let visible = draft.visible_references(i18n, kind);
    let mut results = column![].spacing(2);
    let mut previous_group = None;
    for (index, (item, label)) in visible.iter().enumerate() {
        if kind == ReferenceKind::Tool {
            let group = tool_group(&item.id);
            if previous_group != Some(group) {
                results = results
                    .push(text(i18n.__(group.label())).size(12).style(settings_muted_text_style));
                previous_group = Some(group);
            }
        }
        let checked = item.kind.ids(&draft.resources).is_some_and(|ids| ids.contains(&item.id));
        let highlighted = index == draft.selected;
        let action = Action::ToggleReference(item.id.clone());
        let control = match item.kind {
            ReferenceKind::Skill => {
                let subtitle = if item.description.trim().is_empty() {
                    item.id.clone()
                } else {
                    item.description.clone()
                };
                skill_option(
                    ComposerIcon::Skill,
                    label.clone(),
                    subtitle,
                    checked,
                    highlighted,
                    action,
                )
            }
            ReferenceKind::Tool | ReferenceKind::Mcp => {
                tool_option(label.clone(), checked, highlighted, action)
            }
        };
        results = results.push(control);
    }
    let mut panel = column![search].spacing(8);
    if draft.directory.as_ref().is_some_and(|directory| directory.unavailable.contains(&kind)) {
        panel = panel.push(text(i18n.__("无法加载回复选项。")).size(12));
    } else if visible.is_empty() {
        panel = panel.push(text(i18n.__("没有可选引用")).size(12));
    } else {
        panel = panel.push(selector_list(
            results,
            true,
            Some(Id::from(format!("{id}-reference-results"))),
        ));
    }
    panel = panel.push(control(
        i18n.__("使用智能体默认设置"),
        kind.ids(&draft.resources).map(|_| Action::InheritReferences),
    ));
    picker_panel(None, panel.into())
}

fn control<Message: Clone + 'static>(
    label: &'static str,
    action: Option<Message>,
) -> iced::widget::Button<'static, Message> {
    button(text(label).size(12).wrapping(text::Wrapping::WordOrGlyph))
        .padding([6, 8])
        .style(|theme, status| {
            let mut style = rounded_action_btn_style(theme, status);
            style.border = style.border.rounded(6);
            style
        })
        .on_press_maybe(action)
}
