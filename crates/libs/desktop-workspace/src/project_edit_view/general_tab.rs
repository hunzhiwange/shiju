//! 渲染应用视图中的模态窗口。
//! 本模块只描述模态内容和交互消息，不直接承担持久化策略。

use super::headings::*;

use desktop_ui_controls::color_picker::parse_color;
use desktop_ui_controls::system_settings_common::{
    rounded_action_btn_style, settings_divider, settings_field_label,
    settings_muted_text_style, settings_section_content, settings_responsive_row, settings_text_input,
};
use desktop_i18n::I18n;
use crate::project_message::edit::Event as ProjectMessage;
use iced::widget::{Image, Space, button, column, container, mouse_area, responsive, row, text};
use iced::{Background, Color, Element, Length, Theme};

use super::common::{icon_image_handle, parse_hex_color};
use super::{View, Message};

const ICON_PREVIEW_SIZE: f32 = 88.0;
const DEFAULT_ICON_COLOR: Color = Color::from_rgb8(96, 165, 250);

fn icon_color_preset_is_selected(current: &str, preset: &str) -> bool {
    current.trim().trim_start_matches('#').eq_ignore_ascii_case(preset.trim_start_matches('#'))
}

fn current_icon_color(input: &str) -> Color {
    parse_color(input).or_else(|| parse_hex_color(input)).unwrap_or(DEFAULT_ICON_COLOR)
}

fn preview_badge_color(input: &str) -> Color {
    parse_hex_color(input).unwrap_or(DEFAULT_ICON_COLOR)
}

fn preview_label(icon: &str, name: &str) -> String {
    icon.trim()
        .chars()
        .next()
        .or_else(|| name.chars().next())
        .map(|ch| ch.to_string())
        .unwrap_or_else(|| "P".to_string())
}

fn icon_preview_press_message(has_preview_image: bool, hovered: bool) -> Message {
    if has_preview_image && hovered {
        Message::Project(crate::project_message::edit::Event::ProjectEditIconChanged(
            String::new(),
        ))
    } else {
        Message::Project(crate::project_message::edit::Event::ProjectEditIconPickFile)
    }
}

fn icon_color_controls<'a>(app: &View<'a>) -> Element<'a, Message> {
    let app = *app;
    let i18n = I18n::new(app.desktop_locale);
    let icon_color_presets = [
        "#60a5fa", "#34d399", "#f59e0b", "#f97316", "#ef4444", "#ec4899", "#8b5cf6", "#6366f1",
        "#22d3ee", "#14b8a6", "#a3e635", "#94a3b8",
    ];
    let mut preset_grid = column![].spacing(6);
    let mut preset_row = row![].spacing(6);
    let mut row_count = 0usize;
    for preset in icon_color_presets {
        let preset_color = parse_hex_color(preset).unwrap_or(DEFAULT_ICON_COLOR);
        let is_selected = icon_color_preset_is_selected(&app.project_editor.project_edit_icon_color, preset);
        let preset_button = button(Space::new().width(20.0).height(20.0))
            .on_press(Message::Project(
                crate::project_message::edit::Event::ProjectEditIconColorPresetSelected(
                    preset.to_string(),
                ),
            ))
            .padding(0)
            .style(move |theme: &Theme, status| {
                let palette = theme.extended_palette();
                let (width, color) = if is_selected {
                    (2.0, palette.primary.strong.color)
                } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    (2.0, palette.background.base.text)
                } else {
                    (1.0, palette.background.strong.color)
                };
                iced::widget::button::Style {
                    background: Some(Background::Color(preset_color)),
                    border: iced::Border { width, color, radius: 5.0.into() },
                    ..Default::default()
                }
            });
        preset_row = preset_row.push(preset_button);
        row_count += 1;
        if row_count == 6 {
            preset_grid = preset_grid.push(preset_row);
            preset_row = row![].spacing(6);
            row_count = 0;
        }
    }
    if row_count > 0 {
        preset_grid = preset_grid.push(preset_row);
    }

    let icon_color_presets_row =
        column![text(i18n.__("预设颜色")).size(12).style(settings_muted_text_style), preset_grid,]
            .spacing(4);
    let current_icon_color = current_icon_color(&app.project_editor.project_edit_icon_color);
    let color_preview_btn = button(
        row![
            container(Space::new().width(16).height(16)).style(move |_: &Theme| {
                iced::widget::container::Style {
                    background: Some(current_icon_color.into()),
                    border: iced::Border {
                        color: Color::from_rgb(0.8, 0.8, 0.8),
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    ..Default::default()
                }
            }),
            text(i18n.__("选择颜色")).size(12)
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center),
    )
    .on_press(Message::Project(
        crate::project_message::edit::Event::ProjectEditIconColorPickerToggled,
    ))
    .padding([9, 12])
    .style(rounded_action_btn_style);

    let preview_color = preview_badge_color(&app.project_editor.project_edit_icon_color);
    let preview_label = preview_label(&app.project_editor.project_edit_icon, &app.project_editor.project_edit_name);
    let preview_image = icon_image_handle(&app.project_editor.project_edit_icon);
    let has_preview_image = preview_image.is_some();
    let preview_badge_content: Element<'_, Message> = if let Some(handle) = preview_image {
        Image::new(handle)
            .content_fit(iced::ContentFit::Cover)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        text(preview_label).size(46).color(Color::WHITE).into()
    };
    let preview_badge = container(preview_badge_content)
        .width(Length::Fixed(ICON_PREVIEW_SIZE))
        .height(Length::Fixed(ICON_PREVIEW_SIZE))
        .clip(has_preview_image)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |theme: &Theme| {
            let palette = theme.extended_palette();
            iced::widget::container::Style {
                background: (!has_preview_image).then_some(Background::Color(preview_color)),
                border: iced::Border {
                    width: 2.0,
                    color: palette.background.strong.color,
                    radius: 20.0.into(),
                },
                ..Default::default()
            }
        });
    let icon_preview_content: Element<'_, Message> =
        if has_preview_image && app.project_editor.project_edit_icon_hovered {
            let clear_overlay = container(text("x").size(14).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .style(|_| iced::widget::container::Style {
                    background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.55))),
                    border: iced::Border { radius: 20.0.into(), ..Default::default() },
                    ..Default::default()
                });
            container(iced::widget::stack![preview_badge, clear_overlay])
                .clip(true)
                .width(Length::Fixed(ICON_PREVIEW_SIZE))
                .height(Length::Fixed(ICON_PREVIEW_SIZE))
                .into()
        } else {
            preview_badge.into()
        };
    let icon_preview = mouse_area(icon_preview_content)
        .on_enter(Message::Project(
            crate::project_message::edit::Event::ProjectEditIconHovered(true),
        ))
        .on_exit(Message::Project(
            crate::project_message::edit::Event::ProjectEditIconHovered(false),
        ))
        .on_press(icon_preview_press_message(has_preview_image, app.project_editor.project_edit_icon_hovered));

    row![icon_preview, column![icon_color_presets_row, color_preview_btn].spacing(10)]
        .spacing(16)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn responsive_row_with_help<'a, Control>(
    app: View<'a>,
    label: &'a str,
    help: &'a str,
    control: impl Fn() -> Control + 'a,
) -> Element<'a, Message>
where
    Control: Into<Element<'a, Message>>,
{
    let i18n = I18n::new(app.desktop_locale);
    responsive(move |size| {
        let control: Element<'a, Message> = control().into();
        if size.width >= 600.0 {
            settings_flexible_row_with_help(
                app.help,
                i18n,
                app.app_theme,
                label,
                help,
                460.0,
                control,
            )
            .padding([6, 0])
            .into()
        } else {
            column![
                settings_hover_help_label(
                    app.help,
                    i18n,
                    app.app_theme,
                    label,
                    settings_field_label(label),
                    help,
                )
                .wrap(),
                control,
            ]
            .spacing(6)
            .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

pub(super) fn general_tab<'a>(app: &View<'a>, path: &'a str) -> Element<'a, Message> {
    let app = *app;
    let i18n = I18n::new(app.desktop_locale);
    let name_label = i18n.__("项目名称");
    let builtin_workspace = crate::projects::is_builtin_workspace_project(path);
    let editor = app.project_editor;
    let task_prefix_help = if editor.project_edit_task_prefix_target.is_none()
        && !editor.project_edit_task_prefix.is_empty()
    {
        i18n.__("任务前缀已保存，无法更改。")
    } else {
        i18n.__("可留空，默认使用 ISSUE。前缀须以大写英文字母开头，以字母或数字结尾，只能包含大写英文字母、数字和「-_.」，保存后不可更改。")
    };
    let task_prefix_row =
        responsive_row_with_help(app, i18n.__("任务前缀"), task_prefix_help, move || {
            let input = settings_text_input("ISSUE", &editor.project_edit_task_prefix);
            if editor.project_edit_task_prefix_target.is_some()
                && !editor.project_edit_task_prefix_saving
            {
                input.on_input(|value| {
                    Message::Project(ProjectMessage::ProjectEditTaskPrefixChanged(value))
                })
            } else {
                input
            }
        });
    let task_prefix_error = editor.project_edit_task_prefix_error.as_deref().map(|error| {
        text(error)
            .size(12)
            .style(settings_muted_text_style)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
    });
    let icon_row = responsive_row_with_help(
        app,
        i18n.__("图标文本或图片路径"),
        i18n.__("支持 file:/// 或本地绝对路径。"),
        move || {
            settings_text_input("", &editor.project_edit_icon)
                .on_input(|value| Message::Project(ProjectMessage::ProjectEditIconChanged(value)))
        },
    );
    column![
        settings_group_heading_with_help(app.help,
            i18n,
            app.app_theme,
            i18n.__("项目展示"),
            i18n.__("配置项目名称、图标来源与图标主题色。"),
        ),
        settings_section_content(
            column![
                settings_responsive_row(name_label, "", move || {
                    let input = settings_text_input(name_label, &app.project_editor.project_edit_name);
                    if builtin_workspace {
                        input
                    } else {
                        input.on_input(|value| Message::Project(ProjectMessage::ProjectEditNameChanged(value)))
                    }
                }),
                settings_divider(),
                column![task_prefix_row]
                    .width(Length::Fill)
                    .spacing(6)
                    .extend(task_prefix_error.map(Element::from)),
                settings_divider(),
                icon_row,
                settings_divider(),
                settings_responsive_row(i18n.__("图标颜色"), "", move || icon_color_controls(
                    &app
                )),
            ]
            .spacing(8)
        ),
        settings_divider(),
        settings_section_content(settings_responsive_row(
            i18n.__("项目地址"),
            i18n.__("项目根目录的路径，仅供查看。"),
            move || {
                text(path)
                    .size(13)
                    .width(Length::Fill)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            },
        )),
    ]
    .spacing(12)
    .into()
}

#[cfg(test)]
#[path = "general_tab_tests.rs"]
mod general_tab_tests;
