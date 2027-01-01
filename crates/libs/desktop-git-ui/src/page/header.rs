use crate::git_panel::diff_view::file_view::FileLineSelectionState;
use crate::git_panel::header as domain;
use crate::page::Message;
use crate::page::ViewContext;
fn input<'a>(app: &ViewContext<'a>) -> domain::Input<'a> {
    domain::Input {
        desktop_locale: app.desktop_locale,
        selected_branch: &app.git.selected_branch,
        git_worktree_options: &app.git.git_worktree_options,
        selected_git_worktree_directory: &app.git.selected_git_worktree_directory,
        git_worktree_menu_open: app.git.git_worktree_menu_open,
        has_repo: app.repo_path.is_some(),
        show_git_diff_summary: app.git.show_git_diff_summary,
        show_git_filter_options: app.git.show_git_filter_options,
        git_diff_fullscreen: app.git.git_diff_fullscreen,
        code_mode: app.code_mode,
    }
}
pub(super) fn view<'a, E: Clone + 'static>(
    app: &ViewContext<'a>,
    selection: Option<(FileLineSelectionState, Vec<String>)>,
    project_picker: Option<iced::Element<'a, E>>,
    map: fn(Message) -> E,
) -> iced::Element<'a, E> {
    domain::view(
        &input(app),
        selection,
        project_picker.map(|picker| picker.map(crate::git_panel::messages::UiMessage::External)),
    )
    .map(move |message| super::view_messages::map_into(message, map))
}

pub(super) fn workbench_actions(
    app: &ViewContext<'_>,
    selection: Option<(FileLineSelectionState, Vec<String>)>,
    show_summary: bool,
) -> iced::Element<'static, Message> {
    let mut input = input(app);
    input.show_git_diff_summary = show_summary;
    domain::workbench_actions(&input, selection).map(super::view_messages::map)
}
#[cfg(test)]
pub(super) fn worktree_menu_toggle_message(open: bool) -> Message {
    super::view_messages::map(domain::worktree_menu_toggle_message(open))
}
#[cfg(test)]
pub(super) fn filter_options_toggle_message(open: bool) -> Message {
    super::view_messages::map(domain::filter_options_toggle_message(open))
}

#[derive(Clone, PartialEq)]
struct HistoryTurn {
    id: String,
    label: String,
}

impl std::fmt::Display for HistoryTurn {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub(super) fn change_scopes(
    i18n: desktop_i18n::I18n,
    panel: &desktop_workspace::workspace_state::ChangePanel,
    mut turns: Vec<(usize, &str)>,
    git: bool,
) -> iced::Element<'static, desktop_workspace::workspace_state::ChangeAction> {
    use crate::git_panel::repository::action;
    use desktop_assets::assets::Icon;
    use desktop_workspace::workspace_state::ChangeAction;
    use desktop_ui_controls::system_settings_common::settings_select;
    use iced::widget::row;

    let latest = turns.pop().map(|(_, id)| id).unwrap_or(&panel.anchor);
    let current = ChangeAction::Turn(latest.to_owned());
    let history = (!turns.is_empty()).then(|| {
        let options: Vec<_> = turns
            .into_iter()
            .rev()
            .map(|(number, id)| HistoryTurn {
                id: id.to_owned(),
                label: i18n.sprintf("第 %u 轮变更", &[number.into()]),
            })
            .collect();
        let selected = options.iter().find(|turn| panel.turn() == Some(turn.id.as_str())).cloned();
        settings_select(options, selected, |turn: HistoryTurn| ChangeAction::Turn(turn.id))
            .placeholder(i18n.__("上一轮变更"))
            .width(184)
            .height(30.0)
    });
    row![
        action(Icon::ChatTextFill, i18n.__("本次会话"), ChangeAction::Session, true, panel.session),
        action(Icon::Clock, i18n.__("本轮变更"), current, true, panel.turn() == Some(latest)),
        history,
        git.then(|| action(Icon::GitBranch, "Git", ChangeAction::Git, true, false)),
        action(Icon::ArrowRepeat, i18n.__("刷新"), ChangeAction::Refresh, true, false),
    ]
    .spacing(6)
    .wrap()
    .vertical_spacing(4)
    .into()
}
