use std::collections::HashSet;

use iced::widget::tooltip::{Position, Tooltip};
use iced::widget::{Space, button, column, container, row, scrollable, svg, text};
use iced::{Alignment, Background, Color, Element, Length, Point, Theme};

use desktop_assets::assets::{self, Icon};
use desktop_ui_controls::overlays::{PointBelowOverlay, SideOverlay};
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_svg, round_icon_btn_style, rounded_action_btn_style, settings_muted_text_style,
    settings_panel_style,
};
use desktop_ui_controls::{right_click_area::RightClickArea, single_line_label::SingleLineLabel};

use self::events as message;
use session_info as session;

use crate::project_order::view::{
    DragEvent, DragView, SectionDropZoneSpec, row_drag_source, section_drop_zone, with_handle,
};

use super::super::row_styles::{is_dark_theme, tooltip_bubble};
use super::super::utils::mix_color;
use super::custom_sections::{
    CustomSection, CustomSectionDragState, CustomSectionItemKind, CustomSectionMenuKey,
    CustomSectionSortMode, CustomSectionsCatalog, NewSessionPlacement, SECTION_HEADER_DROP_PREFIX,
    SPACE_GROUP_PINNED_KEY,
};
use super::session_actions::{Action, Delay, FollowUp, Placement, Presets};
use super::new_session::new_session_button;
use super::projects_list::title_tooltip;
use super::session_row::{SessionRowDetails, SessionRowStatus, session_row};
use super::task_status_group::{
    CustomSectionHeaderSpec, TaskGroupKey, TaskStatusGroup, custom_section_group_header,
    partition_unified_task_groups_sorted_with_status_orders,
};

const MENU_PIN_SVG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/icons/bootstrap/pin-angle.svg"
));
const MENU_PINNED_SVG: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/icons/bootstrap/pin-angle-fill.svg"
));
const MENU_SHARE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path fill-rule="evenodd" d="M3.5 6a.5.5 0 0 0-.5.5v8a.5.5 0 0 0 .5.5h9a.5.5 0 0 0 .5-.5v-8a.5.5 0 0 0-.5-.5h-2a.5.5 0 0 1 0-1h2A1.5 1.5 0 0 1 14 6.5v8a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 14.5v-8A1.5 1.5 0 0 1 3.5 5h2a.5.5 0 0 1 0 1z"/><path fill-rule="evenodd" d="M7.646.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1-.708.708L8.5 1.707V10.5a.5.5 0 0 1-1 0V1.707L5.354 3.854a.5.5 0 1 1-.708-.708z"/></svg>"#;
const MENU_FOLDER_MOVE_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M.5 3l.04.87a2 2 0 0 0-.342 1.311l.637 7A2 2 0 0 0 2.826 14H9.5a.5.5 0 0 0 0-1H2.826a1 1 0 0 1-.995-.91l-.637-7A1 1 0 0 1 2.19 4h11.62a1 1 0 0 1 .996 1.09L14.54 8a.5.5 0 0 0 .996.09l.265-2.91A2 2 0 0 0 13.81 3H9.828a2 2 0 0 1-1.414-.586l-.828-.828A2 2 0 0 0 6.172 1H2.5a2 2 0 0 0-2 2"/><path fill-rule="evenodd" d="M11.146 9.146a.5.5 0 0 1 .708 0l2 2a.5.5 0 0 1 0 .708l-2 2a.5.5 0 0 1-.708-.708L12.293 12H8.5a.5.5 0 0 1 0-1h3.793l-1.147-1.146a.5.5 0 0 1 0-.708"/></svg>"#;
const MENU_FORK_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path fill-rule="evenodd" d="M11 2.5a.5.5 0 0 1 .5-.5h3a.5.5 0 0 1 .5.5v3a.5.5 0 0 1-1 0V3.707l-3.646 3.647A1.5 1.5 0 0 1 9.293 7.8H2.5a.5.5 0 0 1 0-1h6.793a.5.5 0 0 0 .353-.146L13.293 3H11.5a.5.5 0 0 1-.5-.5m0 11a.5.5 0 0 0 .5.5h3a.5.5 0 0 0 .5-.5v-3a.5.5 0 0 0-1 0v1.793L10.354 8.646A1.5 1.5 0 0 0 9.293 8.2H6.5a.5.5 0 0 0 0 1h2.793a.5.5 0 0 1 .353.146L13.293 13H11.5a.5.5 0 0 0-.5.5"/></svg>"#;
const MENU_NEW_WINDOW_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M2.5 2A1.5 1.5 0 0 0 1 3.5v8A1.5 1.5 0 0 0 2.5 13H9a.5.5 0 0 0 0-1H2.5a.5.5 0 0 1-.5-.5V6h12v2.5a.5.5 0 0 0 1 0v-5A1.5 1.5 0 0 0 13.5 2zM2 5V3.5a.5.5 0 0 1 .5-.5h11a.5.5 0 0 1 .5.5V5z"/><path d="M12.5 10a.5.5 0 0 1 .5.5V12h1.5a.5.5 0 0 1 0 1H13v1.5a.5.5 0 0 1-1 0V13h-1.5a.5.5 0 0 1 0-1H12v-1.5a.5.5 0 0 1 .5-.5"/></svg>"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMenuProjectTarget {
    pub path: String,
    pub label: String,
    pub is_current: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionForkMode {
    Local,
    NewWorktree,
}

pub struct SessionMenuSpec<'a> {
    pub project_id: String,
    pub session_id: String,
    pub directory: String,
    pub pinned: bool,
    pub unread: bool,
    pub projects: Vec<SessionMenuProjectTarget>,
    pub follow_up: FollowUp,
    pub presets: Presets,
    pub compact: Option<bool>,
    pub custom_sections: &'a [CustomSection],
    pub current_section_id: Option<&'a str>,
}

fn icon_action_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = round_icon_btn_style(theme, status);
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);

    style.border.radius = 12.0.into();

    if !is_dark {
        style.background = Some(Background::Color(match status {
            iced::widget::button::Status::Hovered => {
                mix_color(Color::from_rgba8(252, 253, 255, 1.0), palette.primary.base.color, 0.08)
            }
            iced::widget::button::Status::Pressed => palette.primary.base.color.scale_alpha(0.12),
            _ => Color::from_rgba8(252, 253, 255, 0.94),
        }));
        style.border.color = match status {
            iced::widget::button::Status::Hovered => palette.primary.base.color.scale_alpha(0.28),
            iced::widget::button::Status::Pressed => palette.primary.base.color.scale_alpha(0.36),
            _ => Color::from_rgba8(222, 227, 235, 0.98),
        };
        style.shadow = match status {
            iced::widget::button::Status::Hovered => iced::Shadow {
                color: palette.primary.base.color.scale_alpha(0.10),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 18.0,
            },
            iced::widget::button::Status::Pressed => iced::Shadow {
                color: palette.primary.base.color.scale_alpha(0.12),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            _ => iced::Shadow {
                color: Color::BLACK.scale_alpha(0.035),
                offset: iced::Vector::new(0.0, 4.0),
                blur_radius: 10.0,
            },
        };
    }

    style
}

fn outline_panel_button_style(
    theme: &Theme,
    active: bool,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let palette = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let active_bg = if is_dark {
        palette.primary.base.color.scale_alpha(0.14)
    } else {
        palette.primary.base.color.scale_alpha(0.08)
    };
    let background = match status {
        iced::widget::button::Status::Hovered => {
            if is_dark {
                palette.background.weak.color.scale_alpha(0.84)
            } else {
                Color::from_rgba8(243, 246, 249, 1.0)
            }
        }
        iced::widget::button::Status::Pressed => {
            palette.background.strong.color.scale_alpha(if is_dark { 0.84 } else { 0.42 })
        }
        _ => {
            if active {
                active_bg
            } else {
                Color::TRANSPARENT
            }
        }
    };
    let border_color = if active {
        palette.primary.base.color.scale_alpha(if is_dark { 0.72 } else { 0.40 })
    } else if is_dark {
        palette.background.strong.color.scale_alpha(0.72)
    } else {
        Color::from_rgba8(224, 228, 236, 0.98)
    };

    iced::widget::button::Style {
        background: Some(Background::Color(background)),
        text_color: if active { palette.primary.base.color } else { theme.palette().text },
        border: iced::Border { radius: 10.0.into(), width: 1.0, color: border_color },
        shadow: if active {
            iced::Shadow {
                color: palette.primary.base.color.scale_alpha(if is_dark { 0.16 } else { 0.08 }),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 18.0,
            }
        } else {
            iced::Shadow::default()
        },
        ..Default::default()
    }
}

fn session_menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let p = theme.extended_palette();
    let is_dark = is_dark_theme(theme);
    let bg = match status {
        iced::widget::button::Status::Hovered => {
            if is_dark {
                p.background.weak.color.scale_alpha(0.74)
            } else {
                Color::WHITE.scale_alpha(0.92)
            }
        }
        iced::widget::button::Status::Pressed => {
            p.background.strong.color.scale_alpha(if is_dark { 0.82 } else { 0.28 })
        }
        _ => Color::TRANSPARENT,
    };
    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: theme.palette().text,
        border: iced::Border {
            radius: 10.0.into(),
            width: if matches!(status, iced::widget::button::Status::Hovered) { 1.0 } else { 0.0 },
            color: p.background.strong.color.scale_alpha(0.42),
        },
        ..Default::default()
    }
}

fn menu_separator_style(theme: &Theme) -> container::Style {
    let p = theme.extended_palette();
    container::Style { background: Some(p.background.strong.color.into()), ..Default::default() }
}

fn floating_menu_panel_style(theme: &Theme) -> container::Style {
    let mut style = settings_panel_style(theme);
    style.border.radius = 16.0.into();
    style
}

fn task_pool_icon_style(
    theme: &Theme,
    _status: iced::widget::svg::Status,
) -> iced::widget::svg::Style {
    iced::widget::svg::Style { color: Some(theme.palette().text) }
}

fn task_pool_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = rounded_action_btn_style(theme, status);
    style.border.radius = 14.0.into();
    style
}

fn load_more_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let mut style = outline_panel_button_style(theme, false, status);
    style.border.width = 0.0;
    style.border.color = Color::TRANSPARENT;
    style
}

fn project_panel_title(
    path: &str,
    recent_projects: &[String],
    recent_project_edits: &[String],
) -> String {
    recent_projects
        .iter()
        .position(|p| p == path)
        .and_then(|i| recent_project_edits.get(i).cloned())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| path.to_string())
}

pub fn session_menu_button<'a>(label: &str, msg: Message) -> Element<'a, Message> {
    let label = label.to_string();
    button(container(text(label).size(12)).width(Length::Fill).padding([2, 6]))
        .on_press(msg)
        .style(session_menu_button_style)
        .width(Length::Fill)
        .into()
}

fn session_menu_item_style(
    enabled: bool,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style + Copy {
    move |theme, status| {
        if !enabled {
            return iced::widget::button::Style {
                background: Some(Background::Color(Color::TRANSPARENT)),
                text_color: theme.palette().text.scale_alpha(0.38),
                border: iced::Border { radius: 10.0.into(), ..Default::default() },
                ..Default::default()
            };
        }
        session_menu_button_style(theme, status)
    }
}

fn session_menu_icon_cell<'a>(handle: svg::Handle, enabled: bool) -> Element<'a, Message> {
    container(svg(handle).width(Length::Fixed(14.0)).height(Length::Fixed(14.0)).style(
        move |theme: &Theme, _| svg::Style {
            color: Some(theme.palette().text.scale_alpha(if enabled { 0.88 } else { 0.36 })),
        },
    ))
    .width(Length::Fixed(18.0))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .into()
}

fn session_menu_icon_row<'a>(
    icon: Option<svg::Handle>,
    label: String,
    shortcut: Option<&'static str>,
    trailing_icon: Option<svg::Handle>,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let enabled = msg.is_some();
    let mut line = row![].spacing(10).align_y(Alignment::Center).width(Length::Fill);
    if let Some(handle) = icon {
        line = line.push(session_menu_icon_cell(handle, enabled));
    }
    line = line.push(
        container(SingleLineLabel::new(label, 13.0)).width(Length::Fill).align_y(Alignment::Center),
    );
    if let Some(hint) = shortcut {
        line = line.push(text(hint).size(11).style(settings_muted_text_style));
    }
    if let Some(trailing) = trailing_icon {
        line =
            line.push(svg(trailing).width(Length::Fixed(12.0)).height(Length::Fixed(12.0)).style(
                move |theme: &Theme, _| svg::Style {
                    color: Some(theme.palette().text.scale_alpha(if enabled {
                        0.68
                    } else {
                        0.36
                    })),
                },
            ));
    }
    button(container(line).width(Length::Fill).padding([4, 7]))
        .on_press_maybe(msg)
        .style(session_menu_item_style(enabled))
        .width(Length::Fill)
        .into()
}

fn session_submenu_trigger<'a>(
    icon: svg::Handle,
    label: &str,
    enabled: bool,
) -> Element<'a, Message> {
    let line = row![
        session_menu_icon_cell(icon, enabled),
        text(label.to_owned()).size(13),
        Space::new().width(Length::Fill),
        svg(assets::get_icon(Icon::ChevronRight))
            .width(Length::Fixed(12.0))
            .height(Length::Fixed(12.0))
            .style(move |theme: &Theme, _| svg::Style {
                color: Some(theme.palette().text.scale_alpha(if enabled { 0.68 } else { 0.36 })),
            }),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    button(container(line).width(Length::Fill).padding([4, 7]))
        .style(session_menu_item_style(enabled))
        .width(Length::Fill)
        .into()
}

pub fn build_session_menu<'a>(i18n: desktop_i18n::I18n, id: String) -> Element<'a, Message> {
    build_session_menu_with_sections(i18n, String::new(), id, &[], None)
}

pub fn build_session_menu_with_sections<'a>(
    i18n: desktop_i18n::I18n,
    project_id: String,
    id: String,
    custom_sections: &[CustomSection],
    current_section_id: Option<&str>,
) -> Element<'a, Message> {
    build_session_menu_with_spec(
        i18n,
        SessionMenuSpec {
            project_id,
            session_id: id,
            directory: String::new(),
            pinned: false,
            unread: false,
            projects: Vec::new(),
            follow_up: FollowUp::default(),
            presets: Presets::default(),
            compact: None,
            custom_sections,
            current_section_id,
        },
    )
}

pub fn build_session_menu_with_spec<'a>(
    i18n: desktop_i18n::I18n,
    spec: SessionMenuSpec<'_>,
) -> Element<'a, Message> {
    let separator = || -> Element<'a, Message> {
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(menu_separator_style)
            .into()
    };

    let id = &spec.session_id;
    let action = |icon, label: &str, event| {
        session_menu_icon_row(
            Some(assets::get_icon(icon)),
            label.to_owned(),
            None,
            None,
            Some(Message::SessionAction(event)),
        )
    };
    let project = spec
        .projects
        .iter()
        .find(|target| target.is_current)
        .map(|target| target.path.clone())
        .unwrap_or_else(|| spec.directory.clone());

    let mut first =
        column![action(Icon::Search, i18n.__("会话内查找"), Action::Find(id.clone())),].spacing(3);
    if let Some(enabled) = spec.compact {
        first = first.push(session_menu_icon_row(
            Some(assets::get_icon(Icon::Arrows)),
            i18n.__("压缩当前会话").to_owned(),
            None,
            None,
            enabled.then(|| {
                Message::SessionAction(Action::Compact(id.clone(), spec.directory.clone()))
            }),
        ));
    }
    if !project.is_empty() {
        first = first.push(action(
            Icon::Plus,
            i18n.__("在本项目新建会话"),
            Action::NewChat(project.clone()),
        ));
    }
    let mut later = column![].spacing(3);
    let wake_label = match spec.follow_up.placement {
        Placement::Active => None,
        Placement::Settled => Some(i18n.__("重新打开会话").to_owned()),
        Placement::Snoozed(until) => {
            let time = until
                .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms as i64))
                .map(|date| date.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string())
                .unwrap_or_else(|| i18n.__("无限期").to_owned());
            Some(format!("{}   {time}", i18n.__("立即唤醒")))
        }
    };
    if let Some(label) = wake_label {
        later = later.push(action(Icon::ArrowCounterClockwise, &label, Action::Wake(id.clone())));
    }
    if spec.follow_up.placement != Placement::Settled {
        later = later.push(action(
            Icon::CheckCircle,
            i18n.__("标记为已办结"),
            Action::Settle(id.clone()),
        ));
    }
    let now = chrono::Local::now();
    let [short, long] = spec.presets.hours;
    let hours =
        |h: u16| i18n.format("%u 小时后", &[u64::from(h).into()]).expect("valid hours template");
    let mut options = column![].spacing(3);
    for (label, delay) in [
        (hours(short), Delay::Minutes(u32::from(short) * 60)),
        (hours(long), Delay::Minutes(u32::from(long) * 60)),
        (i18n.__("今晚").to_string(), Delay::Evening),
        (i18n.__("明天").to_string(), Delay::Tomorrow),
        (i18n.__("下周一").to_string(), Delay::NextWeek),
    ] {
        if let Some(ms) = delay.deadline(now, spec.presets)
            && let Some(date) = chrono::DateTime::from_timestamp_millis(ms as i64)
        {
            let time = date.with_timezone(&chrono::Local).format("%m-%d %H:%M");
            options = options.push(action(
                Icon::Clock,
                &format!("{label}   {time}"),
                Action::Snooze(id.clone(), Some(delay)),
            ));
        }
    }
    let options = options
        .push(action(Icon::Clock, i18n.__("无限期"), Action::Snooze(id.clone(), None)))
        .push(separator())
        .push(action(Icon::Gear, i18n.__("自定义时间…"), Action::Custom(id.clone())));
    later = later.push(
        SideOverlay::new(
            session_submenu_trigger(assets::get_icon(Icon::Clock), i18n.__("稍后处理"), true),
            container(options)
                .padding([7, 8])
                .width(Length::Fixed(235.0))
                .style(floating_menu_panel_style),
        )
        .hover_and_click()
        .gap(6.0),
    );
    let auto = spec.follow_up.auto_settle;
    later = later.push(action(
        if auto { Icon::CheckSquare } else { Icon::Clock },
        if auto { i18n.__("关闭自动办结") } else { i18n.__("闲置 7 天后自动办结") },
        Action::AutoSettle(id.clone(), !auto),
    ));

    let copy_submenu = container(
        column![
            action(Icon::Link, i18n.__("复制会话链接"), Action::CopyLink(id.clone())),
            action(Icon::Copy, i18n.__("复制会话 ID"), Action::CopyId(id.clone())),
            session_menu_icon_row(
                Some(assets::get_icon(Icon::GitBranch)),
                i18n.__("复制分支名").to_owned(),
                None,
                None,
                (!spec.directory.trim().is_empty())
                    .then(|| Message::SessionAction(Action::CopyBranch(spec.directory.clone()))),
            ),
            session_menu_icon_row(
                Some(assets::get_icon(Icon::Copy)),
                i18n.__("复制为 Markdown").to_owned(),
                Some("M"),
                None,
                Some(Message::CopySessionMarkdown {
                    session_id: spec.session_id.clone(),
                    directory: spec.directory.clone(),
                }),
            ),
            session_menu_icon_row(
                Some(assets::get_icon(Icon::Copy)),
                i18n.__("复制工作目录").to_owned(),
                Some("D"),
                None,
                (!spec.directory.trim().is_empty())
                    .then(|| Message::CopySessionDirectory(spec.directory.clone())),
            ),
        ]
        .spacing(3),
    )
    .padding([7, 8])
    .width(Length::Fixed(222.0))
    .style(floating_menu_panel_style);

    let copy_item: Element<'a, Message> = SideOverlay::new(
        session_submenu_trigger(assets::get_icon(Icon::Copy), i18n.__("复制"), true),
        copy_submenu,
    )
    .hover_and_click()
    .gap(6.0)
    .into();

    // 2. Move to project submenu
    let target_projects: Vec<&SessionMenuProjectTarget> =
        spec.projects.iter().filter(|p| !p.is_current).collect();
    let move_project_item: Element<'a, Message> = if target_projects.is_empty() {
        session_submenu_trigger(
            svg::Handle::from_memory(MENU_FOLDER_MOVE_SVG),
            i18n.__("移至项目"),
            false,
        )
    } else {
        let mut project_rows = column![].spacing(3);
        for target in &target_projects {
            project_rows = project_rows.push(session_menu_icon_row(
                None,
                target.label.clone(),
                None,
                None,
                Some(Message::MoveSessionToProject {
                    session_id: spec.session_id.clone(),
                    source_directory: spec.directory.clone(),
                    target_directory: target.path.clone(),
                }),
            ));
        }
        let body: Element<'a, Message> = if target_projects.len() > 8 {
            container(
                scrollable(container(project_rows).padding([0, 4]).width(Length::Fill))
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .width(Length::Fill),
            )
            .max_height(248.0)
            .into()
        } else {
            project_rows.into()
        };
        let move_project_submenu = container(body)
            .padding([7, 8])
            .width(Length::Fixed(216.0))
            .style(floating_menu_panel_style);
        SideOverlay::new(
            session_submenu_trigger(
                svg::Handle::from_memory(MENU_FOLDER_MOVE_SVG),
                i18n.__("移至项目"),
                true,
            ),
            move_project_submenu,
        )
        .hover_and_click()
        .gap(6.0)
        .into()
    };

    // 3. Move to section submenu
    let mut section_rows = column![].spacing(3);
    if !spec.custom_sections.is_empty() || spec.current_section_id.is_some() {
        let mut choices = column![].spacing(3);
        for sec in spec.custom_sections {
            let is_current = spec.current_section_id == Some(sec.id.as_str());
            let next = (!is_current).then(|| sec.id.clone());
            choices = choices.push(session_menu_icon_row(
                Some(assets::get_icon(Icon::ListUl)),
                sec.name.clone(),
                None,
                is_current.then(|| assets::get_icon(Icon::Check)),
                Some(Message::AssignSessionSection {
                    project_id: spec.project_id.clone(),
                    session_id: spec.session_id.clone(),
                    section_id: next,
                }),
            ));
        }
        let choices_el: Element<'a, Message> = if spec.custom_sections.len() > 6 {
            container(
                scrollable(container(choices).padding([0, 4]).width(Length::Fill))
                    .direction(iced::widget::scrollable::Direction::Vertical(
                        iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
                    ))
                    .width(Length::Fill),
            )
            .max_height(184.0)
            .into()
        } else {
            choices.into()
        };
        if !spec.custom_sections.is_empty() {
            section_rows = section_rows.push(choices_el);
        }
        if spec.current_section_id.is_some() {
            section_rows = section_rows.push(session_menu_icon_row(
                Some(assets::get_icon(Icon::X)),
                i18n.__("移出分区").to_owned(),
                None,
                None,
                Some(Message::AssignSessionSection {
                    project_id: spec.project_id.clone(),
                    session_id: spec.session_id.clone(),
                    section_id: None,
                }),
            ));
        }
        section_rows = section_rows.push(separator());
    }
    section_rows = section_rows.push(session_menu_icon_row(
        Some(assets::get_icon(Icon::Plus)),
        i18n.__("新建分区…").to_owned(),
        None,
        None,
        Some(Message::CreateCustomSectionForSession {
            project_id: spec.project_id.clone(),
            session_id: spec.session_id.clone(),
        }),
    ));
    let move_section_submenu = container(section_rows)
        .padding([7, 8])
        .width(Length::Fixed(186.0))
        .style(floating_menu_panel_style);
    let move_section_item: Element<'a, Message> = SideOverlay::new(
        session_submenu_trigger(assets::get_icon(Icon::ListUl), i18n.__("移至分区"), true),
        move_section_submenu,
    )
    .hover_and_click()
    .gap(6.0)
    .into();

    // 4. Fork submenu
    let fork_submenu = container(
        column![
            session_menu_icon_row(
                Some(assets::get_icon(Icon::Monitor)),
                i18n.__("创建聊天分支").to_owned(),
                None,
                None,
                Some(Message::ForkSession {
                    session_id: spec.session_id.clone(),
                    directory: spec.directory.clone(),
                    mode: SessionForkMode::Local,
                }),
            ),
            session_menu_icon_row(
                Some(svg::Handle::from_memory(MENU_FORK_SVG)),
                i18n.__("在新工作树中创建聊天分支").to_owned(),
                None,
                None,
                Some(Message::ForkSession {
                    session_id: spec.session_id.clone(),
                    directory: spec.directory.clone(),
                    mode: SessionForkMode::NewWorktree,
                }),
            ),
        ]
        .spacing(3),
    )
    .padding([7, 8])
    .width(Length::Fixed(234.0))
    .style(floating_menu_panel_style);
    let fork_item: Element<'a, Message> = SideOverlay::new(
        session_submenu_trigger(svg::Handle::from_memory(MENU_FORK_SVG), i18n.__("分叉"), true),
        fork_submenu,
    )
    .hover_and_click()
    .gap(6.0)
    .into();

    let pin_icon = if spec.pinned { MENU_PINNED_SVG } else { MENU_PIN_SVG };
    let pin_label = if spec.pinned { i18n.__("取消置顶") } else { i18n.__("置顶") };
    let unread_icon = if spec.unread { Icon::EyeSlash } else { Icon::Eye };
    let unread_label =
        if spec.unread { i18n.__("标记为已读") } else { i18n.__("标记为未读") };

    let content = column![
        first,
        session_menu_icon_row(
            Some(svg::Handle::from_memory(pin_icon)),
            pin_label.to_owned(),
            Some("P"),
            None,
            (!spec.project_id.trim().is_empty()).then(|| {
                Message::Project(message::ProjectMessage::SessionPinPressed(
                    spec.project_id.clone(),
                    spec.session_id.clone(),
                    !spec.pinned,
                ))
            }),
        ),
        later,
        separator(),
        session_menu_icon_row(
            Some(assets::get_icon(Icon::Pencil)),
            i18n.__("重命名").to_owned(),
            Some("R"),
            None,
            Some(Message::Project(message::ProjectMessage::SessionRenamePressed(
                spec.session_id.clone(),
            ))),
        ),
        action(Icon::ArrowRepeat, i18n.__("重新生成标题"), Action::Regenerate(id.clone())),
        session_menu_icon_row(
            Some(svg::Handle::from_memory(MENU_SHARE_SVG)),
            i18n.__("导出 Markdown").to_owned(),
            None,
            None,
            Some(Message::ShareSession {
                session_id: spec.session_id.clone(),
                directory: spec.directory.clone(),
            }),
        ),
        copy_item,
        separator(),
        session_menu_icon_row(
            Some(assets::get_icon(unread_icon)),
            unread_label.to_owned(),
            Some("U"),
            None,
            Some(Message::ToggleSessionUnread {
                session_id: spec.session_id.clone(),
                unread: !spec.unread,
            }),
        ),
        move_project_item,
        move_section_item,
        session_menu_icon_row(
            Some(assets::get_icon(Icon::Gear)),
            i18n.__("项目设置").to_owned(),
            None,
            None,
            (!project.is_empty())
                .then_some(Message::SessionAction(Action::ProjectSettings(project))),
        ),
        separator(),
        fork_item,
        separator(),
        session_menu_icon_row(
            Some(svg::Handle::from_memory(MENU_NEW_WINDOW_SVG)),
            i18n.__("在新窗口中打开").to_owned(),
            Some("W"),
            None,
            Some(Message::OpenSessionInNewWindow {
                session_id: spec.session_id.clone(),
                directory: spec.directory,
            }),
        ),
        separator(),
        session_menu_icon_row(
            Some(assets::get_icon(Icon::Archive)),
            i18n.__("归档").to_owned(),
            Some("A"),
            None,
            Some(Message::Project(message::ProjectMessage::SessionArchivePressed(
                spec.session_id.clone(),
            ))),
        ),
        session_menu_icon_row(
            Some(assets::get_icon(Icon::Trash)),
            i18n.__("删除").to_owned(),
            None,
            None,
            Some(Message::Project(message::ProjectMessage::SessionDeletePressed(spec.session_id,))),
        ),
    ]
    .spacing(3);

    container(scrollable(container(content).padding(iced::Padding::default().right(7))).direction(
        iced::widget::scrollable::Direction::Vertical(
            iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
        )))
        .max_height(576.0)
        .padding([8, 7])
        .style(floating_menu_panel_style)
        .width(Length::Fixed(242.0))
        .into()
}

pub fn build_project_tools_menu<'a>(
    i18n: desktop_i18n::I18n,
    path: String,
) -> Element<'a, Message> {
    let separator = || -> Element<'a, Message> {
        container(iced::widget::Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(menu_separator_style)
            .into()
    };

    let mut content = column![
        session_menu_button(
            i18n.__("编辑项目"),
            Message::Project(message::ProjectMessage::ProjectEditOpened(path.clone())),
        ),
        separator(),
        session_menu_button(
            i18n.__("复制项目目录路径"),
            Message::Project(message::ProjectMessage::ProjectCopyPathPressed(path.clone())),
        ),
    ]
    .spacing(4);
    if let Some(label) = desktop_i18n::file_manager::open_directory_label() {
        content = content.push(session_menu_button(
            i18n.__(label),
            Message::Project(message::ProjectMessage::RecentRevealPressed(path.clone())),
        ));
    }
    if !crate::projects::is_builtin_workspace_project(&path) {
        content = content.push(session_menu_button(
            i18n.__("移除项目"),
            Message::Project(message::ProjectMessage::RecentRemovePressed(path)),
        ));
    }

    container(content)
        .padding([6, 8])
        .style(floating_menu_panel_style)
        .width(Length::Fixed(174.0))
        .into()
}

pub fn project_sessions_header<'a>(
    i18n: desktop_i18n::I18n,
    title: String,
    path: String,
    clickable: bool,
    show_tools_menu: bool,
) -> Element<'a, Message> {
    let toggle_tools = message::ProjectMessage::ProjectToolsMenuToggled(path.clone());
    project_sessions_header_with_tools(
        i18n,
        title,
        path,
        clickable,
        Message::Project(toggle_tools),
        show_tools_menu,
        false,
    )
}

pub fn project_sessions_header_with_tools<'a>(
    i18n: desktop_i18n::I18n,
    title: String,
    path: String,
    clickable: bool,
    toggle_tools: Message,
    show_tools_menu: bool,
    refreshing: bool,
) -> Element<'a, Message> {
    let title_label = project_title_label(title);
    let title_label: Element<'a, Message> = if clickable {
        iced::widget::mouse_area(title_label)
            .on_press(Message::Project(message::ProjectMessage::OpenRecentPressed(path.clone())))
            .into()
    } else {
        title_label.into()
    };

    project_sessions_header_with_title(
        i18n,
        title_label,
        path,
        toggle_tools,
        show_tools_menu,
        refreshing,
        |message| message,
    )
}

pub fn project_title_label(title: String) -> SingleLineLabel {
    SingleLineLabel::new(title, 16.0)
        .overflow_tooltip(true)
        .font(iced::Font { weight: iced::font::Weight::Bold, ..Default::default() })
}

pub fn project_sessions_header_with_title<'a, M: Clone + 'a>(
    i18n: desktop_i18n::I18n,
    title: Element<'a, M>,
    path: String,
    toggle_tools: M,
    show_tools_menu: bool,
    refreshing: bool,
    map: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    let refresh_btn = Tooltip::new(
        button(
            container(icon_svg(Icon::ArrowRepeat, 12.0).style(icon_btn_svg_style))
                .width(Length::Fixed(26.0))
                .height(Length::Fixed(26.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press(Message::Project(message::ProjectMessage::ProjectLoadSessions(path.clone())))
        .padding(0)
        .style(move |theme, status| {
            let status = if refreshing && status == button::Status::Active {
                button::Status::Pressed
            } else {
                status
            };
            icon_action_button_style(theme, status)
        }),
        tooltip_bubble(i18n.__("刷新会话").to_string()),
        Position::Top,
    )
    .gap(8);
    let more_btn = button(
        container(icon_svg(Icon::Sliders, 12.0).style(icon_btn_svg_style))
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center),
    )
    .on_press(toggle_tools)
    .padding(0)
    .style(icon_action_button_style);

    let tools: Element<'a, M> =
        PointBelowOverlay::new(more_btn, build_project_tools_menu(i18n, path.clone()).map(map))
            .show(show_tools_menu)
            .anchor(Point::new(20.0, 20.0))
            .on_close(map(Message::Project(message::ProjectMessage::ProjectToolsMenuClosed)))
            .into();

    let path_label = container(SingleLineLabel::new(path.clone(), 11.0)).style(|theme| {
        iced::widget::container::Style {
            text_color: settings_muted_text_style(theme).color,
            ..Default::default()
        }
    });

    let refresh: Element<'_, Message> = refresh_btn.into();
    let actions = row![refresh.map(map), tools].spacing(6).align_y(iced::Alignment::Center);
    column![
        row![title, actions].spacing(8).align_y(iced::Alignment::Center).width(Length::Fill),
        title_tooltip(path_label, path, Position::Right),
    ]
    .spacing(3)
    .width(Length::Fill)
    .into()
}

#[derive(Debug)]
pub struct SessionTreeRow<'a> {
    pub session: &'a session::Info,
}

#[derive(Debug)]
pub struct SessionTreeProjection<'a> {
    pub rows: Vec<SessionTreeRow<'a>>,
    pub total_roots: usize,
}

fn compare_session_recency(
    left: &&session::Info,
    right: &&session::Info,
    pinned: &HashSet<(String, String)>,
) -> std::cmp::Ordering {
    let is_pinned = |session: &session::Info| {
        pinned.contains(&(session.project_id.clone(), session.id.clone()))
    };
    is_pinned(right).cmp(&is_pinned(left)).then_with(|| {
        right
            .time
            .updated
            .cmp(&left.time.updated)
            .then_with(|| right.time.created.cmp(&left.time.created))
            .then_with(|| left.id.cmp(&right.id))
    })
}

fn navigable_session_roots<'a>(sessions: &'a [session::Info]) -> Vec<&'a session::Info> {
    let mut seen_ids = HashSet::new();
    sessions
        .iter()
        .filter(|session| {
            session.time.archived.is_none()
                && session.is_user_navigable()
                && (session.parent_id.as_deref().is_none_or(|id| id.trim().is_empty())
                    || session.is_visible_task())
                && seen_ids.insert(session.id.as_str())
        })
        .collect()
}

pub fn session_tree_projection<'a>(
    sessions: &'a [session::Info],
    load_count: usize,
    pinned: &HashSet<(String, String)>,
) -> SessionTreeProjection<'a> {
    let mut roots = navigable_session_roots(sessions);
    roots.sort_by(|left, right| compare_session_recency(left, right, pinned));
    let total_roots = roots.len();
    let rows =
        roots.into_iter().take(load_count).map(|session| SessionTreeRow { session }).collect();

    SessionTreeProjection { rows, total_roots }
}

fn session_tree_row(
    app: &Input<'_>,
    project_path: &str,
    tree_row: SessionTreeRow<'_>,
    project_title: &str,
) -> Element<'static, Message> {
    let s = tree_row.session;
    let id = s.id.clone();
    let row_entry = app.rows.get(id.as_str());
    let status = row_entry.map(|row| row.1).unwrap_or(SessionRowStatus::Idle);
    let pinned = row_entry.is_some_and(|row| row.0.pinned);
    let session_button = session_row(
        &row_entry.expect("session row projection").0,
        &id,
        &SessionRowDetails::new(s, project_title.to_owned()),
        status,
        Message::Project(message::ProjectMessage::OpenProjectSessionPressed(
            s.directory.clone(),
            id.clone(),
        )),
    );
    if s.is_first_response_pending() {
        return session_button;
    }
    let id_for_right_click = std::rc::Rc::new(id.clone());
    let right_click = Element::new(RightClickArea::new(
        session_button,
        Box::new(move |pos| {
            Message::Project(message::ProjectMessage::SessionRightClicked(
                (*id_for_right_click).clone(),
                pos.x,
                pos.y,
            ))
        }),
    ));

    if app.session_menu_id.as_deref() == Some(id.as_str()) {
        let projects = app
            .recent_projects
            .iter()
            .map(|candidate| SessionMenuProjectTarget {
                path: candidate.clone(),
                label: super::super::layout::work_sidebar::project_label(
                    app.recent_projects,
                    app.recent_projects_edits,
                    candidate,
                ),
                is_current: candidate == project_path,
            })
            .collect();
        PointBelowOverlay::new(
            right_click,
            build_session_menu_with_spec(
                desktop_i18n::I18n::new(app.desktop_locale),
                SessionMenuSpec {
                    project_id: s.project_id.clone(),
                    session_id: id.clone(),
                    directory: s.directory.clone(),
                    pinned,
                    unread: status == SessionRowStatus::Updated,
                    follow_up: app.custom_sections.menu_follow_up(&id, s.time.updated, status),
                    presets: app.custom_sections.snooze_presets.unwrap_or_default(),
                    compact: None,
                    projects,
                    custom_sections: &app.custom_sections.sections,
                    current_section_id: app.custom_sections.section_id_for_session(&id),
                },
            ),
        )
        .show(true)
        .anchor(app.session_menu_anchor.unwrap_or(Point::ORIGIN))
        .within_window()
        .context_menu()
        .on_close(Message::Project(message::ProjectMessage::SessionMenuClose))
        .into()
    } else {
        right_click
    }
}

fn push_grouped_session_rows<'a>(
    mut session_items: iced::widget::Column<'static, Message>,
    app: &Input<'a>,
    project_path: &str,
    candidates: impl IntoIterator<Item = &'a session::Info>,
    visible_limit: usize,
    project_title: &str,
    show_empty_custom_sections: bool,
) -> (iced::widget::Column<'static, Message>, usize) {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let scope = format!("code_tasks:{project_path}");
    let partition = partition_unified_task_groups_sorted_with_status_orders(
        candidates,
        visible_limit,
        app.collapsed_groups,
        &app.custom_sections.collapsed_code_task_sections,
        |group| app.custom_sections.manual_session_order_when_active(group.section_key()),
        &app.custom_sections.sections,
        show_empty_custom_sections,
        |session| app.custom_sections.section_id_for_session(&session.id),
        |session| session.id.as_str(),
        |session| {
            app.rows.get(session.id.as_str()).map(|row| row.1).unwrap_or(SessionRowStatus::Idle)
                == SessionRowStatus::Updated
        },
        |session| {
            let status = app
                .rows
                .get(session.id.as_str())
                .map(|row| row.1)
                .unwrap_or(SessionRowStatus::Idle);
            let is_pinned = !app.pinned.is_empty()
                && app.pinned.contains(&(session.project_id.clone(), session.id.clone()));
            app.custom_sections.session_group(session, is_pinned, status)
        },
        |left, right| compare_session_recency(left, right, app.pinned),
    );

    let can_start_drag = !app.custom_sections.sections.is_empty() || partition.sections.len() > 1;
    let session_drag =
        app.custom_section_drag.filter(|drag| drag.kind == CustomSectionItemKind::Session);
    let any_drag_active = app.custom_section_drag.is_some();

    for (index, section) in partition.sections.into_iter().enumerate() {
        if index > 0 {
            session_items =
                session_items.push(iced::widget::Space::new().height(Length::Fixed(2.0)));
        }
        if let TaskGroupKey::Status(group @ (TaskStatusGroup::Snoozed | TaskStatusGroup::Settled)) =
            &section.key
        {
            session_items = session_items.push(super::task_status_group::task_status_group_header(
                i18n,
                *group,
                section.collapsed,
                Message::TaskGroupToggled(*group),
            ));
            for session in section.items {
                session_items = session_items.push(session_tree_row(
                    app,
                    project_path,
                    SessionTreeRow { session },
                    project_title,
                ));
            }
            continue;
        }
        let (group_sec_id, header_target_id, is_status_group) = match &section.key {
            TaskGroupKey::Status(TaskStatusGroup::Pinned) => (
                SPACE_GROUP_PINNED_KEY.to_owned(),
                format!("{SECTION_HEADER_DROP_PREFIX}{SPACE_GROUP_PINNED_KEY}"),
                false,
            ),
            TaskGroupKey::Custom { id, .. } => {
                (id.clone(), format!("{SECTION_HEADER_DROP_PREFIX}{id}"), false)
            }
            TaskGroupKey::Status(group) => (
                group.section_key().to_owned(),
                format!("{SECTION_HEADER_DROP_PREFIX}status:{}", group.as_str()),
                true,
            ),
        };
        let header = match section.key {
            TaskGroupKey::Status(TaskStatusGroup::Pinned) => {
                let menu_key = CustomSectionMenuKey {
                    scope: scope.clone(),
                    section_id: SPACE_GROUP_PINNED_KEY.to_owned(),
                };
                let menu_open = app.custom_section_menu == Some(&menu_key);
                let sort_mode = app.custom_sections.sort_mode(SPACE_GROUP_PINNED_KEY);
                let name = app
                    .custom_sections
                    .section_display_name(SPACE_GROUP_PINNED_KEY, i18n.__("置顶"))
                    .to_owned();
                custom_section_group_header(
                    i18n,
                    CustomSectionHeaderSpec {
                        name,
                        collapsed: section.collapsed,
                        sort_mode,
                        has_unread: section.has_unread,
                        has_chats: section.total > 0,
                        menu_open,
                        on_toggle: Message::TaskGroupToggled(TaskStatusGroup::Pinned),
                        on_toggle_menu: Message::CustomSectionMenuToggled(menu_key),
                        on_close_menu: Message::CustomSectionMenuClosed,
                        on_new_chat: Some(Message::CreateNewChatInSection {
                            placement: NewSessionPlacement::Pinned,
                            project_path: project_path.to_owned(),
                        }),
                        on_rename: Message::OpenRenameCustomSectionModal(
                            SPACE_GROUP_PINNED_KEY.to_owned(),
                        ),
                        on_sort_updated: Message::SetCustomSectionSortMode(
                            SPACE_GROUP_PINNED_KEY.to_owned(),
                            CustomSectionSortMode::Updated,
                        ),
                        on_sort_manual: Message::SetCustomSectionSortMode(
                            SPACE_GROUP_PINNED_KEY.to_owned(),
                            CustomSectionSortMode::Manual,
                        ),
                        on_mark_all_read: Message::MarkCustomSectionAllRead {
                            section_id: SPACE_GROUP_PINNED_KEY.to_owned(),
                            project_path: project_path.to_owned(),
                        },
                        on_archive_chats: Message::ArchiveCustomSectionChats {
                            section_id: SPACE_GROUP_PINNED_KEY.to_owned(),
                            project_path: project_path.to_owned(),
                        },
                        on_create_section: Message::OpenCreateCustomSectionModal,
                        on_delete_section: None,
                    },
                )
            }
            TaskGroupKey::Status(group) => {
                let sec_key = group.section_key().to_owned();
                let menu_key =
                    CustomSectionMenuKey { scope: scope.clone(), section_id: sec_key.clone() };
                let menu_open = app.custom_section_menu == Some(&menu_key);
                let sort_mode = app.custom_sections.sort_mode(&sec_key);
                let name = app
                    .custom_sections
                    .section_display_name(&sec_key, i18n.__(group.label()))
                    .to_owned();
                custom_section_group_header(
                    i18n,
                    CustomSectionHeaderSpec {
                        name,
                        collapsed: section.collapsed,
                        sort_mode,
                        has_unread: section.has_unread,
                        has_chats: section.total > 0,
                        menu_open,
                        on_toggle: Message::TaskGroupToggled(group),
                        on_toggle_menu: Message::CustomSectionMenuToggled(menu_key),
                        on_close_menu: Message::CustomSectionMenuClosed,
                        on_new_chat: None,
                        on_rename: Message::OpenRenameCustomSectionModal(sec_key.clone()),
                        on_sort_updated: Message::SetCustomSectionSortMode(
                            sec_key.clone(),
                            CustomSectionSortMode::Updated,
                        ),
                        on_sort_manual: Message::SetCustomSectionSortMode(
                            sec_key.clone(),
                            CustomSectionSortMode::Manual,
                        ),
                        on_mark_all_read: Message::MarkCustomSectionAllRead {
                            section_id: sec_key.clone(),
                            project_path: project_path.to_owned(),
                        },
                        on_archive_chats: Message::ArchiveCustomSectionChats {
                            section_id: sec_key,
                            project_path: project_path.to_owned(),
                        },
                        on_create_section: Message::OpenCreateCustomSectionModal,
                        on_delete_section: None,
                    },
                )
            }
            TaskGroupKey::Custom { id, name } => {
                let menu_key =
                    CustomSectionMenuKey { scope: scope.clone(), section_id: id.clone() };
                let menu_open = app.custom_section_menu == Some(&menu_key);
                let sort_mode = app.custom_sections.sort_mode(&id);
                custom_section_group_header(
                    i18n,
                    CustomSectionHeaderSpec {
                        name,
                        collapsed: section.collapsed,
                        sort_mode,
                        has_unread: section.has_unread,
                        has_chats: section.total > 0,
                        menu_open,
                        on_toggle: Message::CustomSectionToggled(id.clone()),
                        on_toggle_menu: Message::CustomSectionMenuToggled(menu_key),
                        on_close_menu: Message::CustomSectionMenuClosed,
                        on_new_chat: Some(Message::CreateNewChatInSection {
                            placement: NewSessionPlacement::CustomSection(id.clone()),
                            project_path: project_path.to_owned(),
                        }),
                        on_rename: Message::OpenRenameCustomSectionModal(id.clone()),
                        on_sort_updated: Message::SetCustomSectionSortMode(
                            id.clone(),
                            CustomSectionSortMode::Updated,
                        ),
                        on_sort_manual: Message::SetCustomSectionSortMode(
                            id.clone(),
                            CustomSectionSortMode::Manual,
                        ),
                        on_mark_all_read: Message::MarkCustomSectionAllRead {
                            section_id: id.clone(),
                            project_path: project_path.to_owned(),
                        },
                        on_archive_chats: Message::ArchiveCustomSectionChats {
                            section_id: id.clone(),
                            project_path: project_path.to_owned(),
                        },
                        on_create_section: Message::OpenCreateCustomSectionModal,
                        on_delete_section: Some(Message::DeleteCustomSection(id)),
                    },
                )
            }
        };
        let header: Element<'static, Message> =
            if is_status_group { container(header).width(Length::Fill).into() } else { header };
        let header = if let Some(drag) = session_drag {
            let can_drop = app.custom_sections.can_accept_session_drop(
                drag,
                &group_sec_id,
                Some(&header_target_id),
            );
            let highlighted = can_drop
                && (drag.target.as_deref() == Some(header_target_id.as_str())
                    || (!is_status_group
                        && drag.section_id != group_sec_id
                        && drag.target_section_id.as_deref() == Some(group_sec_id.as_str())));
            let on_hover = can_drop.then(|| {
                let scope = scope.clone();
                let section_id = group_sec_id.clone();
                let target = header_target_id.clone();
                Box::new(move || Message::CustomSectionDrag {
                    scope: scope.clone(),
                    section_id: section_id.clone(),
                    visible: Vec::new(),
                    event: DragEvent::Hover(target.clone()),
                }) as Box<dyn Fn() -> Message>
            });
            let on_leave = can_drop.then(|| {
                let scope = scope.clone();
                let section_id = group_sec_id.clone();
                let target = header_target_id.clone();
                Box::new(move || Message::CustomSectionDrag {
                    scope: scope.clone(),
                    section_id: section_id.clone(),
                    visible: Vec::new(),
                    event: DragEvent::Leave(target.clone()),
                }) as Box<dyn Fn() -> Message>
            });
            section_drop_zone(
                header,
                true,
                SectionDropZoneSpec {
                    can_drop,
                    highlighted,
                    radius: 6.0,
                    fill_bg: true,
                    on_hover,
                    on_leave,
                },
            )
        } else {
            header
        };
        session_items = session_items.push(header);
        if !section.collapsed {
            let visible_ids: Vec<String> = section
                .items
                .iter()
                .filter(|s| !s.is_first_response_pending())
                .map(|s| s.id.clone())
                .collect();
            let is_manual_section =
                app.custom_sections.sort_mode(&group_sec_id) == CustomSectionSortMode::Manual;
            for session in section.items {
                let mut row_el =
                    session_tree_row(app, project_path, SessionTreeRow { session }, project_title);
                if !session.is_first_response_pending() {
                    let is_drag_source = session_drag.is_some_and(|drag| drag.source == session.id);
                    if is_manual_section && (!any_drag_active || is_drag_source) {
                        let active_drag = session_drag
                            .filter(|drag| drag.scope == scope && drag.section_id == group_sec_id)
                            .map(|drag| DragView {
                                source: &drag.source,
                                target: drag.target.as_deref(),
                            });
                        let scope_owned = scope.clone();
                        let sec_owned = group_sec_id.clone();
                        let vis_owned = visible_ids.clone();
                        row_el = with_handle(
                            row_el,
                            20.0,
                            4,
                            i18n,
                            &session.id,
                            active_drag.as_ref(),
                            move |event| Message::CustomSectionDrag {
                                scope: scope_owned.clone(),
                                section_id: sec_owned.clone(),
                                visible: vis_owned.clone(),
                                event,
                            },
                        );
                    }
                    let on_start = ((can_start_drag || is_manual_section) && !any_drag_active).then(|| {
                        let scope = scope.clone();
                        let section_id = group_sec_id.clone();
                        let visible = visible_ids.clone();
                        let source = session.id.clone();
                        Box::new(move || Message::CustomSectionDrag {
                            scope: scope.clone(),
                            section_id: section_id.clone(),
                            visible: visible.clone(),
                            event: DragEvent::Start(source.clone()),
                        }) as Box<dyn Fn() -> Message>
                    });
                    row_el = row_drag_source(row_el, on_start, is_drag_source, any_drag_active);
                    if let Some(drag) = session_drag
                        && !is_drag_source
                    {
                        let can_drop = app.custom_sections.can_accept_session_drop(
                            drag,
                            &group_sec_id,
                            Some(session.id.as_str()),
                        );
                        let highlighted = can_drop
                            && drag.target.as_deref() == Some(session.id.as_str())
                            && drag.target_section_id.as_deref() == Some(group_sec_id.as_str());
                        let on_hover = can_drop.then(|| {
                            let scope = scope.clone();
                            let section_id = group_sec_id.clone();
                            let visible = visible_ids.clone();
                            let target = session.id.clone();
                            Box::new(move || Message::CustomSectionDrag {
                                scope: scope.clone(),
                                section_id: section_id.clone(),
                                visible: visible.clone(),
                                event: DragEvent::Hover(target.clone()),
                            }) as Box<dyn Fn() -> Message>
                        });
                        let on_leave = can_drop.then(|| {
                            let scope = scope.clone();
                            let section_id = group_sec_id.clone();
                            let visible = visible_ids.clone();
                            let target = session.id.clone();
                            Box::new(move || Message::CustomSectionDrag {
                                scope: scope.clone(),
                                section_id: section_id.clone(),
                                visible: visible.clone(),
                                event: DragEvent::Leave(target.clone()),
                            }) as Box<dyn Fn() -> Message>
                        });
                        row_el = section_drop_zone(
                            row_el,
                            true,
                            SectionDropZoneSpec {
                                can_drop,
                                highlighted,
                                radius: 8.0,
                                fill_bg: drag.section_id != group_sec_id && !is_manual_section,
                                on_hover,
                                on_leave,
                            },
                        );
                    }
                }
                session_items = session_items.push(row_el);
            }
        }
    }

    (session_items, partition.hidden_count)
}

pub fn session_items_list<'a>(
    app: &Input<'a>,
    path: &str,
    sessions: Option<&Vec<session::Info>>,
    project_title: &str,
    load_count: usize,
    is_loading: bool,
) -> Element<'static, Message> {
    let mut session_items = column![].spacing(4);
    let drafts = app
        .drafts
        .iter()
        .map(|(path, info)| (path.as_str(), info))
        .filter(|(project_path, draft)| {
            *project_path == path
                && !sessions.into_iter().flatten().any(|session| {
                    session.id == draft.id
                        && session.is_user_navigable()
                        && session.time.archived.is_none()
                })
        })
        .map(|(_, draft)| draft)
        .collect::<Vec<_>>();

    if is_loading {
        if !drafts.is_empty() {
            (session_items, _) = push_grouped_session_rows(
                session_items,
                app,
                path,
                drafts,
                usize::MAX,
                project_title,
                false,
            );
        }
        session_items = session_items.push(
            container(text(desktop_i18n::I18n::new(app.desktop_locale).__("加载中...")).size(12))
                .padding([8, 4])
                .width(Length::Fill),
        );
    } else if let Some(sessions) = sessions {
        let roots = navigable_session_roots(sessions);
        if roots.is_empty() && drafts.is_empty() {
            if !app.custom_sections.sections.is_empty() {
                (session_items, _) = push_grouped_session_rows(
                    session_items,
                    app,
                    path,
                    std::iter::empty(),
                    0,
                    project_title,
                    true,
                );
            }
            session_items = session_items.push(
                container(
                    text(desktop_i18n::I18n::new(app.desktop_locale).__("没有会话")).size(12),
                )
                .padding([8, 4])
                .width(Length::Fill),
            );
        } else {
            let visible_limit = drafts.len().saturating_add(load_count);
            let remaining;
            (session_items, remaining) = push_grouped_session_rows(
                session_items,
                app,
                path,
                drafts.into_iter().chain(roots),
                visible_limit,
                project_title,
                true,
            );

            if remaining > 0 {
                let load_more_btn = button(
                    container(
                        text(
                            desktop_i18n::__!(
                                desktop_i18n::I18n::new(app.desktop_locale),
                                "加载更多 (剩余 %s)",
                                format!("{}", remaining)
                            )
                            .expect("valid input display template"),
                        )
                        .size(11),
                    )
                    .padding([6, 4])
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Center),
                )
                .on_press(Message::Project(message::ProjectMessage::ProjectLoadMoreSessions(
                    path.to_string(),
                )))
                .width(Length::Fill)
                .style(load_more_button_style);
                session_items = session_items.push(load_more_btn);
            }
        }
    } else {
        if !drafts.is_empty() {
            (session_items, _) = push_grouped_session_rows(
                session_items,
                app,
                path,
                drafts,
                usize::MAX,
                project_title,
                false,
            );
        }
        let load_btn = button(
            container(text(desktop_i18n::I18n::new(app.desktop_locale).__("加载会话")).size(12))
                .padding([6, 4])
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .on_press(Message::Project(message::ProjectMessage::ProjectLoadSessions(path.to_string())))
        .width(Length::Fill)
        .style(|theme: &Theme, status| outline_panel_button_style(theme, false, status));
        session_items = session_items.push(load_btn);
    }

    session_items.into()
}

pub fn project_sessions_panel(
    app: &Input<'_>,
    target_path: Option<String>,
) -> Element<'static, Message> {
    project_sessions_panel_with_header(
        app,
        target_path,
        |title, path| {
            project_sessions_header(
                desktop_i18n::I18n::new(app.desktop_locale),
                title,
                path.to_owned(),
                false,
                app.project_tools_menu_path.as_deref() == Some(path),
            )
        },
        |message| message,
    )
}

pub fn project_sessions_panel_with_header<'a, M: Clone + 'a>(
    app: &Input<'_>,
    target_path: Option<String>,
    header: impl FnOnce(String, &str) -> Element<'a, M>,
    map: impl Fn(Message) -> M + Copy + 'a,
) -> Element<'a, M> {
    if let Some(path) = target_path {
        let horizontal_padding = 14.0;
        let title = project_panel_title(&path, app.recent_projects, app.recent_projects_edits);

        let is_loading = app.project_sessions_loading.contains(&path);
        let load_count = app.project_session_load_counts.get(&path).copied().unwrap_or(10);
        let has_vertical_scrollbar =
            app.project_session_has_vertical_scrollbar.get(&path).copied().unwrap_or(false);
        let session_list_width_reduction = if has_vertical_scrollbar { 8.0 } else { 7.0 };
        let sessions = app.project_sessions.get(&path);
        let header = header(title.clone(), &path);
        let new_session_btn = new_session_button(&app.new_session, path.clone())
            .map(move |event| map(Message::NewSession(event)));
        let new_controls = container(new_session_btn).width(Length::Fill);
        let session_items =
            session_items_list(app, &path, sessions, &title, load_count, is_loading).map(map);
        let task_pool_btn = button(
            container(
                row![
                    iced::widget::svg::Svg::new(desktop_assets::assets::get_icon(
                        desktop_assets::assets::Icon::Grid1x2
                    ))
                    .width(Length::Fixed(14.0))
                    .height(Length::Fixed(14.0))
                    .style(task_pool_icon_style),
                    text(desktop_i18n::I18n::new(app.desktop_locale).__("任务池")).size(12),
                ]
                .align_y(iced::alignment::Vertical::Center)
                .spacing(6),
            )
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Center),
        )
        .on_press(map(Message::ToggleBoard))
        .padding([10, 14])
        .style(task_pool_button_style);

        let static_content = column![
            header,
            iced::widget::Space::new().height(Length::Fixed(6.0)),
            task_pool_btn,
            iced::widget::Space::new().height(Length::Fixed(6.0)),
            new_controls,
            iced::widget::Space::new().height(Length::Fixed(6.0)),
        ]
        .spacing(0)
        .width(Length::Fill);

        let path_for_scroll = path.clone();
        let sessions_scroll =
            scrollable(container(session_items).width(Length::Fill).padding(iced::Padding {
                top: 0.0,
                right: session_list_width_reduction,
                bottom: 0.0,
                left: 0.0,
            }))
            .direction(iced::widget::scrollable::Direction::Vertical(
                iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4),
            ))
            .on_scroll(move |viewport| {
                map(Message::Project(message::ProjectMessage::ProjectSessionListScrollChanged {
                    project_path: path_for_scroll.clone(),
                    has_vertical_scrollbar: viewport.content_bounds().height
                        > viewport.bounds().height,
                }))
            })
            .width(Length::Fill)
            .height(Length::Fill);

        return column![
            container(static_content).width(Length::Fill).padding(iced::Padding {
                top: 16.0,
                right: horizontal_padding,
                bottom: 0.0,
                left: horizontal_padding,
            }),
            container(sessions_scroll).width(Length::Fill).height(Length::Fill).padding(
                iced::Padding {
                    top: 0.0,
                    right: horizontal_padding,
                    bottom: 14.0,
                    left: horizontal_padding,
                }
            ),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
    }

    let empty_label =
        if app.recent_projects.is_empty() { "暂无项目" } else { "请选择一个项目" };
    container(text(desktop_i18n::I18n::new(app.desktop_locale).__(empty_label)).size(12))
        .padding([20, 20])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

#[derive(Debug, Clone)]
pub enum Message {
    Open,
    HeaderToolsToggle,
    Project(message::ProjectMessage),
    ToggleBoard,
    NewSession(super::new_session::Message),
    TaskGroupToggled(TaskStatusGroup),
    CustomSectionToggled(String),
    CustomSectionMenuToggled(CustomSectionMenuKey),
    CustomSectionMenuClosed,
    OpenCreateCustomSectionModal,
    OpenRenameCustomSectionModal(String),
    DeleteCustomSection(String),
    SetCustomSectionSortMode(String, CustomSectionSortMode),
    MarkCustomSectionAllRead { section_id: String, project_path: String },
    ArchiveCustomSectionChats { section_id: String, project_path: String },
    CreateNewChatInSection { placement: NewSessionPlacement, project_path: String },
    CustomSectionDrag { scope: String, section_id: String, visible: Vec<String>, event: DragEvent },
    CreateCustomSectionForSession { project_id: String, session_id: String },
    AssignSessionSection { project_id: String, session_id: String, section_id: Option<String> },
    ShareSession { session_id: String, directory: String },
    CopySessionMarkdown { session_id: String, directory: String },
    SessionAction(Action),
    CopySessionDirectory(String),
    ToggleSessionUnread { session_id: String, unread: bool },
    MoveSessionToProject { session_id: String, source_directory: String, target_directory: String },
    ForkSession { session_id: String, directory: String, mode: SessionForkMode },
    OpenSessionInNewWindow { session_id: String, directory: String },
    SessionDetailsHovered { session_id: String, project_id: String, directory: String },
}
pub struct Input<'a> {
    pub desktop_locale: config_ui::DesktopLocale,
    pub pinned: &'a HashSet<(String, String)>,
    pub collapsed_groups: &'a std::collections::BTreeSet<TaskStatusGroup>,
    pub custom_sections: &'a CustomSectionsCatalog,
    pub custom_section_menu: Option<&'a CustomSectionMenuKey>,
    pub custom_section_drag: Option<&'a CustomSectionDragState>,
    pub session_menu_id: &'a Option<String>,
    pub session_menu_anchor: Option<Point>,
    pub rows: std::collections::HashMap<String, (super::session_row::Input, SessionRowStatus)>,
    pub drafts: Vec<(String, session::Info)>,
    pub recent_projects: &'a Vec<String>,
    pub recent_projects_edits: &'a Vec<String>,
    pub project_sessions_loading: &'a HashSet<String>,
    pub project_session_load_counts: &'a std::collections::HashMap<String, usize>,
    pub project_session_has_vertical_scrollbar: &'a std::collections::HashMap<String, bool>,
    pub project_sessions: &'a std::collections::HashMap<String, Vec<session::Info>>,
    pub project_tools_menu_path: &'a Option<String>,
    pub new_session: super::new_session::Input,
}

#[cfg(test)]
#[path = "sessions_panel_tests.rs"]
mod sessions_panel_tests;

pub mod events {
    #[derive(Debug, Clone)]
    pub enum ProjectMessage {
        OpenRecentPressed(String),
        OpenProjectSessionPressed(String, String),
        ProjectToolsMenuToggled(String),
        ProjectToolsMenuClosed,
        ProjectEditOpened(String),
        ProjectCopyPathPressed(String),
        RecentRevealPressed(String),
        RecentRemovePressed(String),
        ProjectLoadSessions(String),
        ProjectLoadMoreSessions(String),
        SessionRenamePressed(String),
        SessionArchivePressed(String),
        SessionDeletePressed(String),
        SessionMenuClose,
        SessionRightClicked(String, f32, f32),
        SessionPinPressed(String, String, bool),
        ProjectSessionListScrollChanged { project_path: String, has_vertical_scrollbar: bool },
    }
}
