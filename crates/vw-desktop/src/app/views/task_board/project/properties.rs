use super::super::detail::property_rows;
use super::super::work_filter_scope::progress_presentation;
use crate::app::components::system_settings::task_settings::catalog::color_dot;
use crate::app::components::system_settings_common::settings_muted_text_style;
use crate::app::i18n::I18n;
use crate::app::message::ProjectMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_workspace::project_message::edit::ProjectEditTab;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};

pub(super) fn view<'a>(app: &'a App, i18n: I18n, path: &'a str) -> Element<'a, Message> {
    let board = &app.task_board;
    let progress = board.work_project_progress.map(|progress| {
        let (label, color) = progress_presentation(progress);
        let value = property_rows::value(color_dot(color, 8.0), i18n.__(label), false);
        property(i18n.__("项目状态"), container(value).padding([5, 7]))
    });

    let workflow = board
        .task_board_settings
        .workflow()
        .unwrap_or_else(|| desktop_task_model::default_task_workflow().into());
    let value = property_rows::value(
        property_rows::mark(Icon::GitBranch),
        i18n.__(workflow.label()),
        false,
    );
    let open_workflow_settings = Message::Batch(vec![
        Message::Project(ProjectMessage::ProjectEditOpened(path.to_owned())),
        Message::Project(ProjectMessage::ProjectEditTabSelected(ProjectEditTab::Scheduling)),
    ]);
    let workflow = property_rows::trigger(value, Some(open_workflow_settings), false);

    column(progress)
        .push(property(i18n.__("任务工作流"), workflow))
        .width(Length::Fill)
        .spacing(2)
        .into()
}

fn property<'a>(label: &'a str, value: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    row![
        container(
            text(label)
                .size(13)
                .style(settings_muted_text_style)
                .wrapping(text::Wrapping::WordOrGlyph),
        )
        .width(Length::FillPortion(2)),
        container(value).width(Length::FillPortion(3)),
    ]
    .spacing(6)
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}
