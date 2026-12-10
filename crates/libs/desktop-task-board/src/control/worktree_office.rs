//! 员工看板的状态摘要与工位分区。

mod floor;
mod room_scene;
mod roster;
mod summary;

use desktop_i18n::I18n;
use desktop_task_executor::executor::state::{
    WorktreePoolSnapshot, WorktreeSlotSnapshot, WorktreeState,
};
use desktop_task_model::TaskStatus;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{Space, column, container, row, text};
use iced::{Border, Color, Element, Font, Length, Radians, Theme, gradient};

use crate::control::ControlView;
use crate::message::TaskBoardMessage as Message;

use self::floor::build_worktree_floor;
use self::roster::employee_roster;
use self::summary::{task_summary, worktree_summary};

const HEADING_FONT: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
const GRID_GAP: f32 = 10.0;

#[derive(Clone, Copy)]
enum Tone {
    Blue,
    Green,
    Amber,
    Red,
    Teal,
    Muted,
}

impl Tone {
    fn color(self, theme: &Theme) -> Color {
        let (light, dark) = match self {
            Self::Blue => ([28, 93, 181], [122, 183, 255]),
            Self::Green => ([23, 116, 79], [107, 215, 165]),
            Self::Amber => ([141, 88, 14], [240, 189, 101]),
            Self::Red => ([168, 50, 64], [250, 146, 156]),
            Self::Teal => ([13, 110, 125], [103, 207, 220]),
            Self::Muted => return theme.palette().text.scale_alpha(0.65),
        };
        let [r, g, b] = if theme.extended_palette().is_dark { dark } else { light };
        Color::from_rgb8(r, g, b)
    }
}

fn worktree_tone(state: WorktreeState) -> Tone {
    match state {
        WorktreeState::Idle => Tone::Green,
        WorktreeState::Busy => Tone::Blue,
        WorktreeState::Tainted => Tone::Red,
        WorktreeState::Recycling => Tone::Amber,
        WorktreeState::Dead => Tone::Muted,
    }
}

fn task_tone(status: TaskStatus) -> Tone {
    match status {
        TaskStatus::Pending | TaskStatus::Running => Tone::Blue,
        TaskStatus::Paused => Tone::Amber,
        TaskStatus::Failed => Tone::Red,
        TaskStatus::CodeComplete | TaskStatus::Completed => Tone::Green,
        TaskStatus::PrSubmitted => Tone::Teal,
        TaskStatus::Pool | TaskStatus::Archived | TaskStatus::Custom(_) => Tone::Muted,
    }
}

fn panel_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(palette.background.weak.color.into()),
        border: Border {
            color: theme.palette().text.scale_alpha(0.12),
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

fn feature_style(theme: &Theme, tone: Tone) -> container::Style {
    let mut style = panel_style(theme);
    let background = theme.extended_palette().background.weak.color;
    let accent = tone.color(theme);
    let tint = Color::from_rgb(
        background.r * 0.88 + accent.r * 0.12,
        background.g * 0.88 + accent.g * 0.12,
        background.b * 0.88 + accent.b * 0.12,
    );
    style.background = Some(
        gradient::Linear::new(Radians(0.95)).add_stop(0.0, tint).add_stop(1.0, background).into(),
    );
    style.border.color = accent.scale_alpha(0.25);
    style
}

fn status_dot<'a>(tone: Tone) -> Element<'a, Message> {
    container(Space::new().width(6).height(6))
        .style(move |theme| {
            container::Style::default()
                .background(tone.color(theme))
                .border(iced::border::rounded(3))
        })
        .into()
}

fn grid<'a>(cells: Vec<Element<'a, Message>>, columns: usize) -> Element<'a, Message> {
    let mut cells = cells.into_iter().peekable();
    let mut rows = column![].spacing(GRID_GAP).width(Length::Fill);
    while cells.peek().is_some() {
        let mut line = row![].spacing(GRID_GAP).width(Length::Fill);
        for _ in 0..columns {
            line = match cells.next() {
                Some(cell) => line.push(cell),
                None => line.push(Space::new().width(Length::FillPortion(1))),
            };
        }
        rows = rows.push(line);
    }
    rows.into()
}

fn active_worktree_slots(snapshot: &WorktreePoolSnapshot) -> Vec<&WorktreeSlotSnapshot> {
    snapshot
        .slots
        .iter()
        .filter(|slot| matches!(slot.state, WorktreeState::Idle | WorktreeState::Busy))
        .collect()
}

fn maintenance_worktree_slots(snapshot: &WorktreePoolSnapshot) -> Vec<&WorktreeSlotSnapshot> {
    snapshot
        .slots
        .iter()
        .filter(|slot| {
            matches!(
                slot.state,
                WorktreeState::Tainted | WorktreeState::Recycling | WorktreeState::Dead
            )
        })
        .collect()
}

fn visible_task_status_count(app: &ControlView<'_>, status: TaskStatus) -> usize {
    app.task_board_tasks
        .iter()
        .filter(|task| !task.deleted && !task.archived && task.status == status)
        .count()
}

pub(super) fn build_employee_office<'a>(
    app: &ControlView<'a>,
    snapshot: Option<&'a WorktreePoolSnapshot>,
    loading: bool,
) -> Element<'a, Message> {
    let floor = if let Some(snapshot) = snapshot {
        build_worktree_pixel_office(app, snapshot)
    } else {
        let i18n = I18n::new(app.desktop_locale);
        let label = i18n.__(if loading { "加载中…" } else { "暂无工位数据" });
        container(text(label).size(13).style(settings_muted_text_style))
            .center_x(Length::Fill)
            .center_y(112)
            .style(panel_style)
            .into()
    };
    column![employee_roster(app, snapshot), floor].spacing(18).width(Length::Fill).into()
}

fn build_worktree_pixel_office<'a>(
    app: &ControlView<'a>,
    snapshot: &'a WorktreePoolSnapshot,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let recycle_status = app.task_board_worktree_slot_recycle_in_flight.then(|| {
        let label = i18n
            .format(
                "正在回收 worktree%s",
                &[super::helpers::running_dots(runtime_time::now_ms()).into()],
            )
            .expect("valid action template");
        text(label).size(12).style(settings_muted_text_style)
    });
    column![
        worktree_summary(i18n, app.viewport_width, snapshot),
        task_summary(i18n, app),
        recycle_status,
        build_worktree_floor(
            app,
            active_worktree_slots(snapshot),
            maintenance_worktree_slots(snapshot)
        ),
    ]
    .spacing(16)
    .width(Length::Fill)
    .into()
}

#[cfg(test)]
#[path = "worktree_office_tests.rs"]
mod worktree_office_tests;
