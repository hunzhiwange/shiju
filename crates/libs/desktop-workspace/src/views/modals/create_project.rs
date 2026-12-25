use std::path::{Path, PathBuf};

use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, primary_action_btn_style,
    rounded_action_btn_style, settings_checkbox_style, settings_close_button, settings_modal_card,
    settings_modal_header, settings_modal_overlay_with_escape, settings_muted_text_style,
    settings_text_input_style,
};
use iced::widget::{Id, Space, button, checkbox, column, container, row, text, text_input};
use iced::{Alignment, Element, Length};

pub const CREATE_PROJECT_NAME_INPUT_ID: &str = "create_project_modal_name_input";

pub fn create_project_name_input_id() -> Id {
    Id::new(CREATE_PROJECT_NAME_INPUT_ID)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateProjectModalState {
    pub name: String,
    pub parent_directory: String,
    pub init_git: bool,
    pub creating: bool,
    pub error: Option<String>,
}

impl CreateProjectModalState {
    pub fn new(default_parent: String) -> Self {
        Self {
            name: String::new(),
            parent_directory: default_parent,
            init_git: true,
            creating: false,
            error: None,
        }
    }

    pub fn resolved_target_path(&self) -> Option<PathBuf> {
        let name = self.name.trim();
        let parent = self.parent_directory.trim();
        if name.is_empty()
            || parent.is_empty()
            || name == "."
            || name == ".."
            || name.contains(['/', '\\', '\0'])
        {
            return None;
        }
        Some(Path::new(parent).join(name))
    }

    pub fn can_submit(&self) -> bool {
        !self.creating && self.resolved_target_path().is_some()
    }
}

#[derive(Clone, Debug)]
pub enum Event {
    NameChanged(String),
    ParentDirectoryChanged(String),
    BrowseParentDirectory,
    InitGitToggled(bool),
    OpenExistingFolder,
    Submit,
    Cancel,
}

pub fn with_create_project_modal<'a, Message: Clone + 'static>(
    modal: Option<&'a CreateProjectModalState>,
    locale: config_ui::DesktopLocale,
    emit: impl Fn(Event) -> Message + Copy + 'a,
    root_content: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(modal) = modal else {
        return root_content;
    };
    let i18n = I18n::new(locale);
    let can_submit = modal.can_submit();
    let cancel = emit(Event::Cancel);
    let submit = emit(Event::Submit);

    let header_block = column![
        settings_modal_header(
            text(i18n.__("新建项目")).size(20),
            settings_close_button(cancel.clone()),
        ),
        text(i18n.__("创建新项目目录并在识矩中打开")).size(13).style(settings_muted_text_style),
    ]
    .spacing(6);

    let name_field = column![
        text(i18n.__("项目名称")).size(12).style(settings_muted_text_style),
        text_input(i18n.__("输入项目名称"), &modal.name)
            .id(create_project_name_input_id())
            .on_input(move |value| emit(Event::NameChanged(value)))
            .on_submit_maybe(can_submit.then(|| submit.clone()))
            .padding(SETTINGS_CONTROL_PADDING)
            .size(SETTINGS_CONTROL_TEXT_SIZE)
            .style(settings_text_input_style)
            .width(Length::Fill),
    ]
    .spacing(6);

    let parent_field = column![
        text(i18n.__("父目录")).size(12).style(settings_muted_text_style),
        row![
            text_input("", &modal.parent_directory)
                .on_input(move |value| emit(Event::ParentDirectoryChanged(value)))
                .on_submit_maybe(can_submit.then(|| submit.clone()))
                .padding(SETTINGS_CONTROL_PADDING)
                .size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_text_input_style)
                .width(Length::Fill),
            button(text(i18n.__("浏览…")).size(13))
                .on_press_maybe((!modal.creating).then(|| emit(Event::BrowseParentDirectory)))
                .padding([9, 12])
                .style(rounded_action_btn_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(6);

    let target_preview_str = modal
        .resolved_target_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            let parent = modal.parent_directory.trim();
            if parent.is_empty() { "—".to_owned() } else { parent.to_owned() }
        });

    let preview_row = row![
        text(i18n.__("目标路径")).size(12).style(settings_muted_text_style),
        text(target_preview_str).size(12).style(settings_muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let git_checkbox = checkbox(modal.init_git)
        .label(i18n.__("初始化 Git 仓库"))
        .on_toggle_maybe((!modal.creating).then_some(move |checked| emit(Event::InitGitToggled(checked))))
        .size(16)
        .text_size(13)
        .style(settings_checkbox_style);

    let mut body = column![header_block, name_field, parent_field, preview_row, git_checkbox]
        .spacing(14);

    if let Some(error) = modal.error.as_deref().filter(|err| !err.trim().is_empty()) {
        body = body.push(
            text(error.to_owned()).size(12).style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().danger.base.color),
            }),
        );
    }

    let actions = row![
        button(text(i18n.__("打开已有文件夹…")).size(13))
            .on_press_maybe((!modal.creating).then(|| emit(Event::OpenExistingFolder)))
            .padding([9, 12])
            .style(rounded_action_btn_style),
        Space::new().width(Length::Fill),
        button(text(i18n.__("取消")).size(13))
            .on_press_maybe((!modal.creating).then_some(cancel.clone()))
            .padding([9, 14])
            .style(rounded_action_btn_style),
        button(text(i18n.__("创建项目")).size(13))
            .on_press_maybe(can_submit.then_some(submit))
            .padding([9, 14])
            .style(primary_action_btn_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let card = settings_modal_card(body.push(actions)).width(Length::Fixed(480.0));
    settings_modal_overlay_with_escape(root_content, cancel, container(card).padding(12))
}

#[cfg(test)]
#[path = "create_project_tests.rs"]
mod tests;
