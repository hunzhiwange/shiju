//! 多模态与能力快捷菜单及媒体模型选择。

use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::popovers::WorkbenchTaskSchedulerPage;
use desktop_skill_hub::skill_hub::LoadState;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, row, scrollable, svg, text};
use iced::{Alignment, Element, Length, Theme};
use vw_api_media::{MediaModel, MediaModelSelection, MediaOperation};

use super::quick_message::Message;
use super::quick_messages::{
    QuickInput, shortcut_dropdown_trigger, shortcut_group_title, shortcut_menu,
    shortcut_menu_items, shortcut_menu_with_width,
};
use super::quick_styles as styles;

const PROMPTS: [(&str, Icon, &str); 3] = [
    ("生语音", Icon::ChatTextFill, "请把下面这段文字合成为语音："),
    ("理解视频", Icon::Eye, "请分析我提供的视频："),
    ("识语音", Icon::FileText, "请转写我提供的音频或视频："),
];
const MEDIA_ACTION_WIDTH: f32 = 96.0;
const MEDIA_ACTION_HEIGHT: f32 = 58.0;
const OPERATIONS_MENU_WIDTH: f32 = 620.0;

#[derive(Clone, Copy)]
pub struct MediaModelPicker<'a> {
    pub operation: MediaOperation,
    pub catalog: MediaModelCatalog<'a>,
}

#[derive(Clone, Copy)]
pub enum MediaModelCatalog<'a> {
    Loading,
    Unauthorized,
    Failed(&'static str),
    Ready(&'a [MediaModel]),
}

pub(super) fn menu(app: QuickInput<'_>, open: bool) -> Element<'_, Message> {
    let label = app.i18n.__("多模态与能力");
    let label = app.selected_media_model.map_or_else(
        || label.to_owned(),
        |name| format!("{label} · {}", super::model_popover::truncated_model_name(name)),
    );
    let trigger = shortcut_dropdown_trigger(label, Message::MediaShortcutMenuChanged(!open), open);

    if !open {
        return trigger.into();
    }

    let close = Message::MediaShortcutMenuChanged(false);
    if let Some(picker) = app.media_models {
        return shortcut_menu(trigger, model_list(app.i18n, picker, true), close);
    }
    if let Some(scheduler) = app.workbench_task_scheduler {
        return shortcut_menu(
            trigger,
            super::workbench_task_shortcut::view(app.i18n, scheduler),
            close,
        );
    }
    shortcut_menu_with_width(trigger, operations(app), close, OPERATIONS_MENU_WIDTH)
}

fn operations(app: QuickInput<'_>) -> Element<'_, Message> {
    let can_select_skill = !matches!(app.installed, LoadState::Loading { .. });
    let items = column![
        shortcut_group_title(app.i18n.__("能力")),
        item(app.i18n.__("电脑操控"), Icon::Cursor, Some(Message::SelectComputerControl)),
        item(
            app.i18n.__("工作台任务调度"),
            Icon::ChevronRight,
            Some(Message::WorkbenchTaskSchedulerPageChanged(Some(
                WorkbenchTaskSchedulerPage::Modes
            ))),
        ),
        item(
            app.i18n.__("识矩剪辑"),
            Icon::Scissors,
            can_select_skill.then_some(Message::SelectVideoEditorSkill),
        ),
        item(
            app.i18n.__("应用开发"),
            Icon::Code,
            can_select_skill.then_some(Message::SelectAppDevelopmentSkill),
        ),
        item(
            app.i18n.__("应用管理"),
            Icon::Sliders,
            can_select_skill.then_some(Message::SelectAppManagementSkill),
        ),
        item(
            app.i18n.__("技能开发"),
            Icon::Code,
            can_select_skill.then_some(Message::SelectSkillDevelopmentSkill),
        ),
        item(
            app.i18n.__("技能管理"),
            Icon::Sliders,
            can_select_skill.then_some(Message::SelectSkillManagementSkill),
        ),
        shortcut_group_title(app.i18n.__("多模态")),
        media_actions(app.i18n),
    ]
    .spacing(3)
    .width(Length::Fill);

    scrollable(items)
        .height(Length::Shrink)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7)))
        .into()
}

fn media_actions(i18n: I18n) -> Element<'static, Message> {
    let actions = row![
        operation_item(i18n.__("生图"), Icon::Image, MediaOperation::ImageGenerate),
        operation_item(i18n.__("生视频"), Icon::ArrowRight, MediaOperation::VideoGenerate),
        operation_item(i18n.__("识图"), Icon::Eye, MediaOperation::ImageUnderstand),
    ]
    .extend(PROMPTS.into_iter().map(|(label, icon, prompt)| {
        media_action(i18n.__(label), icon, Message::MediaPromptSelected(i18n.__(prompt).into()))
            .width(MEDIA_ACTION_WIDTH)
            .into()
    }))
    .spacing(3);

    scrollable(actions)
        .width(Length::Fill)
        .height(Length::Shrink)
        .direction(Direction::Horizontal(Scrollbar::new().width(4).scroller_width(4).spacing(7)))
        .into()
}

fn operation_item(label: &str, icon: Icon, operation: MediaOperation) -> Element<'_, Message> {
    let default =
        media_action(label, icon, Message::MediaModelPicked { operation, selection: None });
    let chevron = super::icons::icon_svg(Icon::ChevronRight, 14.0).style(|theme: &Theme, _| {
        svg::Style { color: Some(super::styles::selector_chevron_color(theme, false)) }
    });
    let picker = button(chevron)
        .padding([8, 4])
        .style(|theme, status| styles::quick_message_button_style(theme, status, false))
        .on_press(Message::OpenMediaModelPicker(operation));
    row![default, picker].width(MEDIA_ACTION_WIDTH).align_y(Alignment::Center).into()
}

fn media_action(label: &str, icon: Icon, message: Message) -> button::Button<'_, Message> {
    let icon = super::icons::icon_svg(icon, 14.0).style(|theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(0.72)),
    });
    let label = text(label).size(11).center().wrapping(text::Wrapping::WordOrGlyph);
    let content = column![icon, label].align_x(Alignment::Center).spacing(3);
    button(container(content).center(Length::Fill))
        .width(Length::Fill)
        .height(MEDIA_ACTION_HEIGHT)
        .padding(4)
        .style(|theme, status| styles::quick_message_button_style(theme, status, false))
        .on_press(message)
}

pub fn model_label(operation: MediaOperation) -> Option<&'static str> {
    Some(match operation {
        MediaOperation::ImageGenerate => "生图模型",
        MediaOperation::VideoGenerate => "生视频模型",
        MediaOperation::ImageUnderstand => "识图模型",
        _ => return None,
    })
}

pub fn model_list(i18n: I18n, picker: MediaModelPicker<'_>, show_back: bool) -> Element<'_, Message> {
    let Some(title) = model_label(picker.operation) else {
        return column![].into();
    };
    let header =
        submenu_header(i18n.__(title), show_back.then_some(Message::BackFromMediaModelPicker));
    let auto = item(
        i18n.__("自动选择"),
        Icon::Sliders,
        Some(Message::MediaModelPicked { operation: picker.operation, selection: None }),
    );
    let status = |label| {
        container(text(i18n.__(label)).size(12).style(settings_muted_text_style)).padding([8, 10])
    };
    let list: Element<'_, Message> = match picker.catalog {
        MediaModelCatalog::Loading => column![].into(),
        MediaModelCatalog::Unauthorized => column![
            status("媒体模型选择需要网关鉴权，请检查 skey。"),
            item(
                i18n.__("打开网关连接设置"),
                Icon::Sliders,
                Some(Message::OpenMediaGatewaySettings),
            ),
        ]
        .into(),
        MediaModelCatalog::Failed(label) => status(label).into(),
        MediaModelCatalog::Ready([]) => status("没有支持当前操作的媒体模型").into(),
        MediaModelCatalog::Ready(models) => {
            let mut rows = column![].spacing(3).width(Length::Fill);
            for model in models {
                let provider = model
                    .deployment_id
                    .rsplit_once(':')
                    .map_or(model.deployment_id.as_str(), |(id, _)| id);
                let provider_name = if provider == "shiju" { i18n.__("识矩") } else { provider };
                let subtitle = format!("{provider_name} · {}", model.model_id);
                rows = rows.push(
                    button(
                        column![
                            text(&model.display_name)
                                .size(12)
                                .wrapping(text::Wrapping::WordOrGlyph),
                            text(subtitle)
                                .size(11)
                                .wrapping(text::Wrapping::WordOrGlyph)
                                .style(settings_muted_text_style),
                        ]
                        .spacing(3)
                        .width(Length::Fill),
                    )
                    .padding([8, 10])
                    .width(Length::Fill)
                    .style(|theme, status| styles::quick_message_button_style(theme, status, false))
                    .on_press(Message::MediaModelPicked {
                        operation: picker.operation,
                        selection: Some(MediaModelSelection {
                            operation: picker.operation,
                            deployment_id: model.deployment_id.clone(),
                            model_id: model.model_id.clone(),
                        }),
                    }),
                );
            }
            container(shortcut_menu_items(rows, models.len())).max_height(224).into()
        }
    };
    column![header, auto, list].spacing(5).width(Length::Fill).into()
}

pub(super) fn submenu_header(title: &str, back: Option<Message>) -> Element<'_, Message> {
    let mut header = row![].spacing(7).align_y(Alignment::Center);
    if let Some(back) = back {
        header = header.push(
            button(super::icons::icon_svg(Icon::ChevronLeft, 13.0))
                .padding([6, 8])
                .style(|theme, status| styles::quick_message_button_style(theme, status, false))
                .on_press(back),
        );
    }
    header.push(text(title).size(13).font(super::styles::selector_label_font())).into()
}

fn item(label: &str, icon: Icon, message: Option<Message>) -> Element<'_, Message> {
    shortcut_item(label, None, icon, message)
}

pub(super) fn shortcut_item<'a>(
    label: &'a str,
    description: Option<String>,
    icon: Icon,
    message: Option<Message>,
) -> Element<'a, Message> {
    let enabled = message.is_some();
    let icon = super::icons::icon_svg(icon, 14.0).style(move |theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(if enabled { 0.72 } else { 0.38 })),
    });
    let label = text(label).size(12).width(Length::Fill);
    let content: Element<'_, Message> = match description {
        Some(description) => column![
            label,
            text(description)
                .size(11)
                .wrapping(text::Wrapping::WordOrGlyph)
                .style(settings_muted_text_style),
        ]
        .spacing(3)
        .width(Length::Fill)
        .into(),
        None => label.into(),
    };

    button(row![icon, content].spacing(8).align_y(Alignment::Center))
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |theme, status| {
            let mut style = styles::quick_message_button_style(theme, status, false);
            if !enabled {
                style.text_color = theme.palette().text.scale_alpha(0.45);
            }
            style
        })
        .on_press_maybe(message)
        .into()
}
