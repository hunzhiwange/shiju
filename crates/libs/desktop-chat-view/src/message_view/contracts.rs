use session_ui_types::ProcessingTiming;

pub use session_ui_types::{
    COMPACTION_CANCELLED_TEXT, COMPACTION_COMPLETED_TEXT, COMPACTION_FAILED_TEXT,
    COMPACTION_STARTED_TEXT, TODO_CONTINUATION_TEXT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionStatusCardContract {
    pub horizontal_alignment: iced::alignment::Horizontal,
    pub vertical_alignment: iced::alignment::Vertical,
    pub uses_default_font: bool,
}

pub fn compaction_status_card_contract(content: &str) -> Option<CompactionStatusCardContract> {
    matches!(
        content,
        COMPACTION_STARTED_TEXT
            | COMPACTION_COMPLETED_TEXT
            | COMPACTION_FAILED_TEXT
            | COMPACTION_CANCELLED_TEXT
    )
    .then_some(CompactionStatusCardContract {
        horizontal_alignment: iced::alignment::Horizontal::Center,
        vertical_alignment: iced::alignment::Vertical::Center,
        uses_default_font: true,
    })
}
pub fn message_footer_padding(is_user: bool) -> iced::Padding {
    if is_user { [0, 6].into() } else { iced::Padding::ZERO }
}

pub fn processing_duration_label(
    i18n: desktop_i18n::I18n,
    timing: Option<&ProcessingTiming>,
    live_elapsed_ms: Option<u64>,
) -> Option<String> {
    let timing = timing?;
    let elapsed_ms = if let Some(completed_ms) = timing.completed_ms {
        timing
            .processing_elapsed_ms
            .unwrap_or_else(|| completed_ms.saturating_sub(timing.started_ms))
    } else {
        live_elapsed_ms?
    };
    let total_seconds = elapsed_ms / 1_000;
    let hours = total_seconds / 3_600;
    let minutes = total_seconds % 3_600 / 60;
    let seconds = total_seconds % 60;
    let duration = if hours > 0 {
        format!("{hours}h {minutes}m {seconds}s")
    } else if minutes > 0 {
        format!("{minutes}m {seconds}s")
    } else {
        format!("{seconds}s")
    };
    Some(i18n.format("已处理 %s", &[duration.into()]).expect("valid duration template"))
}

use desktop_session::session_gateway::changes::{
    CardAction, ChangeContext, SessionChangeCounts, SessionChangeCoverage,
};

pub fn open_change_card(context: &ChangeContext, turn: &str, file: Option<&str>) -> CardAction {
    CardAction::Open {
        context: context.clone(),
        turn: turn.to_owned(),
        file: file.map(str::to_owned),
    }
}

/// Keep standalone coverage notices in the Git view, out of the chat timeline.
pub fn show_change_card(_coverage: SessionChangeCoverage, files: usize) -> bool {
    files != 0
}

pub fn change_record_unavailable(coverage: SessionChangeCoverage, files: usize) -> bool {
    coverage == SessionChangeCoverage::Unavailable
        || (coverage == SessionChangeCoverage::Partial && files == 0)
}

pub fn change_total(
    counts: impl IntoIterator<Item = Option<SessionChangeCounts>>,
) -> Option<SessionChangeCounts> {
    counts.into_iter().try_fold(
        SessionChangeCounts { additions: 0, deletions: 0 },
        |total, item| {
            let item = item?;
            Some(SessionChangeCounts {
                additions: total.additions.checked_add(item.additions)?,
                deletions: total.deletions.checked_add(item.deletions)?,
            })
        },
    )
}

pub(crate) const COLLAPSED_FILES: usize = 5;

/// Estimate only the flow content. The hover overlay is measured independently.
pub fn change_card_height(files: usize, expanded: bool, coverage: SessionChangeCoverage) -> f32 {
    if !show_change_card(coverage, files) {
        return 0.0;
    }
    let rows = if expanded { files } else { files.min(COLLAPSED_FILES) };
    let header = 40.0;
    let toggle = if files > COLLAPSED_FILES { 38.0 } else { 0.0 };
    let notice = if change_record_unavailable(coverage, files) { 22.0 } else { 0.0 };
    22.0 + header + toggle + notice + rows as f32 * 35.0
}
