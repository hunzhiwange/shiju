use chrono::{DateTime, Local, NaiveDateTime, TimeZone, Timelike};
use desktop_i18n::I18n;
use desktop_settings_cron::system_settings_cron::date_time::{DateTimePicker, PickerEvent};
use iced::widget::text_editor;
use vw_api_agent_scheduler::{
    AgentSchedulerTaskDetailChange as Change, AgentSchedulerTaskRemainingAdjustment as Adjustment,
    AgentSchedulerTaskTimeTracking as Tracking, AgentSchedulerTaskWorkLog as WorkLog,
    AgentSchedulerTaskWorkLogChange as LogChange, MAX_TASK_DURATION_SECONDS,
    split_duration_seconds, split_optional_duration_seconds,
};
use vw_api_transport::TimestampMs;

pub const FIRST_INPUT_ID: &str = "task-time-tracking-input";
const LOCAL_TIME_FORMAT: &str = "%Y-%m-%d %H:%M";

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
    RequestDelete(String),
    ConfirmDelete,
    CancelDelete,
    Input(Input, String),
    Description(text_editor::Action),
    RemainingMode(RemainingMode),
    OpenDatePicker(Input),
    DatePicker(PickerEvent),
    Close,
    Save,
}

pub struct Editor {
    pub draft: Draft,
    pub error: Option<&'static str>,
    pub overlay: Option<Overlay>,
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

pub enum Overlay {
    DatePicker(Input, DateTimePicker),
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
                estimate: tracking.estimate_seconds().map(duration).unwrap_or_default(),
                remaining: tracking.remaining_override_seconds().map(duration).unwrap_or_default(),
            }),
            error: None,
            overlay: None,
        }
    }

    pub fn new_log(id: String) -> Self {
        Self {
            draft: Draft::Log(LogDraft {
                id,
                revision: None,
                original_start: None,
                start: Local::now().format(LOCAL_TIME_FORMAT).to_string(),
                spent: String::new(),
                description: text_editor::Content::new(),
                remaining_mode: RemainingMode::Auto,
                remaining: String::new(),
            }),
            error: None,
            overlay: None,
        }
    }

    pub fn edit_log(log: &WorkLog) -> Self {
        Self {
            draft: Draft::Log(LogDraft {
                id: log.id.clone(),
                revision: Some(log.revision),
                original_start: Some(log.started_at_ms),
                start: time_input(Some(log.started_at_ms)),
                spent: duration(log.spent_seconds()),
                description: text_editor::Content::with_text(&log.description),
                remaining_mode: RemainingMode::Auto,
                remaining: String::new(),
            }),
            error: None,
            overlay: None,
        }
    }

    pub fn open_date_picker(&mut self, field: Input) {
        if !matches!(field, Input::Start | Input::End) {
            return;
        }
        let Some(value) = self.draft.input_value(field) else {
            return;
        };
        let date = local_time(value).unwrap_or_else(|| Local::now().naive_local());
        self.overlay =
            Some(Overlay::DatePicker(field, DateTimePicker::new(false, date.date(), date.time())));
    }

    pub fn update_date_picker(&mut self, event: PickerEvent) {
        let Some(Overlay::DatePicker(field, picker)) = &mut self.overlay else {
            return;
        };
        match event {
            PickerEvent::Navigate(months) => picker.navigate(months),
            PickerEvent::Date(date) => picker.select(date),
            PickerEvent::Time(time) => picker.set_time(time.hour(), time.minute()),
            PickerEvent::Cancel => self.overlay = None,
            PickerEvent::Confirm => {
                let field = *field;
                let selection =
                    picker.date.and_time(picker.time).format(LOCAL_TIME_FORMAT).to_string();
                self.overlay = None;
                if let Some(value) = self.draft.input_value(field)
                    && !local_time(value)
                        .is_some_and(|time| time.format(LOCAL_TIME_FORMAT).to_string() == selection)
                {
                    *value = selection;
                    self.error = None;
                }
            }
        }
    }
}

impl Draft {
    pub fn input(&mut self, field: Input, value: String) {
        if let Some(target) = self.input_value(field) {
            *target = value;
        }
    }

    fn input_value(&mut self, field: Input) -> Option<&mut String> {
        Some(match (self, field) {
            (Self::Tracking(draft), Input::Start) => &mut draft.start,
            (Self::Tracking(draft), Input::End) => &mut draft.end,
            (Self::Tracking(draft), Input::Estimate) => &mut draft.estimate,
            (Self::Tracking(draft), Input::Remaining) => &mut draft.remaining,
            (Self::Log(draft), Input::Start) => &mut draft.start,
            (Self::Log(draft), Input::Spent) => &mut draft.spent,
            (Self::Log(draft), Input::Remaining) => &mut draft.remaining,
            _ => return None,
        })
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
                let (estimate_minutes, estimate_second_remainder) =
                    split_optional_duration_seconds(optional_seconds(&draft.estimate)?);
                let (remaining_minutes_override, remaining_second_remainder) =
                    split_optional_duration_seconds(optional_seconds(&draft.remaining)?);
                Ok(Change::SetTimeTracking {
                    expected_revision: draft.revision,
                    started_at_ms,
                    ended_at_ms,
                    estimate_minutes,
                    estimate_second_remainder,
                    remaining_minutes_override,
                    remaining_second_remainder,
                })
            }
            Self::Log(draft) => {
                let spent_seconds = optional_seconds(&draft.spent)?
                    .filter(|seconds| *seconds > 0)
                    .ok_or("工时必须大于零。")?;
                let (spent_minutes, spent_second_remainder) = split_duration_seconds(spent_seconds);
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
                        let seconds =
                            optional_seconds(&draft.remaining)?.ok_or("请填写剩余时间调整量。")?;
                        let (minutes, second_remainder) = split_duration_seconds(seconds);
                        if draft.remaining_mode == RemainingMode::Set {
                            Adjustment::Set { minutes, second_remainder }
                        } else {
                            Adjustment::Reduce { minutes, second_remainder }
                        }
                    }
                };
                Ok(Change::SaveWorkLog {
                    log: LogChange {
                        id: draft.id.clone(),
                        expected_revision: draft.revision,
                        started_at_ms,
                        spent_minutes,
                        spent_second_remainder,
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

fn local_time(value: &str) -> Option<NaiveDateTime> {
    let value = value.trim();
    NaiveDateTime::parse_from_str(value, LOCAL_TIME_FORMAT).ok().or_else(|| {
        DateTime::parse_from_rfc3339(value)
            .ok()
            .map(|time| time.with_timezone(&Local).naive_local())
    })
}

pub fn time_input(timestamp: Option<TimestampMs>) -> String {
    timestamp
        .and_then(|value| DateTime::from_timestamp_millis(value.0))
        .map(|time| time.with_timezone(&Local).format(LOCAL_TIME_FORMAT).to_string())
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
    let time = NaiveDateTime::parse_from_str(input, LOCAL_TIME_FORMAT)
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

pub fn duration(seconds: u64) -> String {
    if seconds == 0 {
        return "0m".into();
    }
    [(seconds / 3600, 'h'), (seconds / 60 % 60, 'm'), (seconds % 60, 's')]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, unit)| format!("{count}{unit}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn work_log_type_label(i18n: I18n, log: &WorkLog) -> &'static str {
    if log.agent_run_id.is_some() { "AI" } else { i18n.__("人工") }
}

pub fn work_log_description<'a>(i18n: I18n, log: &'a WorkLog) -> &'a str {
    if log.description.is_empty() && log.reply_comment_id.is_some() {
        i18n.__("评论 LLM 对话")
    } else {
        log.description.as_str()
    }
}

fn optional_seconds(input: &str) -> Result<Option<u64>, &'static str> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }
    parse_seconds(input)
        .map(Some)
        .ok_or("请输入有效工时，例如 8、8.5 或 1h 30m。最多支持 3 位小数。")
}

fn parse_seconds(input: &str) -> Option<u64> {
    let (mut thousandths, mut rest) = parse_duration_number(input)?;
    if rest.is_empty() {
        return whole_seconds(thousandths.checked_mul(3600)?);
    }

    // Keep the fractional seconds of each term until the whole duration is converted.
    let mut milliseconds = 0u64;
    loop {
        let factor = match rest.as_bytes().first()?.to_ascii_lowercase() {
            b'w' => 5 * 8 * 3600,
            b'd' => 8 * 3600,
            b'h' => 3600,
            b'm' => 60,
            b's' => 1,
            _ => return None,
        };
        milliseconds = milliseconds.checked_add(thousandths.checked_mul(factor)?)?;
        let tail = rest[1..].trim_start();
        if tail.is_empty() {
            return whole_seconds(milliseconds);
        }
        (thousandths, rest) = parse_duration_number(tail)?;
    }
}

fn parse_duration_number(input: &str) -> Option<(u64, &str)> {
    let digits = input.bytes().take_while(u8::is_ascii_digit).count();
    let (whole, rest) = input.split_at(digits);
    if let Some(decimal) = rest.strip_prefix('.') {
        let digits = decimal.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=3).contains(&digits) {
            return None;
        }
        let whole = if whole.is_empty() { 0 } else { whole.parse::<u64>().ok()? };
        let fraction = decimal[..digits].parse::<u64>().ok()? * 10u64.pow(3 - digits as u32);
        Some((whole.checked_mul(1000)?.checked_add(fraction)?, decimal[digits..].trim_start()))
    } else {
        Some((whole.parse::<u64>().ok()?.checked_mul(1000)?, rest.trim_start()))
    }
}

fn whole_seconds(milliseconds: u64) -> Option<u64> {
    let seconds = milliseconds / 1000;
    (seconds <= MAX_TASK_DURATION_SECONDS).then_some(seconds)
}

#[cfg(test)]
#[path = "time_tracking_tests.rs"]
mod tests;
