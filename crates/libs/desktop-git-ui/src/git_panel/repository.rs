//! 历史日志和只读文件手风琴；所有仓库数据由网关提供。
use desktop_i18n::I18n;
use desktop_assets::assets::Icon;
use super::repository_ops::{RemoteAction, remote_action_label};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_muted_text_style,
};
use super::messages::UiMessage as Message;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, column, container, responsive, row, scrollable, svg, text, tooltip};
use iced::{Alignment, Border, Color, Element, Font, Length, font};
use unicode_width::UnicodeWidthChar;

#[path = "repository_history_actions.rs"]
mod history_actions;

const HISTORY_TITLE_FONT: Font =
    Font { weight: font::Weight::Bold, ..Font::with_name("Noto Sans CJK SC") };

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

fn action<External: Clone + 'static>(
    icon: Icon,
    label: &str,
    message: Message<External>,
    enabled: bool,
    primary: bool,
) -> Element<'static, Message<External>> {
    button(
        row![
            icon_svg(icon, 14.0).style(move |theme: &iced::Theme, _| iced::widget::svg::Style {
                color: Some(if !enabled {
                    theme.palette().text.scale_alpha(0.45)
                } else if primary {
                    Color::WHITE
                } else {
                    theme.palette().text
                }),
            }),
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
            let mut style = rounded_action_btn_style(theme, status);
            if !enabled {
                style.text_color = style.text_color.scale_alpha(0.45);
            }
            style
        }
    })
    .on_press_maybe(enabled.then_some(message))
    .into()
}

pub fn toolbar<External: Clone + 'static>(app: &Input<'_, External>) -> Element<'static, Message<External>> {
    let i18n = app.i18n;
    if !app.repo_available {
        return container(action(Icon::Pencil, i18n.__("变更"), Message::ShowHistory(false), true, true))
            .padding([4, 7])
            .into();
    }
    let state = app.git_repository;
    let valid = state.repo_path.as_deref()
        == app.context_path.as_deref();
    let enabled = valid && !state.loading && !state.remote_busy && !app.git_commit_in_progress;
    let snapshot = &state.snapshot;
    let counts = if valid {
        snapshot
            .ahead_behind
            .map(|(ahead, behind)| format!("↑{ahead} ↓{behind}"))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let controls = row![
        action(Icon::Pencil, i18n.__("变更"), Message::ShowHistory(false), true, !state.history),
        action(Icon::Clock, i18n.__("历史"), Message::ShowHistory(true), true, state.history),
        Space::new().width(Length::Fill),
        text(counts).size(12).style(settings_muted_text_style),
        action(
            Icon::ArrowRepeat,
            i18n.__("获取"),
            Message::RunRemote(RemoteAction::Fetch),
            enabled && snapshot.remote.is_some(),
            false
        ),
        action(
            Icon::CloudDownload,
            i18n.__("拉取"),
            Message::RunRemote(RemoteAction::Pull),
            enabled && snapshot.upstream,
            false
        ),
        action(
            Icon::CloudUpload,
            if snapshot.upstream { i18n.__("推送") } else { i18n.__("发布分支") },
            Message::RunRemote(RemoteAction::Push),
            enabled && snapshot.remote.is_some() && snapshot.branch.is_some(),
            true
        ),
        action(
            Icon::ArrowRepeat,
            i18n.__("刷新"),
            Message::RefreshRepository,
            !state.loading || !valid,
            false
        ),
    ]
    .spacing(6)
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
            // Rows are enabled, but Iced uses Disabled before the first redraw event.
            let status = match status {
                button::Status::Disabled => button::Status::Active,
                status => status,
            };
            primary_action_btn_style(theme, status)
        } else {
            rounded_action_btn_style(theme, status)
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
    responsive(move |size| columns(&app, size.width)).into()
}

fn columns<'a, External: Clone + 'static>(app: &Input<'a, External>, width: f32) -> Element<'a, Message<External>> {
    let i18n = app.i18n;
    let copy = history_copy(i18n, app.git_repository);
    let log_width = (width * 0.23).clamp(140.0, 240.0);
    let state = app.git_repository;
    let cells = ((log_width - 34.0) / 7.0).max(10.0) as usize;
    let mut commits = column![text(copy.title).size(12).font(HISTORY_TITLE_FONT)].spacing(6);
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
                    SingleLineLabel::new(commit.summary.clone(), 13.0).font(HISTORY_TITLE_FONT),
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
            width - log_width,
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
    let hashes = state
        .selected
        .as_deref()
        .map(|sha| history_actions::hashes(i18n, state, sha));
    let details: Element<'_, Message<External>> = if state.detail_loading {
        scroll(column![hashes, text(i18n.__("正在加载提交详情…"))].spacing(10))
    } else if let Some(detail) = &state.detail {
        let (subject, body) = detail.message.split_once('\n').unwrap_or((&detail.message, ""));
        let mut files = column![
            column![
                text(subject.trim_end_matches('\r')).size(13).font(HISTORY_TITLE_FONT),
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
    };
    row![container(scroll(commits)).width(log_width), container(details).width(Length::Fill)]
        .spacing(8)
        .height(Length::Fill)
        .into()
}

/// Borrowed inputs used by this view.
pub struct Input<'a, External: Clone + 'static> {
 pub i18n: I18n,
 pub git_repository: &'a super::repository_ops::RepositoryState,
 pub repo_available: bool,
 pub context_path: Option<String>,
 pub git_commit_in_progress: bool,
 pub history_file: Box<dyn Fn(usize, &vw_api_git::GitHistoryFileDto) -> Element<'static, Message<External>> + 'a>,
}

/// Presentation is resolved on each redraw; repository payloads remain untouched.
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
