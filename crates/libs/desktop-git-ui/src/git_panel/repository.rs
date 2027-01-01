use desktop_i18n::I18n;
use desktop_assets::assets::Icon;
use super::repository_ops::{RemoteAction, remote_action_label};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::{
    icon_svg, primary_action_btn_style, settings_divider_style, settings_muted_text_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use super::messages::UiMessage as Message;
use super::ui::secondary_action_button_style;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{
    Space, button, column, container, pane_grid, responsive, row, scrollable, stack, svg, text,
    tooltip,
};
use iced::{Alignment, Border, Color, Element, Font, Length, Size, font};
use unicode_width::UnicodeWidthChar;

#[path = "repository_history_actions.rs"]
mod history_actions;

fn history_title_font() -> Font {
    Font { weight: font::Weight::Bold, ..Font::with_name(desktop_assets::fonts::ui_font_name()) }
}

pub fn ellipsize(value: &str, cells: usize) -> String {
    let length: usize = value.chars().map(|c| c.width().unwrap_or(0)).sum();
    if length <= cells {
        return value.into();
    }
    let mut used = 0;
    let mut result = String::new();
    for c in value.chars() {
        let width = c.width().unwrap_or(0);
        if used + width >= cells {
            break;
        }
        used += width;
        result.push(c);
    }
    result.push('…');
    result
}

fn hint<'a, External: Clone + 'static>(
    trigger: impl Into<Element<'a, Message<External>>>,
    label: String,
    available_width: f32,
) -> Element<'a, Message<External>> {
    const GAP: f32 = 6.0;
    const PADDING: f32 = 5.0;
    let max_width = (available_width - GAP - 2.0 * PADDING).clamp(0.0, 520.0);
    tooltip(
        trigger,
        container(text(label).size(12))
            .padding(10)
            .max_width(max_width)
            .style(container::bordered_box),
        tooltip::Position::Right,
    )
    .gap(GAP)
    .padding(PADDING)
    .into()
}

pub(crate) fn action<M: Clone + 'static>(
    icon: Icon,
    label: &str,
    message: M,
    enabled: bool,
    primary: bool,
) -> Element<'static, M> {
    button(
        row![
            action_icon(icon, enabled, primary),
            text(label.to_owned()).size(12)
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([7, 8])
    .style(move |theme, status| {
        if primary && enabled {
            primary_action_btn_style(theme, status)
        } else {
            secondary_action_button_style(theme, status)
        }
    })
    .on_press_maybe(enabled.then_some(message))
    .into()
}

fn action_icon(icon: Icon, enabled: bool, primary: bool) -> svg::Svg<'static> {
    icon_svg(icon, 14.0).style(move |theme: &iced::Theme, _| svg::Style {
        color: Some(if !enabled {
            theme.palette().text.scale_alpha(0.45)
        } else if primary {
            Color::WHITE
        } else {
            theme.palette().text
        }),
    })
}

fn toolbar_action<M: Clone + 'static>(
    icon: Icon,
    label: &str,
    message: M,
    enabled: bool,
    primary: bool,
) -> Element<'static, M> {
    let trigger = button(action_icon(icon, enabled, primary))
        .padding(7)
        .style(selected_style(primary && enabled))
        .on_press_maybe(enabled.then_some(message));
    let tip = container(text(label.to_owned()).size(11))
        .padding([3, 6])
        .style(|theme| {
            let mut style = tooltip_dark_style(theme);
            style.border.radius = 5.0.into();
            style.shadow = Default::default();
            style
        });
    tooltip(trigger, tip, tooltip::Position::Bottom).gap(3).padding(0).into()
}

pub fn toolbar<External: Clone + 'static>(
    app: &Input<'_, External>,
    history: bool,
) -> Element<'static, Message<External>> {
    let i18n = app.i18n;
    if !app.repo_available {
        return container(toolbar_action(
            Icon::Pencil,
            i18n.__("变更"),
            Message::ShowHistory(false),
            true,
            true,
        ))
        .padding([4, 7])
        .into();
    }
    let state = app.git_repository;
    let valid = state.repo_path.as_deref()
        == app.context_path.as_deref();
    let enabled = valid && !state.loading && !state.remote_busy && !app.git_commit_in_progress;
    let snapshot = &state.snapshot;
    let (ahead, behind) = snapshot.ahead_behind.unwrap_or_default();
    let pull_first = valid && snapshot.upstream && behind > 0;
    let counts = if valid {
        snapshot
            .ahead_behind
            .map(|(ahead, behind)| format!("↑{ahead} ↓{behind}"))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let controls = row![
        toolbar_action(Icon::Pencil, i18n.__("变更"), Message::ShowHistory(false), true, !history),
        toolbar_action(Icon::Clock, i18n.__("历史"), Message::ShowHistory(true), true, history),
        Space::new().width(Length::Fill),
        text(counts).size(12).style(settings_muted_text_style),
        toolbar_action(
            Icon::Download,
            i18n.__("获取"),
            Message::RunRemote(RemoteAction::Fetch),
            enabled && snapshot.remote.is_some(),
            false
        ),
        toolbar_action(
            Icon::CloudDownload,
            if pull_first && ahead > 0 { i18n.__("拉取并合并") } else { i18n.__("拉取") },
            Message::RunRemote(RemoteAction::Pull),
            enabled && snapshot.upstream,
            pull_first
        ),
        toolbar_action(
            Icon::CloudUpload,
            if snapshot.upstream { i18n.__("推送") } else { i18n.__("发布分支") },
            Message::RunRemote(RemoteAction::Push),
            enabled && !pull_first && snapshot.remote.is_some() && snapshot.branch.is_some(),
            !pull_first
        ),
        toolbar_action(
            Icon::ArrowRepeat,
            i18n.__("刷新"),
            if history { Message::RefreshRepository } else { Message::ShowHistory(false) },
            !state.loading || !valid,
            false
        ),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    let mut content = column![controls].spacing(9);
    if state.remote_busy {
        let label = i18n.format("正在%s远端更新…", &[i18n.__(state.remote_action.map(remote_action_label).unwrap_or("同步")).into()]).expect("valid repository activity template");
        let spinner = activity_spinner(state.remote_animation_frame as usize, 14.0)
            .style(|theme: &iced::Theme, _| svg::Style { color: Some(theme.palette().text) });
        let position = state.remote_animation_frame as u32 % 40;
        let left = if position <= 20 { position } else { 40 - position } + 1;
        let activity = row![
            Space::new().width(Length::FillPortion(left as u16)),
            container(Space::new().height(3)).width(Length::FillPortion(6)).style(
                |theme: &iced::Theme| container::Style {
                    background: Some(theme.extended_palette().primary.base.color.into()),
                    ..Default::default()
                }
            ),
            Space::new().width(Length::FillPortion((22 - left) as u16)),
        ];
        content = content.push(
            container(
                column![
                    row![
                        container(spinner).center_x(24),
                        text(label).size(14)
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                    activity,
                ]
                .spacing(10),
            )
            .padding(12)
            .width(Length::Fill)
            .style(|theme: &iced::Theme| {
                let palette = theme.extended_palette();
                container::Style {
                    background: Some(palette.primary.weak.color.scale_alpha(0.22).into()),
                    border: Border {
                        width: 1.0,
                        radius: 9.0.into(),
                        color: palette.primary.base.color.scale_alpha(0.5),
                    },
                    ..Default::default()
                }
            }),
        );
    }
    if let Some(error) = &state.error {
        content = content.push(text(error.render(i18n)).size(12));
    }
    container(content).padding([4, 7]).into()
}

fn scroll<'a, External: Clone + 'static>(content: impl Into<Element<'a, Message<External>>>) -> Element<'a, Message<External>> {
    scrollable(container(content).padding([0, 7]).width(Length::Fill))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill)
        .into()
}

fn selected_style(selected: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        let mut style = if selected {
            let status = match status {
                button::Status::Disabled => button::Status::Active,
                status => status,
            };
            primary_action_btn_style(theme, status)
        } else {
            secondary_action_button_style(theme, status)
        };
        style.border.radius = 7.0.into();
        style
    }
}

fn secondary_text_style(theme: &iced::Theme) -> text::Style {
    text::Style { color: Some(theme.palette().text.scale_alpha(0.82)) }
}

pub fn view<'a, External: Clone + 'static>(app: Input<'a, External>) -> Element<'a, Message<External>> {
    let i18n = app.i18n;
    if app.git_repository.repo_path.as_deref()
        != app.context_path.as_deref()
    {
        return container(text(i18n.__("点击刷新读取当前仓库历史")))
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into();
    }
    responsive(move |size| columns(&app, size)).into()
}

fn columns<'a, External: Clone + 'static>(
    app: &Input<'a, External>,
    size: Size,
) -> Element<'a, Message<External>> {
    let spacing = size.width.min(9.0);
    let min_width = ((size.width - spacing) / 2.0).min(140.0);
    let layout = app.history_layout;
    let regions = layout.layout().pane_regions(spacing, min_width, size);
    let copy = history_copy(app.i18n, app.git_repository);
    let grid = pane_grid::PaneGrid::new(layout, |pane, show_commits, _| {
        let content = if *show_commits {
            let width = regions[&pane].width;
            commit_list(app, &copy, width, size.width - width - spacing)
        } else {
            commit_details(app, &copy)
        };
        pane_grid::Content::new(container(content).width(Length::Fill).clip(true))
    })
    .spacing(spacing)
    .min_size(min_width)
    .on_resize(0.0, Message::ResizeHistory)
    .style(|theme| {
        let mut style = pane_grid::default(theme);
        style.hovered_split.width = 2.0;
        style.picked_split.width = 2.0;
        style
    });

    let log_width = regions
        .values()
        .find(|region| region.x == 0.0)
        .map_or(0.0, |region| region.width);
    let divider = row![
        Space::new().width(log_width + ((spacing - 1.0) / 2.0).max(0.0)),
        container(Space::new())
            .width(spacing.min(1.0))
            .height(Length::Fill)
            .style(settings_divider_style),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    stack![grid].push_under(divider).into()
}

fn commit_list<'a, External: Clone + 'static>(
    app: &Input<'a, External>,
    copy: &HistoryCopy,
    log_width: f32,
    detail_width: f32,
) -> Element<'a, Message<External>> {
    let i18n = app.i18n;
    let state = app.git_repository;
    let cells = ((log_width - 34.0) / 7.0).max(10.0) as usize;
    let mut commits = column![text(copy.title).size(12).font(history_title_font())].spacing(6);
    for commit in &state.snapshot.commits {
        let selected = state.selected.as_deref() == Some(&commit.sha);
        let time = chrono::DateTime::from_timestamp(commit.time, 0)
            .map(|time| time.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string())
            .unwrap_or_default();
        let caption = format!("{} · {time}", commit.author);
        let full = format!("{}\n\n{} · {}\n{}", commit.summary, commit.author, time, commit.sha);
        let commit_row = hint(
            button(
                column![
                    SingleLineLabel::new(commit.summary.clone(), 13.0).font(history_title_font()),
                    text(ellipsize(&caption, cells))
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .style(move |theme| {
                            if selected {
                                text::Style::default()
                            } else {
                                secondary_text_style(theme)
                            }
                        }),
                ]
                .spacing(5),
            )
            .width(Length::Fill)
            .padding(9)
            .style(selected_style(selected))
            .on_press(Message::SelectHistoryCommit(commit.sha.clone())),
            full,
            detail_width,
        );
        commits = commits.push(history_actions::with_commit_menu(
            i18n, state, &commit.sha, commit_row,
        ));
    }
    if state.loading || state.snapshot.commits.is_empty() {
        commits = commits.push(text(copy.status.unwrap_or_default()).size(12));
    }
    if state.snapshot.has_more && state.limit < 10_000 {
        commits = commits.push(action(
            Icon::ArrowDown,
            i18n.__("加载更多"),
            Message::LoadMoreHistory,
            !state.loading,
            false,
        ));
    }
    scroll(commits)
}

fn commit_details<'a, External: Clone + 'static>(
    app: &Input<'a, External>,
    copy: &HistoryCopy,
) -> Element<'a, Message<External>> {
    let i18n = app.i18n;
    let state = app.git_repository;
    let hashes = state
        .selected
        .as_deref()
        .map(|sha| history_actions::hashes(i18n, state, sha));
    if state.detail_loading {
        scroll(column![hashes, text(i18n.__("正在加载提交详情…"))].spacing(10))
    } else if let Some(detail) = &state.detail {
        let (subject, body) = detail.message.split_once('\n').unwrap_or((&detail.message, ""));
        let mut files = column![
            column![
                text(subject.trim_end_matches('\r')).size(13).font(history_title_font()),
                hashes,
                (!body.is_empty()).then(|| text(body).size(13).style(secondary_text_style)),
            ]
            .spacing(5),
            text(copy.changed_files.clone().unwrap_or_default())
                .size(11)
                .style(settings_muted_text_style)
        ]
        .spacing(10);
        for (index, file) in detail.files.iter().enumerate() {
            files = files.push((app.history_file)(index, file));
        }
        scroll(files)
    } else {
        scroll(column![hashes, text(i18n.__("选择提交查看变更文件"))].spacing(10))
    }
}

pub struct Input<'a, External: Clone + 'static> {
 pub i18n: I18n,
 pub git_repository: &'a super::repository_ops::RepositoryState,
 pub(crate) history_layout: &'a pane_grid::State<bool>,
 pub repo_available: bool,
 pub context_path: Option<String>,
 pub git_commit_in_progress: bool,
 pub history_file: Box<dyn Fn(usize, &vw_api_git::GitHistoryFileDto) -> Element<'static, Message<External>> + 'a>,
}

pub struct HistoryCopy {
    pub title: &'static str,
    pub status: Option<&'static str>,
    pub changed_files: Option<String>,
}

pub fn history_copy(i18n: I18n, state: &super::repository_ops::RepositoryState) -> HistoryCopy {
    HistoryCopy {
        title: i18n.__("提交历史"),
        status: if state.loading {
            Some(i18n.__("正在加载历史…"))
        } else if state.snapshot.commits.is_empty() {
            Some(i18n.__("暂无提交历史"))
        } else {
            None
        },
        changed_files: state.detail.as_ref().map(|detail| {
            let count = i18n.format("%u 个变更文件", &[detail.files.len().into()])
                .expect("valid repository file count");
            i18n.format("%s · 点击展开差异", &[count.into()])
                .expect("valid repository details hint")
        }),
    }
}
