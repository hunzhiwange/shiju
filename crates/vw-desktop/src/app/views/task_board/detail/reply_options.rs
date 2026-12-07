use super::{CommentDraft, CommentTarget, I18n, Message, comment_execution, event, muted};
use desktop_chat_input::input_panel::reasoning_selector::localized_reasoning_effort_label;
use desktop_chat_tools::tool_selector::context_list_button_style;
use desktop_task_board::creation::AiAgent;
use desktop_task_board::detail::Event;
use desktop_task_board::detail::reply::{Action, ReferenceKind, ReplyDraft, picker_id};
use desktop_ui_controls::overlays::BelowOverlay;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_panel_style, settings_select, settings_text_input,
};
use iced::keyboard::{Key, key::Named};
use iced::widget::{Id, button, column, container, row, scrollable, text};
use iced::{Element, Length, Padding};
use vw_api_agent_scheduler::TASK_REPLY_PROFILE_PREFIX;

pub(super) fn summary(i18n: I18n, draft: &CommentDraft) -> Option<Element<'static, Message>> {
    use desktop_task_board::detail::CommentDelivery;
    if draft.delivery == CommentDelivery::CommentOnly {
        return None;
    }
    let reply = &draft.reply;
    let options = reply.options();
    let mut labels = Vec::new();
    if let Some(model) = &options.model {
        labels.push(model.clone());
    } else if options.acp_model_source.is_some() {
        labels.push(i18n.__("智能体原生模型").to_owned());
    }
    if let Some(effort) = options.reasoning_effort {
        labels.push(localized_reasoning_effort_label(i18n, Some(effort)).to_owned());
    }
    for kind in ReferenceKind::ALL {
        if let Some(ids) = kind.ids(&options) {
            let list = if ids.is_empty() { i18n.__("无").to_owned() } else { ids.join(", ") };
            labels.push(format!("{} · {list}", i18n.__(kind.label())));
        }
    }
    (!labels.is_empty())
        .then(|| muted(labels.join(" · ")).wrapping(text::Wrapping::WordOrGlyph).into())
}

pub(super) fn view<'a>(
    i18n: I18n,
    target: &CommentTarget,
    draft: &'a CommentDraft,
    agent: Option<&str>,
    pending: bool,
) -> Element<'a, Message> {
    let reply = &draft.reply;
    let id = picker_id(target);
    let target = target.clone();
    let action = move |action| event(Event::ReplyOptions(target.clone(), action));
    let mut panel = column![].spacing(6).width(Length::Fill);
    let loading = reply.request.is_some();
    if let Some(directory) = &reply.directory {
        let default =
            AiAgent { id: String::new(), label: i18n.__("任务默认智能体").to_owned() };
        let current = reply
            .agent
            .as_deref()
            .and_then(|id| id.strip_prefix(TASK_REPLY_PROFILE_PREFIX))
            .and_then(|id| directory.agents.iter().find(|agent| agent.id == id))
            .cloned()
            .unwrap_or_else(|| default.clone());
        let agents =
            std::iter::once(default).chain(directory.agents.iter().cloned()).collect::<Vec<_>>();
        let pick = action.clone();
        panel = panel.push(
            settings_select(agents, Some(current), move |agent| {
                pick(Action::PickAgent((!agent.id.is_empty()).then_some(agent.id)))
            })
            .width(Length::Fill)
            .disabled(pending || loading),
        );
        if reply.loaded_agent.as_deref() == agent && !pending && !loading {
            if let Some(execution) = &directory.execution {
                panel = panel.push(
                    row![reply.model.view(execution.model_context(), i18n, &id).map({
                        let action = action.clone();
                        move |value| action(Action::Model(value))
                    }),]
                    .extend(
                        (execution.acp_backend.is_none())
                            .then(|| references(i18n, reply, &id).map(action.clone())),
                    )
                    .extend(
                        (execution.acp_backend.is_some()
                            && (reply.model.model.is_some()
                                || reply.model.reasoning_effort.is_some()))
                        .then(|| {
                            control(
                                i18n.__("使用智能体默认设置"),
                                Some(action(Action::InheritModel)),
                            )
                            .into()
                        }),
                    )
                    .spacing(6)
                    .wrap(),
                );
            } else if let Some(agent) = agent {
                panel = panel.push(muted(comment_execution::agent_label(i18n, agent)));
            }
        }
    }
    if loading {
        panel = panel.push(muted(i18n.__("加载中…")));
    } else if reply.directory.is_none()
        || reply.loaded_agent.as_deref() != agent
        || reply.directory.as_ref().is_some_and(|directory| {
            !directory.unavailable.is_empty()
                || directory.execution.as_ref().is_some_and(|agent| {
                    agent.models.is_none()
                        || agent.acp_backend.is_some() && agent.acp_sources.is_none()
                })
        })
    {
        if reply.error.is_some() {
            panel = panel.push(muted(i18n.__("无法加载回复选项。")));
        }
        panel = panel.push(control(
            i18n.__(if reply.directory.is_none() && reply.error.is_none() {
                "加载回复选项"
            } else {
                "重试"
            }),
            (!pending).then(|| action(Action::Load)),
        ));
    }
    panel.into()
}

fn references(i18n: I18n, draft: &ReplyDraft, id: &str) -> Element<'static, Action> {
    let tabs = row(ReferenceKind::ALL.into_iter().map(|kind| {
        let active = draft.kind == kind;
        button(text(i18n.__(kind.label())).size(12))
            .padding([5, 8])
            .style(move |theme, status| context_list_button_style(theme, status, active))
            .on_press(Action::ReferenceKind(kind))
            .into()
    }))
    .spacing(4)
    .wrap();
    let search = settings_text_input(i18n.__("搜索当前列表"), &draft.query)
        .id(Id::from(format!("{id}-reference-search")))
        .on_input(Action::Search);
    let visible = draft.visible_references(i18n);
    let mut results = column![].spacing(2);
    for (index, (item, label)) in visible.iter().enumerate() {
        let checked = item.kind.ids(&draft.resources).is_some_and(|ids| ids.contains(&item.id));
        let highlighted = index == draft.selected;
        results = results.push(
            button(
                row![
                    text(label.clone()).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph),
                    text(if checked { "✓" } else { "" }),
                ]
                .spacing(6),
            )
            .width(Length::Fill)
            .padding([5, 8])
            .style(move |theme, status| {
                context_list_button_style(theme, status, checked || highlighted)
            })
            .on_press(Action::ToggleReference(item.id.clone())),
        );
    }
    let mut panel = column![tabs, search].spacing(6);
    if draft.directory.as_ref().is_some_and(|directory| directory.unavailable.contains(&draft.kind))
    {
        panel = panel.push(text(i18n.__("无法加载回复选项。")).size(12));
    } else if visible.is_empty() {
        panel = panel.push(text(i18n.__("没有可选引用")).size(12));
    } else {
        let results = scrollable(container(results).padding(Padding::ZERO.right(7)))
            .id(Id::from(format!("{id}-reference-results")))
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new().width(4).scroller_width(4),
            ));
        panel = panel.push(container(results).max_height(160));
    }
    panel = panel.push(control(
        i18n.__("使用智能体默认设置"),
        draft.kind.ids(&draft.resources).map(|_| Action::InheritReferences),
    ));
    let popup =
        container(panel).width(Length::Fill).max_width(320).padding(9).style(settings_panel_style);
    BelowOverlay::new(control(i18n.__("添加引用"), Some(Action::OpenReferences)), popup)
        .show(draft.references_open)
        .prefer_above()
        .within_window()
        .gap(6.0)
        .on_close(Action::CloseReferences)
        .dismiss_on_escape()
        .capture_keyboard()
        .on_key_press(|key| match key {
            Key::Named(Named::ArrowDown) => Some(Action::Navigate(true)),
            Key::Named(Named::ArrowUp) => Some(Action::Navigate(false)),
            Key::Named(Named::Enter) => Some(Action::SelectCurrent),
            _ => None,
        })
        .into()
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
