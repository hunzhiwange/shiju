use super::headings::*;

use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, settings_field_label,
    settings_section_content,
    settings_text_editor_style, settings_toggle,
};
use iced::widget::{column, row, text_editor};
use desktop_ui_controls::text_editor_key_repeat::repeatable_text_editor;
use iced::{Element, Length};

use super::{View, Message};

fn start_script_editor_action(action: text_editor::Action) -> Message {
    Message::Project(
        crate::project_message::edit::Event::ProjectEditStartScriptEditorAction(action),
    )
}

fn worktree_toggled(value: bool) -> Message {
    Message::Project(crate::project_message::edit::Event::ProjectEditWorktreeToggled(
        value,
    ))
}

pub(super) fn launch_tab<'a>(app: &View<'a>) -> Element<'a, Message> {
    let app = *app;
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let start_script_label = i18n.__("工作区启动脚本");
    let start_script_input = column![
        settings_hover_help_label(app.help,
            i18n,
            app.app_theme,
            start_script_label,
            settings_field_label(start_script_label),
            i18n.__("在创建工作区后执行，可填写多行命令。"),
        )
        .wrap(),
        desktop_ui_controls::selectable_text::with_text_area_menu(
            i18n, &app.project_editor.project_edit_start_script_editor,
            repeatable_text_editor(&app.project_editor.project_edit_start_script_editor)
                .placeholder(i18n.__("例如：\nbun install\nbun dev"))
                .on_action(start_script_editor_action)
                .height(Length::Fixed(96.0))
                .padding(SETTINGS_CONTROL_PADDING)
                .size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_text_editor_style),
        )
    ]
    .spacing(6);

    let worktree_toggle = row![
        settings_field_label(i18n.__("启用 Worktree")).width(Length::Fill),
        settings_toggle(app.project_editor.project_edit_worktree_enabled).on_toggle(worktree_toggled)
    ]
    .align_y(iced::Alignment::Center);

    column![
        settings_group_heading_with_help(app.help,
            i18n,
            app.app_theme,
            i18n.__("启动与工作区"),
            i18n.__("设置 worktree 启用策略，以及创建工作区后的启动命令。")
        ),
        settings_section_content(column![start_script_input, worktree_toggle].spacing(14))
    ]
    .spacing(12)
    .into()
}
#[cfg(test)]
#[path = "launch_tab_tests.rs"]
mod launch_tab_tests;
