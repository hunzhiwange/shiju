use desktop_assets::assets::Icon;
use desktop_settings_agents::acp::built_in_agent_display_name;
use desktop_task_board::execution_sessions::{Event, is_active};
use desktop_ui_controls::agent_icons;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::status_animation::activity_spinner;
use desktop_ui_controls::system_settings_common::icons::icon_btn_svg_style;
use desktop_ui_controls::system_settings_common::{
    icon_btn, icon_svg, rounded_action_btn_style, settings_divider, settings_modal_card,
    settings_modal_header, settings_muted_text_style,
};
use iced::widget::{button, column, container, row, scrollable, svg, text};
use iced::{Alignment, Border, Color, Element, Font, Length, Theme};
use vw_api_agent_scheduler::AgentSchedulerTaskExecutionDto;
use vw_api_chat_identity::SessionAgentIdentity;

use super::{
    discussion::{self, comment_execution},
    icon, muted, toolbar_action,
};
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
    let title = row![
        icon_svg(Icon::Robot, 15.0).style(icon_btn_svg_style),
        SingleLineLabel::new(i18n.__("执行日志").to_owned(), 14.0)
            .font(Font { weight: iced::font::Weight::Bold, ..Font::with_name("Noto Sans CJK SC") })
            .shrink(),
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    let close = TaskBoardMessage::SelectDetailTab(TaskBoardDetailTab::Basic).into();
    let actions = row![]
        .extend(chat_link)
        .push(icon_btn(Icon::ArrowRepeat, i18n.__("刷新"), Some(action(Event::Refresh))))
        .push(icon_btn(Icon::X, i18n.__("关闭"), Some(close)))
        .spacing(7)
        .align_y(Alignment::Center);
    let toolbar = column![
        container(settings_modal_header(title, actions)).padding(7),
        settings_divider(),
    ];
    let body = if let Some(conversation) = execution::view(app) {
        conversation
    } else {
        let runs = state
            .runs
            .iter()
            .filter(|_| loaded)
            .map(|run| run_card(app, i18n, run, Event::Open(run.run_id.clone())));
        let comments = app
            .task_board
            .detail
            .data
            .iter()
            .flat_map(|detail| detail.collaboration.comments.iter().rev())
            .filter(|comment| !comment.deleted)
            .filter_map(|comment| {
                let turn = comment.agent_turn.as_ref()?;
                Some(comment_execution::view(app, i18n, &comment.id, turn, true))
            });
        let mut entries = runs.chain(comments).peekable();
        if entries.peek().is_none() {
            muted(i18n.__(if loaded { "暂无执行记录" } else { "加载中…" })).into()
        } else {
            scrollable(column(entries).spacing(8).padding([0, 7]))
                .direction(vertical_scroll())
                .height(Length::Fill)
                .into()
        }
    };
    settings_modal_card(column![toolbar, body].spacing(12).height(Length::Fill))
        .padding([12, 14])
        .width(Length::Fixed((width - 32.0).clamp(0.0, 620.0)))
        .height(Length::Fill)
        .into()
}

pub(super) fn run_card(
    app: &App,
    i18n: I18n,
    run: &AgentSchedulerTaskExecutionDto,
    open: Event,
) -> Element<'static, Message> {
    let status = match run.stage.as_str() {
        "planning" => RunStatus::Starting,
        "running" => RunStatus::Running,
        "succeeded" => RunStatus::Completed,
        "failed" => RunStatus::Failed,
        "canceled" => RunStatus::Stopped,
        _ => RunStatus::Unknown,
    };
    let detail = match status {
        RunStatus::Starting => Some(i18n.__("正在准备执行环境…").to_owned()),
        RunStatus::Running => Some(run.steps.last().map_or_else(
            || i18n.__("等待智能体响应…").to_owned(),
            |step| step_title(i18n, step.index),
        )),
        _ => run_time(run.started_at_ms.0),
    };
    let model = display_model(run.model.as_deref());
    let (title, model, avatar) = match &run.agent_binding {
        Some(binding) => (
            run_agent_title(i18n, binding),
            model,
            run_agent_icon(app, binding, 20.0),
        ),
        None => (model.unwrap_or_else(|| i18n.__("智能体执行")).to_owned(), None, None),
    };
    let duration = if status.is_active() {
        elapsed_seconds(run, crate::app::time::now_ms())
            .map(|seconds| desktop_i18n::chat::elapsed(i18n, seconds))
    } else {
        run.duration_ms.map(|ms| format_duration(i18n, ms))
    };
    RunSummary { title, model: model.map(str::to_owned), status, duration, detail, avatar }.view(
        i18n,
        app.status_animation_frame,
        Some(action(open)),
        true,
    )
}

pub(super) fn display_model(model: Option<&str>) -> Option<&str> {
    model.map(str::trim).filter(|model| !model.is_empty())
}

pub(super) fn run_agent_title(i18n: I18n, binding: &SessionAgentIdentity) -> String {
    let name = binding
        .label
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| match binding.agent.as_str() {
            "main" => i18n.__("默认智能体"),
            agent => agent,
        });
    let Some(backend) = binding.acp_agent.as_deref() else { return name.to_owned() };
    let backend_name = built_in_agent_display_name(backend).unwrap_or(backend);
    if name.eq_ignore_ascii_case(backend_name)
        || name.strip_prefix("acp-").unwrap_or(name).eq_ignore_ascii_case(backend)
    {
        format!("{backend_name} (ACP)")
    } else {
        format!("{backend_name} (ACP) · {name}")
    }
}

pub(super) fn run_agent_icon(
    app: &App,
    binding: &SessionAgentIdentity,
    size: f32,
) -> Option<Element<'static, Message>> {
    if let Some(backend) = binding.acp_agent.as_deref() {
        let icon = app.acp_settings.icons.get(backend).map(String::as_str);
        Some(agent_icons::acp(icon, backend, size))
    } else {
        agent_icons::profile(None, &binding.agent, None, None, size)
    }
}

#[derive(Clone, Copy)]
pub(super) enum RunStatus {
    Queued,
    Starting,
    Running,
    Completed,
    Failed,
    Stopped,
    Unknown,
}

impl RunStatus {
    fn is_active(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Queued => "排队中",
            Self::Starting => "启动中",
            Self::Running => "正在执行",
            Self::Completed => "已完成",
            Self::Failed => "执行失败",
            Self::Stopped => "已停止",
            Self::Unknown => "未知状态",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Queued | Self::Starting => Icon::Clock,
            Self::Running => Icon::ArrowRepeat,
            Self::Completed => Icon::CheckCircle,
            Self::Failed => Icon::XCircle,
            Self::Stopped => Icon::PauseCircle,
            Self::Unknown => Icon::CircleDashed,
        }
    }

    fn color(self, theme: &Theme) -> Color {
        let palette = theme.extended_palette();
        match self {
            Self::Starting | Self::Running => palette.primary.strong.color,
            Self::Completed if palette.is_dark => Color::from_rgb8(134, 214, 161),
            Self::Completed => Color::from_rgb8(32, 116, 67),
            Self::Failed => palette.danger.strong.color,
            _ => settings_muted_text_style(theme).color.unwrap_or(theme.palette().text),
        }
    }
}

pub(super) struct RunSummary {
    pub title: String,
    pub model: Option<String>,
    pub status: RunStatus,
    pub duration: Option<String>,
    pub detail: Option<String>,
    pub avatar: Option<Element<'static, Message>>,
}

impl RunSummary {
    pub(super) fn view(
        self,
        i18n: I18n,
        frame: usize,
        open: Option<Message>,
        bordered: bool,
    ) -> Element<'static, Message> {
        let Self { title, model, status, duration, detail, avatar } = self;
        let status_icon = if status.is_active() {
            activity_spinner(frame, 13.0)
        } else {
            icon_svg(status.icon(), 13.0)
        };
        let status_icon =
            status_icon.style(move |theme, _| svg::Style { color: Some(status.color(theme)) });
        let avatar = avatar.unwrap_or_else(|| {
            icon_svg(Icon::Robot, 20.0)
                .style(move |theme, _| svg::Style { color: Some(status.color(theme)) })
                .into()
        });
        let avatar = container(avatar).center_x(36.0).center_y(36.0).style(move |theme| {
            container::background(status.color(theme).scale_alpha(0.09))
                .border(Border::default().rounded(10))
        });
        let tag = container(
            row![
                status_icon,
                text(i18n.__(status.label())).size(11).wrapping(text::Wrapping::None)
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([3, 7])
        .style(move |theme| {
            container::background(status.color(theme).scale_alpha(0.10))
                .color(status.color(theme))
                .border(Border::default().rounded(6))
        });
        let mut metadata = row![tag].spacing(7).align_y(Alignment::Center);
        if let Some(detail) = match (duration, detail) {
            (Some(duration), Some(detail)) => Some(format!("{duration} · {detail}")),
            (duration, detail) => duration.or(detail),
        } {
            metadata =
                metadata.push(container(SingleLineLabel::new(detail, 11.0)).style(|theme| {
                    container::Style {
                        text_color: settings_muted_text_style(theme).color,
                        ..Default::default()
                    }
                }));
        }
        let title = SingleLineLabel::new(title, 14.0)
            .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
            .shrink();
        let model = model.map(|model| {
            container(SingleLineLabel::new(format!(" · {model}"), 14.0))
                .style(|theme| container::Style {
                    text_color: settings_muted_text_style(theme).color,
                    ..Default::default()
                })
                .into()
        });
        let heading = row![title].extend(model).width(Length::Fill);
        let summary = column![heading, metadata].spacing(4).width(Length::Fill);
        let log = open.map(|message| {
            discussion::with_tooltip(
                button(container(icon(Icon::Journals)).center(16.0))
                    .padding(7)
                    .style(|theme, state| {
                        let mut style = rounded_action_btn_style(theme, state);
                        style.border = style.border.rounded(8);
                        style
                    })
                    .on_press(message),
                i18n.__("查看本次执行日志"),
            )
        });
        let content = row![avatar, summary].extend(log).spacing(8).align_y(Alignment::Center);
        container(content)
            .padding([8, 12])
            .width(Length::Fill)
            .style(move |theme: &Theme| {
                let (color, fill_alpha, border_alpha) = match status {
                    RunStatus::Starting | RunStatus::Running | RunStatus::Completed => {
                        (status.color(theme), 0.045, 0.20)
                    }
                    _ => (theme.palette().text, 0.035, 0.12),
                };
                container::Style {
                    text_color: Some(theme.palette().text),
                    background: Some(color.scale_alpha(fill_alpha).into()),
                    border: Border {
                        color: color.scale_alpha(border_alpha),
                        width: if bordered { 1.0 } else { 0.0 },
                        radius: 12.0.into(),
                    },
                    ..Default::default()
                }
            })
            .into()
    }
}

fn step_title(i18n: I18n, index: u32) -> String {
    i18n.format("步骤 %u", &[(u64::from(index) + 1).into()]).expect("valid execution step number")
}

pub(super) fn format_duration(i18n: I18n, ms: u64) -> String {
    if ms < 1000 {
        i18n.format("%u 毫秒", &[ms.into()]).expect("valid execution duration")
    } else {
        desktop_i18n::chat::elapsed(i18n, ms / 1_000)
    }
}

fn vertical_scroll() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4))
}

fn run_time(timestamp_ms: i64) -> Option<String> {
    chrono::DateTime::from_timestamp_millis(timestamp_ms)
        .filter(|_| timestamp_ms > 0)
        .map(|time| time.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
}

fn elapsed_seconds(run: &AgentSchedulerTaskExecutionDto, now_ms: u64) -> Option<u64> {
    let started = u64::try_from(run.started_at_ms.0).ok()?;
    (is_active(run) && started > 0).then(|| now_ms.saturating_sub(started) / 1_000)
}
