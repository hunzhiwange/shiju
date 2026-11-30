//! Cleanup suggestions and the shared deletion dialog.
use super::Event;
use super::Message;
use crate::messages::{CleanupMessage, ManagedMessage};
use crate::state::WorktreeSettingsState;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::*;
use iced::widget::{Space, button, checkbox, column, row, text};
use iced::{Alignment, Element, Length};
fn event(value: CleanupMessage) -> Message {
    Event::Cleanup(value)
}

pub fn view(i18n: I18n, state: &WorktreeSettingsState) -> Element<'_, Message> {
    let cleanup = &state.cleanup;
    let busy = cleanup.pending.is_some();
    let heading = row![
        text(i18n.__("清理建议")).size(18).width(Length::Fill),
        button(text(i18n.__("刷新")))
            .style(rounded_action_btn_style)
            .padding([8, 14])
            .on_press_maybe((!busy && !cleanup.loading).then(|| event(CleanupMessage::Refresh)))
    ]
    .align_y(Alignment::Center);
    let mut body = column![settings_group_header(heading)].spacing(12);
    if cleanup.loading {
        body = body.push(text(i18n.__("正在加载清理建议…")));
    }
    if let Some(error) = &cleanup.error {
        body = body.push(settings_error_banner(desktop_i18n::settings::message(i18n, error)));
    }
    if let Some((project, item)) = &cleanup.pending {
        body = body.push(text(
            desktop_i18n::__!(i18n, "正在处理：%s / %s", (project).to_string(), (item).to_string())
                .expect("valid settings message"),
        ));
    }
    for (project, tree, result) in &cleanup.outcomes {
        body = body.push(
            text(match result {
                Ok(()) => desktop_i18n::__!(
                    i18n,
                    "%s / %s 已删除，聊天历史已保留。",
                    (project).to_string(),
                    (tree).to_string()
                )
                .expect("valid settings message"),
                Err(error) => desktop_i18n::__!(
                    i18n,
                    "%s / %s 删除失败：%s。请重新预检。",
                    (project).to_string(),
                    (tree).to_string(),
                    (error).to_string()
                )
                .expect("valid settings message"),
            })
            .size(13),
        );
    }
    if let Some(project) = &cleanup.project {
        let id = project.project.id.as_ref().to_owned();
        let mut group = column![text(project.project.name.clone()).size(16)].spacing(10);
        group = group.push(
            text(
                desktop_i18n::__!(
                    i18n,
                    "清理候选 %u 项，受保护 %u 项，尚超出保留数量 %u 项",
                    project.proposal.candidates.len(),
                    project.proposal.protected.len(),
                    project.proposal.remaining_excess
                )
                .expect("valid settings message"),
            )
            .size(13),
        );
        for candidate in &project.proposal.candidates {
            group = group.push(
                row![
                    text(candidate.title.clone()).width(Length::Fill),
                    button(text(i18n.__("选择并预检")))
                        .style(rounded_action_btn_style)
                        .padding([8, 12])
                        .on_press_maybe((!busy && state.managed.preflight_target.is_none()).then(
                            || Event::Managed(ManagedMessage::Preflight {
                                project: id.clone(),
                                worktree: candidate.id.clone()
                            })
                        ))
                ]
                .spacing(10),
            );
        }
        body = body.push(settings_group_card(group));
    }
    body.into()
}
pub fn overlay_with<'a, Host: Clone + 'a>(
    i18n: I18n,
    state: &'a WorktreeSettingsState,
    base: Element<'a, Host>,
    map: fn(Message) -> Host,
) -> Element<'a, Host> {
    let Some((project, worktree)) = &state.managed.preflight_target else {
        return base;
    };
    let busy = state.cleanup.pending.is_some();
    let close = event(CleanupMessage::Cancel);
    let header = settings_modal_header(
        text(i18n.__("确认删除工作树")).size(20),
        settings_close_button(close.clone()),
    );
    let group = state.managed.inventory.as_ref().filter(|g| g.project.id.as_ref() == project);
    let item = group.and_then(|g| g.items.iter().find(|i| i.worktree.id.as_ref() == worktree));
    let mut body = column![
        text(
            desktop_i18n::__!(
                i18n,
                "项目：%s",
                (group.map(|g| g.project.name.as_str()).unwrap_or(project)).to_string()
            )
            .expect("valid settings message")
        ),
        text(
            desktop_i18n::__!(i18n, "工作树：%s", (worktree).to_string())
                .expect("valid settings message")
        ),
        text(i18n.__("删除工作树后会保留聊天历史。")).size(13)
    ]
    .spacing(12);
    if let Some(item) = item {
        body = body.push(text(item.worktree.directory.clone()));
        body = body.push(text(
            desktop_i18n::__!(i18n, "关联聊天：%u", item.sessions.len())
                .expect("valid settings message"),
        ));
        for session in &item.sessions {
            body = body.push(text(session.title.clone()).size(13));
        }
    }
    let mut allowed = false;
    if let Some(preflight) = &state.managed.preflight {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        allowed = preflight.protection_reasons.is_empty()
            && u128::from(preflight.expires_at_ms) > now
            && (!preflight.has_ignored_files || state.cleanup.ignored_acknowledged);
        if preflight.has_changes {
            body = body.push(text(i18n.__("未提交的修改和未跟踪文件将永久删除。")));
        }
        if !preflight.protection_reasons.is_empty() {
            body = body.push(settings_error_banner(i18n.__("工作树当前受保护，禁止删除。")));
        }
        if preflight.has_ignored_files {
            body = body.push(
                checkbox(state.cleanup.ignored_acknowledged)
                    .label(i18n.__("我确认忽略文件将永久删除"))
                    .style(settings_checkbox_style)
                    .on_toggle_maybe(
                        (!busy).then_some(|value| event(CleanupMessage::Ignored(value))),
                    ),
            );
        }
    } else {
        body = body.push(text(i18n.__("正在重新检查删除条件…")));
    }
    if let Some(error) = &state.cleanup.error {
        body = body.push(settings_error_banner(desktop_i18n::settings::message(i18n, error)));
    }
    let footer = row![
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")))
            .style(rounded_action_btn_style)
            .padding([8, 14])
            .on_press_maybe((!busy).then_some(close.clone())),
        button(text(i18n.__("重新预检")))
            .style(rounded_action_btn_style)
            .padding([8, 14])
            .on_press_maybe((!busy && state.managed.preflight.is_some()).then(|| Event::Managed(
                ManagedMessage::Preflight { project: project.clone(), worktree: worktree.clone() }
            ))),
        button(text(if busy { i18n.__("正在删除…") } else { i18n.__("确认删除") }))
            .style(primary_action_btn_style)
            .padding([8, 14])
            .on_press_maybe((allowed && !busy).then(|| event(CleanupMessage::Confirm)))
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    settings_modal_overlay(
        Some(base),
        map(close),
        Element::from(
            settings_modal_layout(header, body, Some(footer.into())).width(720).height(580),
        )
        .map(map),
    )
}
