//! Calendar geometry for the task board Gantt view.

use crate::work_views::GanttZoom;
use chrono::{Datelike, NaiveDate};
use desktop_task_model::{StatusRole, Task, TaskWorkflow, default_task_workflow};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSpan {
    pub start_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub first_day: i32,
    pub last_day: i32,
    pub milestone: bool,
    pub inverted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timeline {
    pub first_day: i32,
    /// Exclusive upper bound, including the padding after the last task date.
    pub end_day: i32,
    pub today_day: i32,
    pub day_width: f32,
}

pub fn day_number(date: NaiveDate) -> i32 {
    date.num_days_from_ce()
}

pub fn date_for_day(day: i32) -> Option<NaiveDate> {
    NaiveDate::from_num_days_from_ce_opt(day)
}

fn parse_date(value: Option<&str>) -> Option<NaiveDate> {
    let value = value?;
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes[..4].iter().all(u8::is_ascii_digit)
        || !bytes[5..7].iter().all(u8::is_ascii_digit)
        || !bytes[8..].iter().all(u8::is_ascii_digit)
        || value.starts_with("0000")
    {
        return None;
    }
    value.parse().ok()
}

pub fn task_span(task: &Task) -> Option<TaskSpan> {
    let start_date = parse_date(task.start_date.as_deref());
    let due_date = parse_date(task.due_date.as_deref());
    let start = start_date.or(due_date)?;
    let due = due_date.unwrap_or(start);
    Some(TaskSpan {
        start_date,
        due_date,
        first_day: day_number(start.min(due)),
        last_day: day_number(start.max(due)),
        milestone: start_date.is_none() || due_date.is_none(),
        inverted: start > due,
    })
}

pub fn task_visible(task: &Task, workflow: &TaskWorkflow, show_completed: bool) -> bool {
    if task.deleted || task_span(task).is_none() {
        return false;
    }
    let role = workflow
        .status_role(task.status)
        .or_else(|| default_task_workflow().status_role(task.status));
    show_completed || !matches!(role, Some(StatusRole::Done | StatusRole::Archived))
}

pub fn timeline(
    today: NaiveDate,
    zoom: GanttZoom,
    spans: impl IntoIterator<Item = TaskSpan>,
) -> Timeline {
    let (day_width, default_pad) = match zoom {
        GanttZoom::Day => (36.0, 21),
        GanttZoom::Week => (14.0, 60),
        GanttZoom::Month => (6.0, 180),
    };
    let earliest = day_number(NaiveDate::from_ymd_opt(1, 1, 1).expect("valid first date"));
    let latest = day_number(NaiveDate::from_ymd_opt(9999, 12, 31).expect("valid last date"));
    let today_day = day_number(today).clamp(earliest, latest);
    let mut first_day = today_day - default_pad;
    let mut last_day = today_day + default_pad;
    for span in spans {
        first_day = first_day.min(span.first_day);
        last_day = last_day.max(span.last_day);
    }
    let pad = ((default_pad + 3) / 6).max(2);
    Timeline {
        first_day: first_day.saturating_sub(pad).max(earliest),
        end_day: last_day.saturating_add(pad + 1).min(latest + 1),
        today_day,
        day_width,
    }
}

impl Timeline {
    pub fn width(self) -> f32 {
        self.x_for_day(self.end_day)
    }

    pub fn x_for_day(self, day: i32) -> f32 {
        (i64::from(day) - i64::from(self.first_day)) as f32 * self.day_width
    }

    /// Returns the days intersecting a horizontal viewport, expressed in calendar ordinals.
    pub fn visible_days(self, left: f32, width: f32) -> Range<i32> {
        if !left.is_finite() || !width.is_finite() || width <= 0.0 {
            return self.first_day..self.first_day;
        }
        let origin = f64::from(self.first_day);
        let end = f64::from(self.end_day);
        let day_width = f64::from(self.day_width);
        let left = f64::from(left);
        let right = left + f64::from(width);
        let first = (origin + (left / day_width).floor()).clamp(origin, end) as i32;
        let last = (origin + (right / day_width).ceil()).clamp(origin, end) as i32;
        first..last
    }

    pub fn clip_span(self, span: TaskSpan) -> Option<Range<i32>> {
        let first = span.first_day.max(self.first_day);
        let end = span.last_day.saturating_add(1).min(self.end_day);
        (first < end).then_some(first..end)
    }

    pub fn centered_x(self, day: i32, viewport_width: f32) -> f32 {
        if !viewport_width.is_finite() || viewport_width <= 0.0 {
            return 0.0;
        }
        let midpoint = self.x_for_day(day) + self.day_width / 2.0;
        (midpoint - viewport_width / 2.0).clamp(0.0, (self.width() - viewport_width).max(0.0))
    }
}

#[cfg(test)]
#[path = "work_gantt_tests.rs"]
mod tests;
