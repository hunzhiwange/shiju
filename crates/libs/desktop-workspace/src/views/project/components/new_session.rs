use iced::widget::{
    Space, button, column, container, mouse_area, row, scrollable, text, text_input,
};
use iced::{Background, Color, Element, Length, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style,
};

use display_format::truncate;
#[derive(Default)]
pub struct Input {
    pub new_session_picker_project: Option<String>,
    pub new_session_creating: bool,
    pub new_session_picker_options: Vec<(String, String)>,
    pub new_session_worktree_name: String,
    pub new_session_confirm_delete_directory: Option<String>,
    pub new_session_force_delete_directory: Option<String>,
    pub new_session_delete_error: Option<String>,
    pub new_session_confirm_reset_directory: Option<String>,
    pub new_session_reset_error: Option<String>,
    pub recent_projects: Vec<String>,
    pub recent_projects_edits: Vec<String>,
    pub window_size: (f32, f32),
    pub desktop_locale: config_ui::DesktopLocale,
}
#[derive(Debug, Clone)]
pub enum Message {
 None,
    ProjectCreateSession(String),
    ProjectCreateSessionDeleteWorktree(String),
    ProjectCreateSessionDeleteWorktreeCancel,
    ProjectCreateSessionDeleteWorktreeConfirmed,
    ProjectCreateSessionDeleteWorktreeForceConfirmed,
    ProjectCreateSessionPicked { project_path: String, directory: String },
    ProjectCreateSessionPickerClose,
    ProjectCreateSessionResetWorktree(String),
    ProjectCreateSessionResetWorktreeCancel,
    ProjectCreateSessionResetWorktreeConfirmed,
    ProjectCreateSessionWorktree(String),
    ProjectCreateSessionWorktreeNameChanged(String),
}


mod styles;
use styles::*;

fn worktree_display_name(directory: &str) -> &str {
    std::path::Path::new(directory).file_name().and_then(|s| s.to_str()).unwrap_or(directory)
}

fn project_display_title(
    path: &str,
    recent_projects: &[String],
    recent_project_edits: &[String],
) -> String {
    recent_projects
        .iter()
        .position(|p| p == path)
        .and_then(|i| recent_project_edits.get(i))
        .map(|name| if name.trim().is_empty() { path.to_owned() } else { name.to_owned() })
        .unwrap_or_else(|| path.to_owned())
}

fn create_session_message(path: &str) -> Message {
    Message::ProjectCreateSession(path.to_owned())
}

fn pick_session_message(project_path: &str, directory: &str) -> Message {
    Message::ProjectCreateSessionPicked {
        project_path: project_path.to_owned(),
        directory: directory.to_owned(),
    }
}

fn create_worktree_message(project_path: &str) -> Message {
    Message::ProjectCreateSessionWorktree(project_path.to_owned())
}

fn worktree_name_changed_message(value: String) -> Message {
    Message::ProjectCreateSessionWorktreeNameChanged(value)
}

fn delete_worktree_message(directory: &str) -> Message {
    Message::ProjectCreateSessionDeleteWorktree(
        directory.to_owned(),
    )
}

fn reset_worktree_message(directory: &str) -> Message {
    Message::ProjectCreateSessionResetWorktree(
        directory.to_owned(),
    )
}

pub fn new_session_button<'a>(app: &Input, path: String) -> Element<'a, Message> {
    let is_active = app.new_session_picker_project.as_ref() == Some(&path);
    let is_creating = app.new_session_creating;
    let mut create_button = button(
        container(
            row![
                iced::widget::svg::Svg::new(assets::get_icon(Icon::Plus))
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0))
                    .style(move |theme: &Theme, _status| iced::widget::svg::Style {
                        color: Some(if is_creating {
                            theme.palette().text.scale_alpha(0.35)
                        } else if is_active {
                            Color::WHITE
                        } else {
                            theme.palette().text
                        }),
                    }),
                text(desktop_i18n::I18n::new(app.desktop_locale).__(if is_creating {
                    "创建中..."
                } else {
                    "新建会话"
                }))
                .size(12)
                .style(move |theme: &Theme| text::Style {
                    color: is_creating.then(|| theme.palette().text.scale_alpha(0.35)),
                }),
            ]
            .align_y(iced::alignment::Vertical::Center)
            .spacing(6),
        )
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fill)
    .padding([10, 14])
    .style(move |theme: &Theme, status| {
        let mut style = if is_active {
            primary_action_btn_style(theme, status)
        } else {
            rounded_action_btn_style(theme, status)
        };
        style.border.radius = 14.0.into();
        if is_creating {
            style.background = Some(Background::Color(
                theme.extended_palette().background.strong.color.scale_alpha(0.24),
            ));
            style.text_color = theme.palette().text.scale_alpha(0.35);
        }
        style.shadow = iced::Shadow {
            color: if is_creating {
                Color::TRANSPARENT
            } else if is_active {
                theme.extended_palette().primary.base.color.scale_alpha(0.18)
            } else {
                Color::BLACK.scale_alpha(if is_dark_theme(theme) { 0.10 } else { 0.04 })
            },
            offset: iced::Vector::new(0.0, 10.0),
            blur_radius: 20.0,
        };
        style
    });
    if !is_creating {
        create_button = create_button.on_press(create_session_message(&path));
    }
    create_button.into()
}

pub fn new_session_picker_layer<'a>(app: &Input) -> Element<'a, Message> {
    let Some(path) = app.new_session_picker_project.clone() else {
        return container(Space::new()).width(Length::Fill).height(Length::Fill).into();
    };

    let mut picker_col: iced::widget::Column<'a, Message> = column![].spacing(6);

    if app.new_session_picker_options.is_empty() {
        picker_col = picker_col.push(
            container(
                text(desktop_i18n::I18n::new(app.desktop_locale).__("加载中...")).size(12),
            )
            .padding([4, 6]),
        );
    } else {
        for (index, (directory, label)) in app.new_session_picker_options.iter().enumerate() {
            let display_label = desktop_i18n::project::worktree_label(
                desktop_i18n::I18n::new(app.desktop_locale),
                directory,
                label,
                index == 0,
            );
            let item: Element<'a, Message> = if directory == "__create_worktree__" {
                column![
                    container(text(display_label.clone()).size(12))
                        .width(Length::Fill)
                        .padding([2, 6]),
                    text_input(
                        desktop_i18n::I18n::new(app.desktop_locale).__("例如: feature-login"),
                        &app.new_session_worktree_name
                    )
                    .on_input(worktree_name_changed_message)
                    .padding([6, 8])
                    .size(12),
                    button(
                        container(
                            text(
                                desktop_i18n::I18n::new(app.desktop_locale)
                                    .__("创建并使用该工作区")
                            )
                            .size(12)
                        )
                        .width(Length::Fill)
                    )
                    .on_press(create_worktree_message(&path))
                    .style(create_worktree_button_style)
                    .width(Length::Fill)
                ]
                .spacing(4)
                .into()
            } else {
                let is_primary_workspace = index == 0;
                let action_buttons: Element<'a, Message> = if is_primary_workspace {
                    container(
                        text(desktop_i18n::I18n::new(app.desktop_locale).__("主工作区"))
                            .size(10)
                            .style(|theme: &Theme| text::Style {
                                color: Some(theme.palette().text.scale_alpha(0.55)),
                            }),
                    )
                    .padding([2, 6])
                    .into()
                } else {
                    row![
                        button(
                            container(
                                text(desktop_i18n::I18n::new(app.desktop_locale).__("重置"))
                                    .size(10)
                            )
                            .padding([2, 8])
                        )
                        .on_press(reset_worktree_message(directory))
                        .style(worktree_action_button_style),
                        button(
                            container(
                                text(desktop_i18n::I18n::new(app.desktop_locale).__("删除"))
                                    .size(10)
                            )
                            .padding([2, 8])
                        )
                        .on_press(delete_worktree_message(directory))
                        .style(worktree_action_button_style),
                    ]
                    .spacing(6)
                    .into()
                };

                button(
                    container(
                        row![
                            container(text(display_label).size(12)).width(Length::Fill),
                            action_buttons,
                        ]
                        .align_y(iced::alignment::Vertical::Center)
                        .spacing(6),
                    )
                    .width(Length::Fill)
                    .padding([2, 6]),
                )
                .on_press(pick_session_message(&path, directory))
                .style(list_item_button_style)
                .width(Length::Fill)
                .into()
            };
            picker_col = picker_col.push(item);
        }
    }

    if let Some(err) = app.new_session_delete_error.as_ref() {
        picker_col = picker_col.push(
            container(
                text(
                    desktop_i18n::__!(
                        desktop_i18n::I18n::new(app.desktop_locale),
                        "删除失败: %s",
                        err.clone()
                    )
                    .expect("valid input display template"),
                )
                .size(11)
                .style(|_: &Theme| text::Style { color: Some(Color::from_rgb8(220, 38, 38)) }),
            )
            .width(Length::Fill)
            .padding([4, 6]),
        );
    }

    if let Some(err) = app.new_session_reset_error.as_ref() {
        picker_col = picker_col.push(
            container(
                text(
                    desktop_i18n::__!(
                        desktop_i18n::I18n::new(app.desktop_locale),
                        "重置失败: %s",
                        err.clone()
                    )
                    .expect("valid input display template"),
                )
                .size(11)
                .style(|_: &Theme| text::Style { color: Some(Color::from_rgb8(220, 38, 38)) }),
            )
            .width(Length::Fill)
            .padding([4, 6]),
        );
    }

    if let Some(directory) = app.new_session_confirm_delete_directory.as_ref() {
        let name = worktree_display_name(directory);
        picker_col = picker_col.push(
            container(
                column![
                    text(
                        desktop_i18n::__!(
                            desktop_i18n::I18n::new(app.desktop_locale),
                            "确认删除工作区 %s ?",
                            name.to_string()
                        )
                        .expect("valid input display template")
                    )
                    .size(11),
                    row![
                        button(
                            container(
                                text(desktop_i18n::I18n::new(app.desktop_locale).__("取消"))
                                    .size(11)
                            )
                            .padding([2, 8])
                        )
                        .on_press(
                            Message::ProjectCreateSessionDeleteWorktreeCancel,
                        )
                        .style(neutral_button_style),
                        button(
                            container(
                                text(
                                    desktop_i18n::I18n::new(app.desktop_locale).__("确认删除")
                                )
                                .size(11)
                            )
                            .padding([2, 8])
                        )
                        .on_press(
                            Message::ProjectCreateSessionDeleteWorktreeConfirmed,
                        )
                        .style(danger_soft_button_style),
                    ]
                    .spacing(8)
                ]
                .spacing(6),
            )
            .padding([6, 8])
            .style(confirmation_panel_style),
        );
    }

    if let Some(directory) = app.new_session_force_delete_directory.as_ref() {
        let name = worktree_display_name(directory);
        picker_col = picker_col.push(
            container(
                column![
                    text(desktop_i18n::__!(desktop_i18n::I18n::new(app.desktop_locale), "删除失败，是否强制删除工作区 %s ?", name.to_string()).expect("valid input display template")).size(11),
                    row![
                        button(container(text(desktop_i18n::I18n::new(app.desktop_locale).__("取消")).size(11)).padding([2, 8]))
                            .on_press(
                                Message::ProjectCreateSessionDeleteWorktreeCancel,
                            )
                            .style(neutral_button_style),
                        button(container(text(desktop_i18n::I18n::new(app.desktop_locale).__("强制删除")).size(11)).padding([2, 8]))
                            .on_press(
                                Message::ProjectCreateSessionDeleteWorktreeForceConfirmed,
                            )
                            .style(danger_soft_button_style),
                    ]
                    .spacing(8)
                ]
                .spacing(6),
            )
            .padding([6, 8])
            .style(confirmation_panel_style),
        );
    }

    if let Some(directory) = app.new_session_confirm_reset_directory.as_ref() {
        let name = worktree_display_name(directory);
        picker_col = picker_col.push(
            container(
                column![
                    text(
                        desktop_i18n::__!(
                            desktop_i18n::I18n::new(app.desktop_locale),
                            "确认重置工作区 %s ?",
                            name.to_string()
                        )
                        .expect("valid input display template")
                    )
                    .size(11),
                    text(
                        desktop_i18n::I18n::new(app.desktop_locale)
                            .__("将执行 git reset --hard <base-ref> 和 git clean -fd")
                    )
                    .size(10)
                    .style(|theme: &Theme| text::Style {
                        color: Some(theme.palette().text.scale_alpha(0.65)),
                    },),
                    row![
                        button(
                            container(
                                text(desktop_i18n::I18n::new(app.desktop_locale).__("取消"))
                                    .size(11)
                            )
                            .padding([2, 8])
                        )
                        .on_press(
                            Message::ProjectCreateSessionResetWorktreeCancel,
                        )
                        .style(neutral_button_style),
                        button(
                            container(
                                text(
                                    desktop_i18n::I18n::new(app.desktop_locale).__("确认重置")
                                )
                                .size(11)
                            )
                            .padding([2, 8])
                        )
                        .on_press(
                            Message::ProjectCreateSessionResetWorktreeConfirmed,
                        )
                        .style(worktree_action_button_style),
                    ]
                    .spacing(8)
                ]
                .spacing(6),
            )
            .padding([6, 8])
            .style(confirmation_panel_style),
        );
    }

    let title = project_display_title(&path, &app.recent_projects, &app.recent_projects_edits);

    let picker_panel = container(
        column![
            row![
                column![
                    text(desktop_i18n::I18n::new(app.desktop_locale).__("创建会话"))
                        .size(14)
                        .font(iced::Font {
                            weight: iced::font::Weight::Bold,
                            ..Default::default()
                        }),
                    text(truncate(&title, 42)).size(11).style(|theme: &Theme| text::Style {
                        color: Some(theme.palette().text.scale_alpha(0.65)),
                    })
                ]
                .spacing(2)
                .width(Length::Fill),
                button(text(desktop_i18n::I18n::new(app.desktop_locale).__("关闭")).size(11))
                    .on_press(
                        Message::ProjectCreateSessionPickerClose,
                    )
                    .padding([4, 8])
                    .style(close_button_style)
            ]
            .align_y(iced::alignment::Vertical::Center),
            scrollable(picker_col).height(Length::Shrink)
        ]
        .spacing(10),
    )
    .width(Length::Fixed(360.0))
    .max_height((app.window_size.1 * 0.72).max(220.0))
    .padding([10, 12])
    .style(picker_panel_style);

    container(
        mouse_area(
            container(mouse_area(picker_panel).on_press(Message::None))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press(Message::ProjectCreateSessionPickerClose),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(overlay_style)
    .into()
}
#[cfg(test)]
#[path = "new_session_tests.rs"]
mod new_session_tests;
