use super::progress::{in_scope, is_completed};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::views::task_board::detail::{display_author, property_rows};
use crate::app::{App, Message};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    settings_muted_text_style, settings_segment_button_style,
};
use iced::widget::{Space, button, column, container, progress_bar, row, text};
use iced::{Alignment, Color, Element, Length};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Count {
    completed: usize,
    total: usize,
}

impl Count {
    fn add(&mut self, completed: bool) {
        self.total += 1;
        self.completed += usize::from(completed);
    }
}

pub(super) fn view(app: &App, i18n: I18n, by_label: bool) -> Element<'_, Message> {
    let board = &app.task_board;
    let mut content = column![axis(i18n, by_label)].spacing(7).width(Length::Fill);
    if board.task_board_loading && board.task_board_tasks.is_empty() {
        return content
            .push(text(i18n.__("加载中")).size(12).style(settings_muted_text_style))
            .into();
    }
    let workflow = board.task_board_settings.workflow();
    let mut groups: BTreeMap<&str, Count> = BTreeMap::new();
    for task in board.task_board_tasks.iter().filter(|task| in_scope(task, workflow.as_ref())) {
        let completed = is_completed(task, workflow.as_ref());
        if by_label {
            let labels = task.label_ids.iter().map(String::as_str).collect::<BTreeSet<_>>();
            if labels.is_empty() {
                groups.entry("").or_default().add(completed);
            }
            for id in labels {
                groups.entry(id).or_default().add(completed);
            }
        } else {
            groups.entry(task.assignee.trim()).or_default().add(completed);
        }
    }
    let mut groups = groups.into_iter().collect::<Vec<_>>();
    groups.sort_unstable_by_key(|(id, count)| (id.is_empty(), Reverse(count.total), *id));

    if groups.is_empty() {
        return content
            .push(text(i18n.__("暂无任务")).size(12).style(settings_muted_text_style))
            .into();
    }

    for (id, count) in groups {
        let (marker, name, agent) = if by_label {
            let label = board.task_labels.iter().find(|label| label.id == id);
            let color = label.map(property_rows::label_color);
            let name = label.map_or_else(
                || if id.is_empty() { i18n.__("无标签") } else { id },
                |label| label.name.as_str(),
            );
            (label_marker(color), name, false)
        } else {
            let agent = app
                .agents_settings
                .entries
                .iter()
                .find(|agent| id == agent.key || id == agent.label);
            let name = if id.is_empty() {
                i18n.__("无负责人")
            } else {
                agent
                    .map(|agent| agent.label.as_str())
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| display_author(i18n, id))
            };
            (property_rows::assignee_avatar(app, i18n, id), name, agent.is_some())
        };
        let mut label = row![SingleLineLabel::new(name.to_owned(), 12.0)]
            .align_y(Alignment::Center)
            .spacing(4)
            .width(Length::Fill);
        if agent {
            label = label.push(
                container(text(i18n.__("智能体")).size(10).style(settings_muted_text_style))
                    .padding([1, 4])
                    .style(super::super::style::filter_chip_surface),
            );
        }
        content = content.push(
            row![
                container(marker).center(20),
                label,
                progress_bar(0.0..=count.total as f32, count.completed as f32)
                    .length(48)
                    .girth(5)
                    .style(progress_bar::primary),
                text(format!("{}/{}", count.completed, count.total))
                    .size(11)
                    .style(settings_muted_text_style)
                    .width(Length::Fixed(44.0))
                    .align_x(Alignment::End),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    content.into()
}

fn axis(i18n: I18n, by_label: bool) -> Element<'static, Message> {
    let choices = [(false, "负责人"), (true, "标签")].map(|(labels, label)| {
        button(text(i18n.__(label)).size(12).width(Length::Fill).align_x(Alignment::Center))
            .width(Length::Fill)
            .padding([5, 6])
            .style(move |theme, status| {
                let mut style = settings_segment_button_style(theme, status, labels == by_label);
                style.border.radius = 6.0.into();
                style
            })
            .on_press(TaskBoardMessage::ShowWorkProjectLabelBreakdown(labels).into())
            .into()
    });
    container(row(choices).spacing(3)).padding(3).style(super::super::style::sidebar_surface).into()
}

fn label_marker(color: Option<Color>) -> Element<'static, Message> {
    container(Space::new())
        .width(9)
        .height(9)
        .style(move |theme: &iced::Theme| container::Style {
            background: color.map(Into::into),
            border: iced::Border {
                color: color.unwrap_or_else(|| theme.palette().text.scale_alpha(0.45)),
                width: 1.0,
                radius: 5.0.into(),
            },
            ..Default::default()
        })
        .into()
}
