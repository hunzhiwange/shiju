//! Git worktree rows and their project-scoped actions.
use super::{Event, Message};
use crate::messages::ManagedMessage;
use crate::state::{ManagedWorktreesState, WorktreeSettingsState};
use desktop_i18n::I18n;
use desktop_ui_controls::{
    overlays::PointBelowOverlay, right_click_area::RightClickArea, system_settings_common::*,
};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};
use vw_api_worktree::{ManagedWorktreeDto, WorktreeDto, WorktreeProtectionReason, WorktreeStatus};

fn event(value: ManagedMessage) -> Message {
    Event::Managed(value)
}

fn protection(reason: &WorktreeProtectionReason) -> &'static str {
    use WorktreeProtectionReason::*;
    match reason {
        Pinned => "已固定",
        Busy => "正在使用",
        Initializing => "正在初始化",
        Pool => "任务池工作树",
        Unknown => "归属待核实",
        SharedRepository => "共享仓库保护",
    }
}

pub fn view(state: &ManagedWorktreesState, i18n: I18n, local: bool) -> Element<'_, Message> {
    let heading = row![
        text(i18n.__("工作树")).size(18).width(Length::Fill),
        button(text(i18n.__("刷新")))
            .style(rounded_action_btn_style)
            .padding([8, 14])
            .on_press_maybe(
                (!state.loading && !state.git_deleting && state.preflight_target.is_none())
                    .then_some(event(ManagedMessage::Refresh))
            ),
    ]
    .align_y(Alignment::Center);
    let mut content = column![settings_group_header(heading)].spacing(10);
    if state.loading {
        return content.push(text(i18n.__("正在加载…")).size(13)).into();
    }
    if let Some(error) = &state.error {
        content = content.push(settings_error_banner(desktop_i18n::settings::message(i18n, error)));
    }
    let Some(group) = state.inventory.as_ref() else {
        return content.into();
    };
    if !group.project.git.is_repo {
        return content
            .push(
                text(i18n.__("此项目不是 Git 仓库，不支持工作树。"))
                    .style(settings_muted_text_style),
            )
            .into();
    }
    if let Some(error) = &group.error {
        content = content.push(settings_error_banner(desktop_i18n::settings::message(i18n, error)));
    }
    let rows = group
        .git_items
        .iter()
        .filter(|tree| !group.items.iter().any(|item| item.worktree.directory == tree.directory))
        .map(|tree| (tree, None))
        .chain(group.items.iter().map(|item| (&item.worktree, Some(item))));
    for (tree, managed) in rows {
        let primary = tree.directory == group.project.directory;
        let ready = tree.status == WorktreeStatus::Ready
            && !primary
            && group.error.is_none()
            && tree.project_id == group.project.id;
        let remove = if !ready || state.git_deleting || state.preflight_target.is_some() {
            None
        } else if let Some(item) = managed {
            item.protection_reasons.is_empty().then(|| ManagedMessage::Preflight {
                project: tree.project_id.as_ref().to_owned(),
                worktree: tree.id.as_ref().to_owned(),
            })
        } else {
            crate::managed::git_delete_scope(state, tree.id.as_ref())
                .map(|_| ManagedMessage::GitDeleteRequested(tree.id.as_ref().to_owned()))
        };
        content = content.push(worktree_row(state, i18n, tree, managed, primary, local, remove));
    }
    if group.git_items.is_empty() && group.items.is_empty() {
        content = content.push(text(i18n.__("暂无工作树。")).style(settings_muted_text_style));
    }
    content.into()
}

fn worktree_row<'a>(
    state: &ManagedWorktreesState,
    i18n: I18n,
    tree: &'a WorktreeDto,
    managed: Option<&'a ManagedWorktreeDto>,
    primary: bool,
    local: bool,
    remove: Option<ManagedMessage>,
) -> Element<'a, Message> {
    let title = managed
        .map(|item| item.title.as_str())
        .filter(|title| !title.is_empty())
        .unwrap_or(&tree.name);
    let status = match tree.status {
        WorktreeStatus::Creating => "正在创建",
        WorktreeStatus::Ready => "就绪",
        WorktreeStatus::Busy => "正在使用",
        WorktreeStatus::Error => "异常",
        WorktreeStatus::Removed => "已移除",
    };
    let mut details = column![
        text(title).size(15),
        text(&tree.directory).size(12).style(settings_muted_text_style),
        text(if tree.branch.is_empty() { i18n.__(status) } else { &tree.branch }).size(12),
    ]
    .spacing(5)
    .width(Length::Fill);
    if let Some(item) = managed {
        for reason in &item.protection_reasons {
            details = details
                .push(text(i18n.__(protection(reason))).size(12).style(settings_muted_text_style));
        }
    }
    let mut summary = row![details].spacing(10).align_y(Alignment::Center);
    if primary {
        summary = summary.push(settings_value_badge(i18n.__("主工作树")));
    }
    let id = tree.id.as_ref().to_owned();
    let card: Element<'_, Message> = RightClickArea::new(
        settings_group_card(summary.padding([10, 0])).into(),
        Box::new(move |point| event(ManagedMessage::MenuOpened(id.clone(), point))),
    )
    .into();
    let Some((_, point)) = state.menu.as_ref().filter(|(id, _)| id == tree.id.as_ref()) else {
        return card;
    };
    let action = |label: &'static str, value: Option<ManagedMessage>| {
        button(text(i18n.__(label)).size(13))
            .width(Length::Fill)
            .padding([8, 10])
            .style(rounded_action_btn_style)
            .on_press_maybe(value.map(event))
    };
    let mut menu =
        column![action("复制路径", Some(ManagedMessage::CopyPath(tree.directory.clone()))),]
            .spacing(3);
    if local {
        let reveal = if cfg!(target_os = "macos") {
            "在 Finder 中显示"
        } else {
            "在文件管理器中打开"
        };
        menu = menu.push(action(reveal, Some(ManagedMessage::Reveal(tree.directory.clone()))));
    }
    if managed.is_some() && !primary && !state.loading {
        let project = tree.project_id.as_ref().to_owned();
        let worktree = tree.id.as_ref().to_owned();
        if tree.status == WorktreeStatus::Ready {
            menu = menu.push(action(
                "新建聊天",
                state.opening.is_none().then_some(ManagedMessage::Open { project, worktree }),
            ));
        } else if tree.status == WorktreeStatus::Error {
            menu = menu.push(action(
                "重试初始化",
                state.retrying.is_none().then_some(ManagedMessage::Retry { project, worktree }),
            ));
        }
    }
    if !primary {
        menu = menu.push(action("删除", remove));
    }
    PointBelowOverlay::new(card, container(menu).width(210).padding(5).style(settings_panel_style))
        .show(true)
        .anchor(*point)
        .close_on_target_click(true)
        .capture_keyboard()
        .on_close(event(ManagedMessage::MenuClosed))
        .into()
}

pub fn delete_overlay<'a, Host: Clone + 'a>(
    state: &'a WorktreeSettingsState,
    i18n: I18n,
    base: Element<'a, Host>,
    map: fn(Message) -> Host,
) -> Element<'a, Host> {
    let Some(target) = &state.managed.git_delete_target else {
        return base;
    };
    let Some(tree) = state
        .managed
        .inventory
        .as_ref()
        .and_then(|group| group.git_items.iter().find(|tree| tree.id.as_ref() == target))
    else {
        return base;
    };
    let busy = state.managed.git_deleting;
    let close = event(ManagedMessage::GitDeleteCanceled);
    let header = settings_modal_header(
        text(i18n.__("确认删除工作树")).size(20),
        settings_close_button(close.clone()),
    );
    let body =
        column![text(&tree.directory), text(i18n.__("将删除工作树目录并保留分支。")),].spacing(10);
    let footer = row![
        button(text(i18n.__("取消")))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe((!busy).then_some(close.clone())),
        button(text(i18n.__("删除")))
            .padding([8, 14])
            .style(danger_action_btn_style)
            .on_press_maybe((!busy).then_some(event(ManagedMessage::GitDeleteConfirmed))),
    ]
    .spacing(8);
    settings_modal_overlay(
        Some(base),
        map(close),
        Element::from(
            settings_modal_layout(header, body, Some(footer.into())).width(560).height(270),
        )
        .map(map),
    )
}
