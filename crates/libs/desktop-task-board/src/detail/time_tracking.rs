use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskRemainingAdjustment as Adjustment,
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
    AgentSchedulerTaskWorkLogChange as LogChange,
};
use vw_api_transport::TimestampMs;

pub const FIRST_INPUT_ID: &str = "task-time-tracking-input";

#[derive(Debug, Clone, Copy)]
pub enum Input {
    Start,
    End,
    Estimate,
    Remaining,
    Spent,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RemainingMode {
    #[default]
    Auto,
    Keep,
    Set,
    Reduce,
}

#[derive(Debug, Clone)]
pub enum Event {
    EditTracking,
    AddLog,
    EditLog(String),
    Input(Input, String),
    Description(text_editor::Action),
    RemainingMode(RemainingMode),
    Close,
    Save,
}

pub struct Editor {
    pub draft: Draft,
    pub error: Option<&'static str>,
}

pub enum Draft {
    Tracking(TrackingDraft),
    Log(LogDraft),
}

pub struct TrackingDraft {
    revision: u32,
    original_start: Option<TimestampMs>,
    original_end: Option<TimestampMs>,
    pub start: String,
    pub end: String,
    pub estimate: String,
    pub remaining: String,
}

pub struct LogDraft {
    id: String,
    revision: Option<u32>,
    original_start: Option<TimestampMs>,
    pub start: String,
    pub spent: String,
    pub description: text_editor::Content,
    pub remaining_mode: RemainingMode,
    pub remaining: String,
}

impl Editor {
    pub fn tracking(tracking: &Tracking) -> Self {
        Self {
            draft: Draft::Tracking(TrackingDraft {
                revision: tracking.revision,
                original_start: tracking.started_at_ms,
                original_end: tracking.ended_at_ms,
                start: time_input(tracking.started_at_ms),
                end: time_input(tracking.ended_at_ms),
                estimate: tracking
                    .estimate_minutes
                    .map(|m| duration(u64::from(m)))
                    .unwrap_or_default(),
                remaining: tracking
                    .remaining_minutes_override
                    .map(|m| duration(u64::from(m)))
                    .unwrap_or_default(),
            }),
            error: None,
        }
    }

    pub fn new_log(id: String) -> Self {
        Self {
            draft: Draft::Log(LogDraft {
                id,
                revision: None,
                original_start: None,
                start: Local::now().format("%Y-%m-%d %H:%M").to_string(),
                spent: String::new(),
                description: text_editor::Content::new(),
                remaining_mode: RemainingMode::Auto,
                remaining: String::new(),
            }),
            error: None,
        }
    }

    pub fn edit_log(log: &WorkLog) -> Self {
        Self {
            draft: Draft::Log(LogDraft {
                id: log.id.clone(),
                revision: Some(log.revision),
                original_start: Some(log.started_at_ms),
                start: time_input(Some(log.started_at_ms)),
                spent: duration(u64::from(log.spent_minutes)),
                description: text_editor::Content::with_text(&log.description),
                remaining_mode: RemainingMode::Auto,
                remaining: String::new(),
            }),
            error: None,
        }
    }
}

impl Draft {
    pub fn input(&mut self, field: Input, value: String) {
        let target = match (self, field) {
            (Self::Tracking(draft), Input::Start) => &mut draft.start,
            (Self::Tracking(draft), Input::End) => &mut draft.end,
            (Self::Tracking(draft), Input::Estimate) => &mut draft.estimate,
            (Self::Tracking(draft), Input::Remaining) => &mut draft.remaining,
            (Self::Log(draft), Input::Start) => &mut draft.start,
            (Self::Log(draft), Input::Spent) => &mut draft.spent,
            (Self::Log(draft), Input::Remaining) => &mut draft.remaining,
            _ => return,
        };
        *target = value;
    }

    pub fn change(&self) -> Result<Change, &'static str> {
        match self {
            Self::Tracking(draft) => {
                let started_at_ms = optional_time(&draft.start, draft.original_start)?;
                let ended_at_ms = optional_time(&draft.end, draft.original_end)?;
                if let (Some(start), Some(end)) = (started_at_ms, ended_at_ms)
                    && start.0 > end.0
                {
                    return Err("结束时间不能早于开始时间。");
                }
                Ok(Change::SetTimeTracking {
                    expected_revision: draft.revision,
                    started_at_ms,
                    ended_at_ms,
                    estimate_minutes: optional_minutes(&draft.estimate)?,
                    remaining_minutes_override: optional_minutes(&draft.remaining)?,
                })
            }
            Self::Log(draft) => {
                let spent_minutes = optional_minutes(&draft.spent)?
                    .filter(|minutes| *minutes > 0)
                    .ok_or("工时必须大于零。")?;
                let started_at_ms =
                    optional_time(&draft.start, draft.original_start)?.ok_or("请填写开始时间。")?;
                let description = draft.description.text().trim().to_owned();
                if description.chars().count() > 4000 {
                    return Err("工作描述最多 4,000 字符。");
                }
                let remaining = match draft.remaining_mode {
                    RemainingMode::Auto => Adjustment::Auto,
                    RemainingMode::Keep => Adjustment::Keep,
                    RemainingMode::Set | RemainingMode::Reduce => {
                        let minutes =
                            optional_minutes(&draft.remaining)?.ok_or("请填写剩余时间调整量。")?;
                        if draft.remaining_mode == RemainingMode::Set {
                            Adjustment::Set { minutes }
                        } else {
                            Adjustment::Reduce { minutes }
                        }
                    }
                };
                Ok(Change::SaveWorkLog {
                    log: LogChange {
                        id: draft.id.clone(),
                        expected_revision: draft.revision,
                        started_at_ms,
                        spent_minutes,
                        description,
                        remaining,
                    },
                })
            }
        }
    }
}

impl LogDraft {
    pub fn is_edit(&self) -> bool {
        self.revision.is_some()
    }
}

pub fn time_input(timestamp: Option<TimestampMs>) -> String {
    timestamp
        .and_then(|value| DateTime::from_timestamp_millis(value.0))
        .map(|time| time.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn optional_time(
    input: &str,
    original: Option<TimestampMs>,
) -> Result<Option<TimestampMs>, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    if original.is_some() && time_input(original) == input {
        return Ok(original);
    }
    let time = NaiveDateTime::parse_from_str(input, "%Y-%m-%d %H:%M")
        .ok()
        .and_then(|time| Local.from_local_datetime(&time).single())
        .map(|time| TimestampMs(time.timestamp_millis()))
        .or_else(|| {
            DateTime::parse_from_rfc3339(input)
                .ok()
                .map(|time| TimestampMs(time.timestamp_millis()))
        });
    time.map(Some).ok_or("请输入有效的日期和时间，格式为 YYYY-MM-DD HH:mm。")
}

pub fn duration(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

fn optional_minutes(input: &str) -> Result<Option<u32>, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    parse_minutes(input).map(Some).ok_or("请输入有效工时，例如 1h 30m。")
}

fn parse_minutes(mut input: &str) -> Option<u32> {
    let mut total = 0u32;
    while !input.is_empty() {
        let digits = input.bytes().take_while(u8::is_ascii_digit).count();
        let count = input[..digits].parse::<u32>().ok()?;
        let rest = input[digits..].trim_start();
        let factor = match rest.as_bytes().first()?.to_ascii_lowercase() {
            b'w' => 5 * 8 * 60,
            b'd' => 8 * 60,
            b'h' => 60,
            b'm' => 1,
            _ => return None,
        };
        total = total.checked_add(count.checked_mul(factor)?)?;
        input = rest[1..].trim_start();
    }
    Some(total)
}
