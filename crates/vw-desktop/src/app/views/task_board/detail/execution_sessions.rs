use desktop_assets::assets::Icon;
use desktop_task_board::execution_sessions::Event;
use desktop_ui_controls::system_settings_common::{rounded_action_btn_style, settings_modal_card};
use desktop_workspace::views::project::layout::subagents as shared;
use iced::widget::{button, column, row, scrollable};
use iced::{Alignment, Element, Length};
use vw_api_agent_scheduler::AgentSchedulerTaskExecutionDto;

use super::{heading, icon, muted, toolbar_action};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::state::TaskBoardDetailTab;
use crate::app::subagents::execution;
use crate::app::{App, Message};

fn action(event: Event) -> Message {
    TaskBoardMessage::ExecutionSessions(event).into()
}

pub(in crate::app::views::task_board) fn view(app: &App, width: f32) -> Element<'_, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let state = &app.task_board.execution_sessions;
    let loaded = execution::log_scope_matches(app);
    let chat_link = execution::chat_link(app).map(|open| {
        toolbar_action(Icon::Link, i18n.__("在 LLM 聊天中打开")).on_press(open).into()
    });
    let toolbar = shared::panel_header(
        i18n,
        "执行日志",
        chat_link,
        Some(action(Event::Refresh)),
        TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Basic).into(),
    );
    let body: Element<'_, Message> = if let Some(conversation) = execution::view(app) {
        conversation
    } else if !loaded {
        muted(i18n.__("加载中…")).into()
    } else if state.runs.is_empty() {
        muted(i18n.__("暂无执行记录")).into()
    } else {
        scrollable(
            column(state.runs.iter().map(|run| {
                let model = run.model.as_deref().unwrap_or("");
                button(
                    row![
                        icon(Icon::Robot),
                        column![heading(i18n.__("智能体执行"), 14), muted(model)]
                            .spacing(4)
                            .width(Length::Fill),
                        column![muted(status(i18n, run)), muted(run_time(run.started_at_ms.0))]
                            .spacing(4),
                        icon(Icon::ChevronRight),
                    ]
                    .spacing(9)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([10, 12])
                .style(rounded_action_btn_style)
                .on_press(action(Event::Open(run.run_id.clone())))
                .into()
            }))
            .spacing(8)
            .padding([0, 7]),
        )
        .direction(vertical_scroll())
        .height(Length::Fill)
        .into()
    };
    settings_modal_card(column![toolbar, body].spacing(12).height(Length::Fill))
        .padding([12, 14])
        .width(Length::Fixed((width - 32.0).clamp(0.0, 620.0)))
        .height(Length::Fill)
        .into()
}

fn vertical_scroll() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4))
}

fn run_time(timestamp_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(timestamp_ms).filter(|_| timestamp_ms > 0).map_or_else(
        || "—".into(),
        |time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string(),
    )
}

fn status(i18n: I18n, run: &AgentSchedulerTaskExecutionDto) -> &'static str {
    i18n.__(match run.stage.as_str() {
        "succeeded" => "已完成",
        "failed" => "执行失败",
        "canceled" => "已停止",
        "running" => "运行中",
        _ => "等待中",
    })
}
