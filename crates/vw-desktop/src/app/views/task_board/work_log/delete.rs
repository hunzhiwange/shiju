use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_task_board::detail::time_tracking::duration;
use desktop_task_board::work_log::{Deletion, Event};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    danger_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_error_banner, settings_modal_card, settings_modal_header,
    settings_modal_overlay_with_escape, settings_muted_text_style,
};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Font, Length, font};

use super::super::style;

const SEMIBOLD: Font = Font { weight: font::Weight::Semibold, ..Font::DEFAULT };

pub(in crate::app::views::task_board) fn modal<'a>(
    app: &'a App,
    deletion: &'a Deletion,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let close: Message = TaskBoardMessage::WorkLog(Event::CancelDelete).into();
    let header = settings_modal_header(
        text(i18n.__("删除工时记录")).size(18).font(SEMIBOLD),
        settings_close_button(close.clone()),
    );
    let task = column![SingleLineLabel::new(deletion.task_title.clone(), 14.0).font(SEMIBOLD),]
        .extend((deletion.task_id != deletion.task_title).then(|| {
            text(deletion.task_id.as_str()).size(12).style(settings_muted_text_style).into()
        }));
    let work = row![
        text(deletion.date.format("%Y-%m-%d").to_string())
            .size(12)
            .style(settings_muted_text_style),
        text(duration(deletion.seconds)).size(13).font(SEMIBOLD),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let summary = container(column![task.spacing(4), work].spacing(8))
        .padding([10, 12])
        .width(Length::Fill)
        .style(style::filter_group_surface);
    let actions = container(
        row![
            button(text(i18n.__("取消")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe((!deletion.pending).then(|| close.clone())),
            button(text(i18n.__(if deletion.pending { "正在删除…" } else { "删除" })).size(13))
                .padding([7, 12])
                .style(danger_action_btn_style)
                .on_press_maybe(
                    (!deletion.pending)
                        .then(|| { TaskBoardMessage::WorkLog(Event::ConfirmDelete).into() })
                ),
        ]
        .spacing(8),
    )
    .align_right(Length::Fill);
    let card = settings_modal_card(
        column![header, summary]
            .extend(deletion.error.as_deref().map(|error| settings_error_banner(i18n.__(error))))
            .push(actions)
            .spacing(14),
    )
    .width(Length::Fill)
    .max_width(420);
    settings_modal_overlay_with_escape(base, close, card)
}
