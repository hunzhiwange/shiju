use crate::app::Message;
use crate::app::i18n::I18n;
use desktop_assets::assets::Icon;
use desktop_task_board::creation::subtask_phase_choices;
use iced::widget::{column, row, text};
use iced::{Alignment, Element};

use super::detail::property_rows as ui;

pub(super) fn label(i18n: I18n, phase: Option<u16>) -> String {
    phase.map_or_else(
        || i18n.__("无阶段").to_owned(),
        |number| i18n.sprintf("阶段 %u", &[number.into()]),
    )
}

pub(super) fn waiting(i18n: I18n, phase: u16) -> String {
    i18n.sprintf("等待阶段 %u 完成", &[phase.into()])
}

pub(super) fn options<'a>(
    i18n: I18n,
    current: Option<u16>,
    highest_sibling: u16,
    choose: impl Fn(Option<u16>) -> Message,
) -> Element<'a, Message> {
    let items = column(
        std::iter::once(None).chain(subtask_phase_choices(current, highest_sibling).map(Some)).map(
            |phase| {
                ui::choice(
                    row![ui::mark(Icon::Signpost), text(label(i18n, phase)).size(13)]
                        .spacing(7)
                        .align_y(Alignment::Center),
                    phase == current,
                    Some(choose(phase)),
                )
            },
        ),
    );
    ui::options(items, 250.0)
}
