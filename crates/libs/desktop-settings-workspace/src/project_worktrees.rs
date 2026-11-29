//! Worktree inventory and inline configuration for project management.
use crate::{messages::WorktreeSettingsMessage as Event, state::*};
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::*;
use iced::widget::{button, column, row, text};
use iced::{Alignment, Element, Length};

type Message = Event;
pub mod environment;
pub(crate) mod managed;
mod recovery;

pub fn tabs(state: &WorktreeSettingsState, i18n: I18n) -> Element<'static, Event> {
    let busy = state.managed.git_deleting || state.recovery.pending.is_some();
    settings_tab_row(
        [
            (ProjectManagementTab::Projects, "项目"),
            (ProjectManagementTab::Worktrees, "工作树"),
            (ProjectManagementTab::Configuration, "配置"),
        ]
        .map(|(tab, label)| {
            settings_tab_button(
                i18n.__(label),
                state.active_tab == tab,
                (!busy).then_some(Event::TabSelected(tab)),
            )
            .into()
        }),
    )
    .into()
}

pub fn inventory(state: &WorktreeSettingsState, i18n: I18n, local: bool) -> Element<'_, Event> {
    let mut content = column![managed::view(&state.managed, i18n, local)].spacing(18);
    if state.managed.inventory.as_ref().is_some_and(|group| group.project.git.is_repo) {
        content = content.push(recovery::view(i18n, state));
    }
    content.into()
}

pub fn configuration(state: &WorktreeSettingsState, i18n: I18n, local: bool) -> Element<'_, Event> {
    let heading = row![
        text(i18n.__("工作树设置")).size(18).width(Length::Fill),
        button(text(i18n.__("刷新")))
            .padding([8, 14])
            .style(rounded_action_btn_style)
            .on_press_maybe((!state.saving && !state.loading).then_some(Event::Refresh)),
    ]
    .align_y(Alignment::Center);
    let mut content = column![settings_group_header(heading)].spacing(12);
    if state.loading {
        content = content.push(text(i18n.__("正在加载…")).size(13));
    }
    if let Some(error) = &state.error {
        content = content.push(settings_error_banner(desktop_i18n::settings::message(i18n, error)));
    }
    if let Some(draft) = &state.draft {
        let busy = state.saving || state.loading;
        let toggle =
            |label: &'static str, description: &'static str, checked, change: fn(bool) -> Event| {
                settings_flexible_row(
                    i18n.__(label),
                    i18n.__(description),
                    280.0,
                    settings_toggle(checked).on_toggle_maybe((!busy).then_some(change)),
                )
            };
        let root = settings_flexible_row(
            i18n.__("工作树根目录"),
            i18n.__("留空使用网关默认目录；更改仅影响以后新建的工作树。"),
            340.0,
            settings_text_input(&state.default_root, &draft.policy.root)
                .on_input_maybe((!busy).then_some(Event::RootChanged))
                .width(Length::Fill),
        );
        let retain_count = settings_flexible_row(
            i18n.__("保留数量"),
            "",
            120.0,
            settings_text_input("15", &draft.keep_count)
                .on_input_maybe(
                    (!busy && draft.policy.auto_cleanup_enabled).then_some(Event::CountChanged),
                )
                .width(Length::Fill),
        );
        let validation = draft.validated();
        let changed = state.policy_changed();
        let actions = row![
            button(text(i18n.__("取消")))
                .padding([8, 14])
                .style(rounded_action_btn_style)
                .on_press_maybe((changed && !busy).then_some(Event::Cancel)),
            button(text(i18n.__(if state.saving { "正在保存…" } else { "保存" })))
                .padding([8, 14])
                .style(primary_action_btn_style)
                .on_press_maybe((changed && !busy && validation.is_ok()).then_some(Event::Save)),
        ]
        .spacing(10);
        content = content.push(settings_group_card(column![
            root,
            settings_divider(),
            toggle("创建前获取更新", "", draft.policy.fetch_before_create, Event::FetchChanged),
            settings_divider(),
            toggle("自动清理", "", draft.policy.auto_cleanup_enabled, Event::CleanupChanged),
            settings_divider(),
            retain_count,
            settings_divider(),
            toggle(
                "删除前询问",
                if draft.policy.ask_before_delete {
                    "自动清理会提出建议，等待确认后才会删除。"
                } else {
                    ""
                },
                draft.policy.ask_before_delete,
                Event::AskChanged,
            ),
        ]));
        if let Err(error) = validation {
            content = content.push(settings_error_banner(i18n.__(error)));
        }
        content = content.push(iced::widget::container(actions).align_right(Length::Fill));
    }
    content.push(environment::view(&state.environment, i18n, local)).into()
}

pub fn overlays<'a, Host: Clone + 'a>(
    i18n: I18n,
    state: &'a WorktreeSettingsState,
    base: Element<'a, Host>,
    map: fn(Event) -> Host,
) -> Element<'a, Host> {
    match state.active_tab {
        ProjectManagementTab::Projects | ProjectManagementTab::Configuration => base,
        ProjectManagementTab::Worktrees => {
            let base = managed::delete_overlay(state, i18n, base, map);
            recovery::overlay_with(i18n, state, base, map)
        }
    }
}
