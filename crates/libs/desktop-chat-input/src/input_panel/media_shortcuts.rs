use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_session::message::chat::input::popovers::WorkbenchTaskSchedulerPage;
use desktop_session::message::chat::selection::KnowledgeMessage;
use desktop_skill_hub::skill_hub::LoadState;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, settings_muted_text_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, row, scrollable, svg, text};
use iced::{Alignment, Border, Color, Element, Length, Theme};
use vw_api_media::{MediaModel, MediaModelSelection, MediaOperation};

use super::quick_message::Message;
use super::quick_messages::{
    QuickInput, shortcut_dropdown_trigger, shortcut_group_title, shortcut_menu,
    shortcut_menu_items, shortcut_menu_with_width,
};
use super::quick_styles as styles;

const ACTION_TILE_COLUMNS: usize = 4;
const ACTION_TILE_HEIGHT: f32 = 72.0;
const ACTION_TILE_SPACING: f32 = 3.0;
const OPERATIONS_MENU_WIDTH: f32 = 400.0;

const BLUE_BADGE: (Color, Color) = (Color::from_rgb8(29, 88, 153), Color::from_rgb8(143, 197, 255));
const TEAL_BADGE: (Color, Color) = (Color::from_rgb8(20, 104, 92), Color::from_rgb8(117, 218, 197));
const AMBER_BADGE: (Color, Color) =
    (Color::from_rgb8(138, 76, 20), Color::from_rgb8(246, 188, 119));
const ROSE_BADGE: (Color, Color) = (Color::from_rgb8(155, 54, 87), Color::from_rgb8(246, 156, 184));
const VIOLET_BADGE: (Color, Color) =
    (Color::from_rgb8(103, 66, 165), Color::from_rgb8(202, 172, 255));

#[derive(Clone, Copy)]
pub struct MediaModelPicker<'a> {
    pub operation: MediaOperation,
    pub catalog: MediaModelCatalog<'a>,
}

#[derive(Clone, Copy)]
pub enum MediaModelCatalog<'a> {
    Loading,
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
    if app.knowledge_open {
        return shortcut_menu(trigger, knowledge_list(app), close);
    }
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
    let query = app.search_query();
    let matches = |label: &str| query.is_empty() || label.to_lowercase().contains(&query);
    let media_actions = [
        ("生图", MediaOperation::ImageGenerate),
        ("改图", MediaOperation::ImageEdit),
        ("识图", MediaOperation::ImageUnderstand),
        ("生视频", MediaOperation::VideoGenerate),
        ("理解视频", MediaOperation::VideoUnderstand),
        ("生语音", MediaOperation::SpeechSynthesize),
        ("识语音", MediaOperation::AudioTranscribe),
    ];
    let media = media_actions
        .into_iter()
        .filter_map(|(label, operation)| {
            let label = app.i18n.__(label);
            matches(label).then(|| media_tile(label, operation))
        })
        .collect::<Vec<_>>();

    let mut ability_count = 0_usize;
    let mut abilities = Vec::new();
    let mut add = |label: &'static str, icon, colors, message| {
        ability_count += 1;
        let label = app.i18n.__(label);
        if matches(label) {
            abilities.push(action_tile(label, icon, colors, message));
        }
    };
    add("电脑操控", Icon::Cursor, BLUE_BADGE, Some(Message::SelectComputerControl));
    add(
        "工作台任务调度",
        Icon::Calendar,
        AMBER_BADGE,
        Some(Message::WorkbenchTaskSchedulerPageChanged(Some(WorkbenchTaskSchedulerPage::Modes))),
    );
    if desktop_ui_controls::shiju_cloud_enabled() {
        add(
            "识矩剪辑",
            Icon::Scissors,
            ROSE_BADGE,
            can_select_skill.then_some(Message::SelectVideoEditorSkill),
        );
        add(
            "识矩知识库",
            Icon::Journals,
            BLUE_BADGE,
            can_select_skill.then_some(Message::SelectKnowledgeBaseSkill),
        );
        add(
            "应用开发",
            Icon::Code,
            TEAL_BADGE,
            can_select_skill.then_some(Message::SelectAppDevelopmentSkill),
        );
        add(
            "应用管理",
            Icon::Grid1x2,
            TEAL_BADGE,
            can_select_skill.then_some(Message::SelectAppManagementSkill),
        );
        add(
            "技能开发",
            Icon::Braces,
            VIOLET_BADGE,
            can_select_skill.then_some(Message::SelectSkillDevelopmentSkill),
        );
        add(
            "技能管理",
            Icon::Box,
            VIOLET_BADGE,
            can_select_skill.then_some(Message::SelectSkillManagementSkill),
        );
    }
    let bundled_actions = [
        ("创建计划", Icon::PencilSquare, BLUE_BADGE, Message::CreateTaskPlan),
        ("执行计划", Icon::Play, TEAL_BADGE, Message::RunTaskPlan),
        ("Git 中文提交", Icon::GitBranch, AMBER_BADGE, Message::GitCommitChinese),
        ("Git 英文提交", Icon::GitBranch, VIOLET_BADGE, Message::GitCommitEnglish),
    ];
    let rows = media_actions.len().div_ceil(ACTION_TILE_COLUMNS)
        + ability_count.div_ceil(ACTION_TILE_COLUMNS)
        + (bundled_actions.len() + 3).div_ceil(ACTION_TILE_COLUMNS);
    let mut bundled_skills = bundled_actions
        .into_iter()
        .filter_map(|(label, icon, colors, message)| {
            let label = app.i18n.__(label);
            matches(label).then(|| action_tile(label, icon, colors, Some(message)))
        })
        .collect::<Vec<_>>();
    let knowledge_label = app.i18n.__("本地知识库");
    if matches(knowledge_label) {
        bundled_skills.push(action_tile(
            knowledge_label,
            Icon::Journals,
            BLUE_BADGE,
            Some(Message::Knowledge(KnowledgeMessage::Open)),
        ));
    }
    let memo_label = app.i18n.__("新建备忘录");
    if matches(memo_label) {
        bundled_skills.push(action_tile(
            memo_label,
            Icon::PencilSquare,
            TEAL_BADGE,
            Some(Message::SelectMemoCreate),
        ));
    }
    let sticky_label = app.i18n.__("新建便签");
    if matches(sticky_label) || matches("便笺") {
        bundled_skills.push(action_tile(
            sticky_label,
            Icon::Sticky,
            AMBER_BADGE,
            Some(Message::SelectStickyCreate),
        ));
    }
    if !query.is_empty() {
        abilities.append(&mut bundled_skills);
    }

    let header = app.search_header(shortcut_group_title(app.i18n.__("多模态")));
    let mut items = column![].spacing(ACTION_TILE_SPACING).width(Length::Fill);
    if media.is_empty() && abilities.is_empty() {
        items = items.push(app.no_matches());
    }
    if !media.is_empty() {
        items = items.push(tile_grid(media));
    }
    if !abilities.is_empty() {
        items = items.push(shortcut_group_title(app.i18n.__("能力"))).push(tile_grid(abilities));
    }
    if !bundled_skills.is_empty() {
        items = items.push(tile_grid(bundled_skills));
    }
    // Reserve all original tile rows plus the abilities heading, even for zero matches.
    let results = scrollable(items)
        .height(rows as f32 * (ACTION_TILE_HEIGHT + ACTION_TILE_SPACING) + 26.0)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(7)));
    column![header, results].spacing(ACTION_TILE_SPACING).into()
}

fn knowledge_list(app: QuickInput<'_>) -> Element<'_, Message> {
    let i18n = app.i18n;
    let header = submenu_header(
        i18n.__("本地知识库"),
        Some(Message::Knowledge(KnowledgeMessage::Close)),
    );
    let state = app.tool_selector.map(|selector| &selector.knowledge);
    let entries = state.map_or_else(Vec::new, |state| state.visible());
    let loading = state.is_none_or(|state| state.refreshing());
    let failed = state.is_some_and(|state| state.refresh_failed);
    let mut rows = column![].spacing(3);
    if loading || failed || entries.is_empty() {
        let label = if loading {
            "加载中…"
        } else if failed {
            "知识库列表加载失败"
        } else {
            "暂无知识库"
        };
        rows = rows.push(text(i18n.__(label)).size(12).style(settings_muted_text_style));
    }
    let count = entries.len();
    for entry in entries {
        let selected = state.is_some_and(|state| state.is_selected(&entry.id));
        rows = rows.push(item(
            &entry.name,
            if selected { Icon::Check } else { Icon::Journals },
            Some(Message::Knowledge(KnowledgeMessage::Toggle(entry.id.clone()))),
        ));
    }
    let mut menu = column![header, container(shortcut_menu_items(rows, count)).max_height(224)]
        .spacing(5)
        .width(Length::Fill);
    if failed {
        menu = menu.push(item(
            i18n.__("重试"),
            Icon::Journals,
            Some(Message::Knowledge(KnowledgeMessage::Refresh)),
        ));
    }
    if state.is_some_and(|state| !state.snapshot().is_empty()) {
        menu = menu.push(item(
            i18n.__("清空"),
            Icon::X,
            Some(Message::Knowledge(KnowledgeMessage::Clear)),
        ));
    }
    menu.push(item(
        i18n.__("管理"),
        Icon::Gear,
        Some(Message::Knowledge(KnowledgeMessage::Manage)),
    ))
    .push(
        button(text(i18n.__("确定")).size(13))
            .width(Length::Fill)
            .padding([8, 12])
            .style(primary_action_btn_style)
            .on_press_maybe(
                state
                    .is_some_and(|state| state.can_confirm())
                    .then_some(Message::Knowledge(KnowledgeMessage::Confirm)),
            ),
    )
    .into()
}

fn tile_grid(tiles: Vec<Element<'static, Message>>) -> Element<'static, Message> {
    let mut grid = column![].spacing(ACTION_TILE_SPACING).width(Length::Fill);
    let mut tiles = tiles.into_iter();
    while tiles.len() > 0 {
        let mut line = row![].spacing(ACTION_TILE_SPACING);
        for _ in 0..ACTION_TILE_COLUMNS {
            line =
                line.push(tiles.next().unwrap_or_else(|| Space::new().width(Length::Fill).into()));
        }
        grid = grid.push(line);
    }
    grid.into()
}

fn media_tile(label: &'static str, operation: MediaOperation) -> Element<'static, Message> {
    let content = column![
        media_operation_badge(operation),
        text(label).size(13).center().wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(4)
    .align_x(Alignment::Center);
    button(container(content).center(Length::Fill))
        .width(Length::Fill)
        .height(ACTION_TILE_HEIGHT)
        .padding(4)
        .style(|theme, status| styles::quick_message_button_style(theme, status, false))
        .on_press(Message::OpenMediaModelPicker(operation))
        .into()
}

pub fn media_operation_badge<'a, M: 'a>(operation: MediaOperation) -> Element<'a, M> {
    let (icon, colors) = match operation {
        MediaOperation::ImageGenerate => (Icon::Image, BLUE_BADGE),
        MediaOperation::ImageEdit => (Icon::PencilSquare, BLUE_BADGE),
        MediaOperation::ImageUnderstand => (Icon::Eye, BLUE_BADGE),
        MediaOperation::VideoGenerate => (Icon::CameraVideo, TEAL_BADGE),
        MediaOperation::VideoUnderstand => (Icon::Film, TEAL_BADGE),
        MediaOperation::SpeechSynthesize => (Icon::Soundwave, AMBER_BADGE),
        MediaOperation::AudioTranscribe => (Icon::Microphone, AMBER_BADGE),
    };
    action_badge(icon, colors, true)
}

fn action_badge<'a, M: 'a>(
    icon: Icon,
    (light, dark): (Color, Color),
    enabled: bool,
) -> Element<'a, M> {
    let color = move |theme: &Theme| {
        let color = if theme.extended_palette().is_dark { dark } else { light };
        color.scale_alpha(if enabled { 1.0 } else { 0.38 })
    };
    container(
        super::icons::icon_svg(icon, 15.0)
            .style(move |theme: &Theme, _| svg::Style { color: Some(color(theme)) }),
    )
    .center(28)
    .style(move |theme| container::Style {
        background: Some(color(theme).scale_alpha(0.12).into()),
        border: Border { radius: 8.0.into(), ..Border::default() },
        ..Default::default()
    })
    .into()
}

fn action_tile(
    label: &str,
    icon: Icon,
    colors: (Color, Color),
    message: Option<Message>,
) -> Element<'_, Message> {
    let enabled = message.is_some();
    let label = text(label).size(11).center().wrapping(text::Wrapping::WordOrGlyph);
    let content =
        column![action_badge(icon, colors, enabled), label].spacing(4).align_x(Alignment::Center);
    button(container(content).center(Length::Fill))
        .width(Length::Fill)
        .height(ACTION_TILE_HEIGHT)
        .padding(4)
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

pub fn model_label(operation: MediaOperation) -> Option<&'static str> {
    Some(match operation {
        MediaOperation::ImageGenerate => "生图模型",
        MediaOperation::VideoGenerate => "生视频模型",
        MediaOperation::ImageUnderstand => "识图模型",
        MediaOperation::SpeechSynthesize => "语音合成模型",
        MediaOperation::VideoUnderstand => "视频理解模型",
        MediaOperation::AudioTranscribe => "语音转写模型",
        MediaOperation::ImageEdit => "改图模型",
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
        MediaModelCatalog::Failed(label) => status(label).into(),
        MediaModelCatalog::Ready([]) => status("没有支持当前操作的媒体模型").into(),
        MediaModelCatalog::Ready(models) => {
            let mut rows = column![].spacing(3).width(Length::Fill);
            for model in models {
                let provider = model
                    .deployment_id
                    .rsplit_once(':')
                    .map_or(model.deployment_id.as_str(), |(id, _)| id);
                if !desktop_settings_providers::provider_state::provider_visible(provider) {
                    continue;
                }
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

pub(super) fn submenu_header<'a, M: Clone + 'a>(title: &'a str, back: Option<M>) -> Element<'a, M> {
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

pub(super) fn shortcut_item<'a, M: Clone + 'a>(
    label: &'a str,
    description: Option<String>,
    icon: Icon,
    message: Option<M>,
) -> Element<'a, M> {
    let enabled = message.is_some();
    let icon = super::icons::icon_svg(icon, 14.0).style(move |theme: &Theme, _| svg::Style {
        color: Some(theme.palette().text.scale_alpha(if enabled { 0.72 } else { 0.38 })),
    });
    let label = text(label).size(12).width(Length::Fill);
    let content: Element<'_, M> = match description {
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
