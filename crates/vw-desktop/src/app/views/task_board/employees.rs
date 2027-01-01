use super::style::{PANEL_INSET, dark_tooltip, muted_icon, panel_heading, quiet_action};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::control::{ControlView, build_employee_office};
use desktop_task_model::agent_activity::AgentEntry;
use desktop_ui_controls::system_settings_common::{
    icon_svg, settings_muted_text_style, settings_panel_style,
};
use iced::widget::{button, column, container, responsive, row, scrollable, text};
use iced::{Alignment, Element, Length, Padding};

pub(super) fn view(app: &App, sidebar_visible: bool) -> Element<'_, Message> {
    let board = &app.task_board;
    let locale = app.general_settings.desktop_locale;
    let i18n = I18n::new(locale);
    responsive(move |size| {
        let inset = if size.width < 600.0 { 12.0 } else { PANEL_INSET };
        let width = (size.width - 2.0 * inset).max(0.0);
        let close = dark_tooltip(
            button(icon_svg(Icon::X, 16.0).style(muted_icon))
                .padding([6, 7])
                .style(quiet_action)
                .on_press(TaskBoardMessage::ToggleWorktreePixelOffice(false).into()),
            i18n.__("返回工作"),
        );
        let header = row![
            panel_heading(Icon::Grid1x2, i18n.__("员工看板")),
            (!sidebar_visible).then(|| super::work_sidebar::work_buttons(app, i18n)),
            close,
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(Padding::ZERO.left(inset).right(inset));

        let office = if app.board_project().is_some() {
            build_employee_office(
                &ControlView {
                    desktop_locale: locale,
                    viewport_width: width,
                    task_board_tasks: &board.task_board_tasks,
                    task_board_settings: &board.task_board_settings,
                    task_board_worktree_slot_recycle_in_flight: board
                        .task_board_worktree_slot_recycle_in_flight,
                    agent_entries: app
                        .agents_settings
                        .entries
                        .iter()
                        .map(|entry| AgentEntry {
                            key: &entry.key,
                            label: &entry.label,
                            enabled: entry.enabled,
                        })
                        .collect(),
                },
                board.task_board_worktree_snapshot.as_ref(),
                board.task_board_worktree_snapshot_loading,
            )
            .map(|msg| Message::TaskBoard(Box::new(msg)))
        } else {
            container(text(i18n.__("请先打开项目")).size(13).style(settings_muted_text_style))
                .center_x(Length::Fill)
                .center_y(112)
                .style(|theme| {
                    let mut style = settings_panel_style(theme);
                    style.border.radius = 9.0.into();
                    style.shadow = Default::default();
                    style
                })
                .into()
        };
        let body = scrollable(container(office).padding(Padding {
            top: 1.0,
            bottom: 16.0,
            left: inset,
            right: inset,
        }))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4).margin(1),
        ))
        .width(Length::Fill)
        .height(Length::Fill);
        column![header, body].spacing(14).padding(Padding::ZERO.top(12)).into()
    })
    .into()
}
