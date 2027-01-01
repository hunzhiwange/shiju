use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::svg;
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme};

use desktop_assets::assets::Icon;
use super::icons::icon_svg;
#[derive(Debug, Clone)]
pub enum Message { SetPlacement(bool), Toggle, OpenGit }
#[derive(Clone, Copy)]
pub struct Input<'a> {
 pub i18n: desktop_i18n::I18n, pub active_query: Option<&'a str>,
 pub expanded: bool, pub top_right: bool, pub changed_files: usize,
}
use todo_types::Todo;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoPanelSurface {
    InputBottom,
    ChatTopRight,
}

const TODO_PANEL_RADIUS: f32 = 18.0;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TodoPanelData {
    pub total: usize,

    pub completed: usize,

    pub running_task: String,
}

fn todo_panel_is_dark(theme: &Theme) -> bool {
    let background = theme.palette().background;
    background.r + background.g + background.b < 1.5
}

fn input_bottom_style(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(
            theme.extended_palette().background.base.color.scale_alpha(0.50),
        )),
        border: Border { radius: TODO_PANEL_RADIUS.into(), ..Border::default() },
        ..Default::default()
    }
}

pub(super) fn todo_status_label(status: &str) -> &'static str {
    match status {
        "completed" => "任务已完成",
        "in_progress" => "任务执行中",
        "blocked" => "已阻塞",
        "cancelled" => "已取消",
        _ => "待执行",
    }
}

pub fn todo_status_pill_colors(
    theme: &Theme,
    is_completed: bool,
    is_running: bool,
) -> (Color, Color) {
    let text_color = if todo_panel_is_dark(theme) { Color::WHITE } else { theme.palette().text };

    if is_completed {
        return (Color::from_rgb8(46, 194, 126), text_color);
    }

    if is_running {
        return (theme.palette().primary, text_color);
    }

    if todo_panel_is_dark(theme) {
        (Color::from_rgb8(96, 165, 250), Color::WHITE)
    } else {
        (Color::from_rgb8(71, 85, 105), text_color)
    }
}

pub fn todo_task_text_color(theme: &Theme, is_completed: bool) -> Color {
    if is_completed { theme.palette().text.scale_alpha(0.78) } else { theme.palette().text }
}

pub fn compute_todo_data(input: Input<'_>, todo_items: &[Todo]) -> TodoPanelData {
    let total = todo_items.len();

    let completed = todo_items.iter().filter(|t| t.status == "completed").count();

    let running_task = todo_items
        .iter()
        .find(|t| t.status == "in_progress")
        .map(|t| t.content.clone())
        .or_else(|| {
            input.active_query.map(|query| query.lines().next().unwrap_or("").trim().to_string())
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            input.i18n.__("无执行中任务").to_string()
        });

    TodoPanelData { total, completed, running_task }
}

pub fn read_todos_for_panel(session_matches: bool, items: &[Todo]) -> Option<(Vec<Todo>, Option<String>)> {
    if !session_matches {
        return Some((Vec::new(), None));
    }
    let mut todos = items.to_vec();

    todos.sort_by(|a, b| match (a.id.parse::<u64>().ok(), b.id.parse::<u64>().ok()) {
        (Some(ai), Some(bi)) => ai.cmp(&bi),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => a.id.cmp(&b.id),
    });

    Some((todos, None))
}

#[allow(dead_code)]
pub fn todo_id_display(raw: &str) -> String {
    let s = raw.trim();
    let tail = s.rsplit('_').next().unwrap_or(s).trim();

    if !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit()) {
        return tail.to_string();
    }

    s.to_string()
}

fn placement_button(
    i18n: desktop_i18n::I18n,
    top_right: bool,
    selected: bool,
) -> Element<'static, Message> {
    button(text(i18n.__(if top_right { "右上角" } else { "输入底部" })).size(11))
        .padding([3, 8])
        .style(move |theme: &Theme, status| {
            let is_dark = theme.palette().background.r
                + theme.palette().background.g
                + theme.palette().background.b
                < 1.5;
            let selected_bg = if is_dark {
                Color::from_rgba8(70, 74, 83, 0.92)
            } else {
                Color::from_rgba8(223, 229, 238, 1.0)
            };
            let idle_bg = if is_dark {
                Color::from_rgba8(35, 37, 42, 0.72)
            } else {
                Color::from_rgba8(244, 246, 249, 1.0)
            };
            let hover_bg = if selected {
                selected_bg
            } else if is_dark {
                Color::from_rgba8(44, 47, 54, 0.86)
            } else {
                Color::from_rgba8(235, 239, 245, 1.0)
            };
            let background = match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    hover_bg
                }
                _ if selected => selected_bg,
                _ => idle_bg,
            };

            iced::widget::button::Style {
                background: Some(Background::Color(background)),
                border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 999.0.into() },
                text_color: if selected {
                    theme.palette().text
                } else {
                    theme.palette().text.scale_alpha(0.72)
                },
                ..Default::default()
            }
        })
        .on_press(Message::SetPlacement(top_right))
        .into()
}

fn open_git_panel_button(
    i18n: desktop_i18n::I18n,
    changed_files: usize,
) -> Element<'static, Message> {
    let git_icon: Element<'_, Message> = icon_svg(Icon::GitBranch, 13.0)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) })
        .into();
    let label = if changed_files > 0 {
        desktop_i18n::__!(i18n, "打开 Git 面板 · %u", changed_files).expect("valid Git count template")
    } else {
        i18n.__("打开 Git 面板").to_string()
    };

    button(row![git_icon, text(label).size(12)].spacing(7).align_y(Alignment::Center))
        .padding([5, 9])
        .width(Length::Fill)
        .style(|theme: &Theme, status| {
            let is_dark = theme.palette().background.r
                + theme.palette().background.g
                + theme.palette().background.b
                < 1.5;
            let background = match status {
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed => {
                    if is_dark {
                        Color::from_rgba8(70, 70, 70, 0.88)
                    } else {
                        Color::from_rgba8(231, 235, 241, 1.0)
                    }
                }
                _ => {
                    if is_dark {
                        Color::from_rgba8(58, 58, 58, 0.76)
                    } else {
                        Color::from_rgba8(242, 244, 247, 1.0)
                    }
                }
            };
            iced::widget::button::Style {
                background: Some(Background::Color(background)),
                border: Border { width: 0.0, color: Color::TRANSPARENT, radius: 8.0.into() },
                text_color: theme.palette().text,
                ..Default::default()
            }
        })
        .on_press(Message::OpenGit)
        .into()
}

fn floating_collapsed_badge(total: usize) -> Element<'static, Message> {
    let count = total.min(99).to_string();
    let badge = container(text(count).size(14))
        .width(Length::Fixed(26.0))
        .height(Length::Fixed(26.0))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(|theme: &Theme| {
            let is_dark = theme.palette().background.r
                + theme.palette().background.g
                + theme.palette().background.b
                < 1.5;
            let bg = if is_dark {
                Color::from_rgba8(34, 36, 41, 0.96)
            } else {
                Color::from_rgba8(252, 252, 253, 1.0)
            };
            let border = if is_dark {
                Color::from_rgba8(72, 76, 84, 0.95)
            } else {
                Color::from_rgba8(214, 220, 229, 1.0)
            };
            iced::widget::container::Style {
                background: Some(Background::Color(bg)),
                border: Border { width: 1.0, color: border, radius: 999.0.into() },
                text_color: Some(theme.palette().text),
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(if is_dark { 0.22 } else { 0.10 }),
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 18.0,
                },
                ..Default::default()
            }
        });

    button(badge)
        .padding(0)
        .width(Length::Fixed(26.0))
        .height(Length::Fixed(26.0))
        .style(iced::widget::button::text)
        .on_press(Message::Toggle)
        .into()
}

pub fn todo_panel(
    input: Input<'_>,
    todo_items: &[Todo],
    submit_anim: u8,
    surface: TodoPanelSurface,
) -> Element<'static, Message> {
    let data = compute_todo_data(input, todo_items);

    if surface == TodoPanelSurface::ChatTopRight && !input.expanded {
        return floating_collapsed_badge(data.total);
    }

    let summary_text = desktop_i18n::__!(
        input.i18n,
        "已完成 %u / %u 项待办",
        data.completed,
        data.total
    )
    .expect("valid todo count template");

    let header_icon = if input.expanded { Icon::ChevronUp } else { Icon::ChevronDown };

    let header_chevron = icon_svg(header_icon, 14.0)
        .style(|theme: &Theme, _| svg::Style { color: Some(theme.palette().text) });

    let header_title: Element<'static, Message> = if surface == TodoPanelSurface::ChatTopRight {
        column![
            text(input.i18n.__("进度")).size(13),
            text(summary_text).size(11).style(|theme: &Theme| iced::widget::text::Style {
                color: Some(theme.palette().text.scale_alpha(0.66)),
            })
        ]
        .spacing(1)
        .into()
    } else {
        text(summary_text).size(12).into()
    };

    let header_row =
        row![header_title, container(Space::new()).width(Length::Fill), header_chevron]
            .spacing(8)
            .align_y(Alignment::Center);

    let header = mouse_area(container(header_row).width(Length::Fill))
        .on_press(Message::Toggle);

    if input.expanded {

        let pulse_size = match submit_anim % 4 {
            0 => 4.0,
            1 => 6.0,
            2 => 8.0,
            _ => 6.0,
        };

        let mut todo_rows = column![].spacing(6);

        for todo in todo_items.iter().cloned() {
            let is_completed = todo.status == "completed";
            let is_running = todo.status == "in_progress";

            let status_badge = todo_status_label(&todo.status);

            let marker: Element<'_, Message> = if is_completed {
                container(text("✓").size(10))
                    .width(Length::Fixed(16.0))
                    .height(Length::Fixed(16.0))
                    .align_x(iced::alignment::Horizontal::Center)
                    .align_y(iced::alignment::Vertical::Center)
                    .style(|_theme: &Theme| iced::widget::container::Style {
                        background: Some(Background::Color(Color::from_rgb8(46, 194, 126))),
                        border: Border {
                            width: 0.0,
                            color: Color::TRANSPARENT,
                            radius: 4.0.into(),
                        },
                        text_color: Some(Color::WHITE),
                        ..Default::default()
                    })
                    .into()
            } else if is_running {
                container(
                    container(
                        Space::new()
                            .width(Length::Fixed(pulse_size))
                            .height(Length::Fixed(pulse_size)),
                    )
                    .style(|theme: &Theme| iced::widget::container::Style {
                        background: Some(Background::Color(theme.palette().primary)),
                        border: Border {
                            width: 0.0,
                            color: Color::TRANSPARENT,
                            radius: 999.0.into(),
                        },
                        ..Default::default()
                    }),
                )
                .width(Length::Fixed(16.0))
                .height(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center)
                .into()
            } else {
                container(Space::new())
                    .width(Length::Fixed(16.0))
                    .height(Length::Fixed(16.0))
                    .style(|theme: &Theme| iced::widget::container::Style {
                        background: Some(Background::Color(theme.palette().background)),
                        border: Border {
                            width: 1.0,
                            color: theme.extended_palette().background.strong.color,
                            radius: 4.0.into(),
                        },
                        ..Default::default()
                    })
                    .into()
            };

            let task_text = text(todo.content).size(12).style(move |theme: &Theme| {
                iced::widget::text::Style { color: Some(todo_task_text_color(theme, is_completed)) }
            });

            let status_label =
                text(input.i18n.__(status_badge))
                    .size(10)
                    .style(move |theme: &Theme| {
                        let (_, text_color) =
                            todo_status_pill_colors(theme, is_completed, is_running);
                        iced::widget::text::Style { color: Some(text_color) }
                    });
            let status_pill = container(status_label)
                .padding([0, 8])
                .height(Length::Fixed(18.0))
                .align_y(iced::alignment::Vertical::Center)
                .style(move |theme: &Theme| {
                    let (background_color, text_color) =
                        todo_status_pill_colors(theme, is_completed, is_running);
                    iced::widget::container::Style {
                        background: Some(Background::Color(background_color.scale_alpha(0.16))),
                        border: Border {
                            width: 0.0,
                            color: Color::TRANSPARENT,
                            radius: 999.0.into(),
                        },
                        text_color: Some(text_color),
                        ..Default::default()
                    }
                });

            let todo_row = row![marker, container(task_text).width(Length::Fill), status_pill]
                .spacing(8)
                .align_y(Alignment::Center);

            let todo_item = container(todo_row).padding([5, 8]).style(|theme: &Theme| {
                let ext = theme.extended_palette();
                let item_border_color =
                    theme.extended_palette().background.strong.color.scale_alpha(0.45);
                iced::widget::container::Style {
                    background: Some(Background::Color(
                        ext.background.weak.color.scale_alpha(0.18),
                    )),
                    border: Border { width: 1.0, color: item_border_color, radius: 10.0.into() },
                    ..Default::default()
                }
            });

            todo_rows = todo_rows.push(todo_item);
        }

        const TODO_ROW_HEIGHT: f32 = 30.0;

        const TODO_ROW_SPACING: f32 = 6.0;

        const TODO_HEIGHT_EXTRA: f32 = 8.0;

        const TODO_MAX_HEIGHT: f32 = 188.0;

        let visible_count = todo_items.len().min(5) as f32;

        let rows_height = if visible_count > 0.0 {
            visible_count * TODO_ROW_HEIGHT + (visible_count - 1.0) * TODO_ROW_SPACING
        } else {
            0.0
        };

        let list_height = (rows_height + TODO_HEIGHT_EXTRA).min(TODO_MAX_HEIGHT);

        let task_list =
            scrollable(container(todo_rows).width(Length::Fill).padding(iced::Padding {
                top: 0.0,
                right: 8.0,
                bottom: 0.0,
                left: 0.0,
            }))
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
            .width(Length::Fill)
            .height(Length::Fixed(list_height));

        let placement_controls = row![
            placement_button(
                input.i18n,
                true,
                input.top_right,
            ),
            placement_button(
                input.i18n,
                false,
                !input.top_right,
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let body = column![
            header,
            placement_controls,
            open_git_panel_button(
                input.i18n,
                input.changed_files
            ),
            task_list
        ]
        .spacing(6);

        let width = if surface == TodoPanelSurface::ChatTopRight {
            Length::Fixed(340.0)
        } else {
            Length::Fill
        };
        let padding = if surface == TodoPanelSurface::ChatTopRight { [12, 14] } else { [6, 10] };

        container(body)
            .width(width)
            .padding(padding)
            .style(move |theme: &Theme| {
                if surface == TodoPanelSurface::InputBottom {
                    return input_bottom_style(theme);
                }

                let is_dark = todo_panel_is_dark(theme);
                let (background, border_color) = if is_dark {
                    (Color::from_rgba8(37, 38, 41, 0.96), Color::from_rgba8(78, 80, 86, 0.86))
                } else {
                    (Color::from_rgba8(252, 252, 253, 0.98), Color::from_rgba8(220, 225, 233, 1.0))
                };
                iced::widget::container::Style {
                    background: Some(Background::Color(background)),
                    border: Border {
                        width: 1.0,
                        color: border_color,
                        radius: TODO_PANEL_RADIUS.into(),
                    },
                    shadow: iced::Shadow {
                        color: Color::BLACK.scale_alpha(if is_dark { 0.22 } else { 0.10 }),
                        offset: iced::Vector::new(0.0, 10.0),
                        blur_radius: 24.0,
                    },
                    ..Default::default()
                }
            })
            .into()
    } else {

        container(header).width(Length::Fill).padding([4, 10]).style(input_bottom_style).into()
    }
}
