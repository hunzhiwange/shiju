use chrono::{DateTime, Datelike, Days, Local, NaiveDate, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};

use super::custom_sections::CustomSectionsCatalog;
use super::session_row::SessionRowStatus;
use super::task_status_group::TaskStatusGroup;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Placement {
    #[default]
    Active,
    Snoozed(Option<u64>),
    Settled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowUp {
    pub placement: Placement,
    pub changed_ms: u64,
    pub auto_settle: bool,
}

impl FollowUp {
    pub fn effective(self, now: u64, updated: u64, status: SessionRowStatus) -> Placement {
        if status == SessionRowStatus::NeedsConfirmation {
            return Placement::Active;
        }
        match self.placement {
            Placement::Snoozed(Some(until)) if until <= now => Placement::Active,
            Placement::Snoozed(_)
                if updated > self.changed_ms && status != SessionRowStatus::Running =>
            {
                Placement::Active
            }
            Placement::Settled
                if updated > self.changed_ms
                    || matches!(
                        status,
                        SessionRowStatus::Running | SessionRowStatus::Queued(_)
                    ) =>
            {
                Placement::Active
            }
            Placement::Active
                if self.auto_settle
                    && status == SessionRowStatus::Idle
                    && now.saturating_sub(updated.max(self.changed_ms)) >= 7 * 86_400_000 =>
            {
                Placement::Settled
            }
            other => other,
        }
    }
}

impl CustomSectionsCatalog {
    pub fn menu_follow_up(&self, id: &str, updated: u64, status: SessionRowStatus) -> FollowUp {
        let mut follow = self.follow_up.get(id).copied().unwrap_or_default();
        follow.placement = follow.effective(runtime_time::now_ms(), updated, status);
        follow
    }

    pub fn session_group(
        &self,
        session: &session_info::Info,
        pinned: bool,
        status: SessionRowStatus,
    ) -> TaskStatusGroup {
        if !session.is_first_response_pending()
            && let Some(follow) = self.follow_up.get(&session.id)
        {
            match follow.effective(runtime_time::now_ms(), session.time.updated, status) {
                Placement::Snoozed(_) => return TaskStatusGroup::Snoozed,
                Placement::Settled => return TaskStatusGroup::Settled,
                Placement::Active => {}
            }
        }
        TaskStatusGroup::classify(pinned, session.is_first_response_pending(), status)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presets {
    pub hours: [u16; 2],
    pub evening: NaiveTime,
    pub morning: NaiveTime,
}

impl Default for Presets {
    fn default() -> Self {
        Self {
            hours: [1, 3],
            evening: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            morning: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Delay {
    Minutes(u32),
    Evening,
    Tomorrow,
    NextWeek,
    Date(NaiveDate, NaiveTime),
}

impl Delay {
    pub fn deadline(self, now: DateTime<Local>, presets: Presets) -> Option<u64> {
        let today = now.date_naive();
        let local = |day: NaiveDate, time: NaiveTime| {
            Local.from_local_datetime(&day.and_time(time)).single()
        };
        let due = match self {
            Self::Minutes(count) => {
                now.checked_add_signed(chrono::Duration::minutes(i64::from(count)))?
            }
            Self::Evening => local(today, presets.evening)?,
            Self::Tomorrow => local(today.succ_opt()?, presets.morning)?,
            Self::NextWeek => {
                let days = 7 - today.weekday().num_days_from_monday() as u64;
                local(today.checked_add_days(Days::new(days))?, presets.morning)?
            }
            Self::Date(day, time) => local(day, time)?,
        };
        (due > now).then_some(due.timestamp_millis() as u64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Date,
    Duration,
    Presets,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Minutes,
    Hours,
    Days,
}

#[derive(Debug, Clone)]
pub struct SnoozeModal {
    pub session_id: String,
    pub mode: Mode,
    pub date: String,
    pub time: String,
    pub amount: String,
    pub unit: Unit,
    pub presets: [String; 4],
}

impl SnoozeModal {
    pub fn new(session_id: String, presets: Presets) -> Self {
        let next = Local::now() + chrono::Duration::hours(1);
        Self {
            session_id,
            mode: Mode::Date,
            date: next.format("%Y-%m-%d").to_string(),
            time: next.format("%H:%M").to_string(),
            amount: "2".into(),
            unit: Unit::Hours,
            presets: [
                presets.hours[0].to_string(),
                presets.hours[1].to_string(),
                presets.evening.format("%H:%M").to_string(),
                presets.morning.format("%H:%M").to_string(),
            ],
        }
    }

    pub fn parsed_presets(&self) -> Option<Presets> {
        let hours = [self.presets[0].parse().ok()?, self.presets[1].parse().ok()?];
        if hours[0] == 0 || hours[0] >= hours[1] {
            return None;
        }
        Some(Presets {
            hours,
            evening: NaiveTime::parse_from_str(&self.presets[2], "%H:%M").ok()?,
            morning: NaiveTime::parse_from_str(&self.presets[3], "%H:%M").ok()?,
        })
    }

    pub fn delay(&self) -> Option<Delay> {
        match self.mode {
            Mode::Presets => None,
            Mode::Date => Some(Delay::Date(
                self.date.parse().ok()?,
                NaiveTime::parse_from_str(&self.time, "%H:%M").ok()?,
            )),
            Mode::Duration => {
                let factor = match self.unit {
                    Unit::Minutes => 1,
                    Unit::Hours => 60,
                    Unit::Days => 1440,
                };
                Some(Delay::Minutes(self.amount.parse::<u32>().ok()?.checked_mul(factor)?))
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Edit {
    Mode(Mode),
    Date(String),
    Time(String),
    Amount(String),
    Unit(Unit),
    Step(i32),
    Preset(usize, String),
    Cancel,
    Submit,
}

#[derive(Debug, Default)]
pub struct Find {
    pub session_id: String,
    pub query: String,
    pub hits: Vec<(usize, std::ops::Range<usize>)>,
    pub selected: usize,
    pub earlier: bool,
    pub failed: bool,
}

#[derive(Debug, Clone)]
pub enum Action {
    Check,
    Find(String),
    Query(String),
    Next(bool),
    Earlier,
    CloseFind,
    Regenerate(String),
    Regenerated {
        generation: u64,
        id: String,
        previous: String,
        title: Result<String, String>,
    },
    CopyLink(String),
    LinkResolved {
        user_generation: u64,
        navigation_generation: u64,
        result: Result<(String, Box<session_info::Info>), String>,
    },
    CopyId(String),
    CopyBranch(String),
    BranchLoaded(u64, Result<Option<String>, String>),
    Snooze(String, Option<Delay>),
    Custom(String),
    Edit(Edit),
    Wake(String),
    Settle(String),
    AutoSettle(String, bool),
    Compact(String, String),
    NewChat(String),
    ProjectSettings(String),
}

#[cfg(test)]
#[path = "session_actions_tests.rs"]
mod tests;
