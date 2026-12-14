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
) -> iced::Element<'static, Message> {
    domain::workbench_actions(&input(app), selection).map(super::view_messages::map)
}
#[cfg(test)]
pub(super) fn worktree_menu_toggle_message(open: bool) -> Message {
    super::view_messages::map(domain::worktree_menu_toggle_message(open))
}
#[cfg(test)]
pub(super) fn filter_options_toggle_message(open: bool) -> Message {
    super::view_messages::map(domain::filter_options_toggle_message(open))
}

pub(super) fn change_scopes(
    i18n: desktop_i18n::I18n,
    session: bool,
    git: bool,
) -> iced::Element<'static, desktop_workspace::workspace_state::ChangeAction> {
    use desktop_ui_controls::system_settings_common::{
        primary_action_btn_style, rounded_action_btn_style,
    };
    use desktop_workspace::workspace_state::ChangeAction;
    use iced::widget::{button, row, text};
    let scope = |title: &'static str, action, selected: bool| {
        button(text(title).size(13))
            .padding([5, 10])
            .style(if selected { primary_action_btn_style } else { rounded_action_btn_style })
            .on_press(action)
    };
    row![
        scope(i18n.__("本次会话"), ChangeAction::Session, session),
        scope(i18n.__("上一轮"), ChangeAction::Turn, !session),
        git.then(|| scope("Git", ChangeAction::Git, false)),
        scope(i18n.__("刷新"), ChangeAction::Refresh, false),
    ]
    .spacing(6)
    .wrap()
    .vertical_spacing(4)
    .into()
}
