//! 提供代理侧本地化与时间展示辅助函数。
//! 共享文本格式化由 display_format 负责，本模块只保留与当前时间语义相关的轻量封装。

pub use display_format::duration;
pub use display_format::number;
pub use display_format::pluralize;
pub use display_format::titlecase;
pub use display_format::truncate;
pub use display_format::truncate_middle;

use time::{OffsetDateTime, UtcOffset};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use runtime_time::zones::NamedTimeZone as Tz;

/// Parse an IANA timezone used by chat prompts and message timestamps.
pub fn parse_timezone(value: &str) -> Result<Tz> {
    value.parse::<Tz>().with_context(|| format!("invalid IANA timezone: {value}"))
}

/// Format the current UTC instant in the configured chat timezone.
pub fn configured_datetime(timezone: Tz) -> String {
    configured_datetime_at(Utc::now(), timezone)
}

/// Format a UTC instant with its numeric offset and unambiguous IANA timezone name.
pub fn configured_datetime_at(datetime: DateTime<Utc>, timezone: Tz) -> String {
    let local = datetime.with_timezone(&timezone);
    format!("{} {} ({})", local.format("%Y-%m-%d %H:%M:%S"), local.format("%:z"), timezone.name())
}

fn datetime_from_millis_utc(ms: i64) -> OffsetDateTime {
    let nanos = i128::from(ms) * 1_000_000;
    OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .to_offset(UtcOffset::UTC)
}

/// 将 Unix 毫秒时间戳格式化为 UTC 的 HH:MM。
pub fn time_short(ms: i64) -> String {
    let dt = datetime_from_millis_utc(ms);
    let hour = dt.hour();
    let minute = dt.minute();
    format!("{:02}:{:02}", hour, minute)
}

/// 将 Unix 毫秒时间戳格式化为 UTC 的 HH:MM · YYYY-MM-DD。
pub fn datetime(ms: i64) -> String {
    let dt = datetime_from_millis_utc(ms);
    let t = time_short(ms);
    let d = format!("{:04}-{:02}-{:02}", dt.year(), u8::from(dt.month()), dt.day());
    format!("{} · {}", t, d)
}

/// UTC 当天的时间戳只显示时间，其余同时显示日期。
pub fn today_time_or_datetime(ms: i64) -> String {
    let dt = datetime_from_millis_utc(ms);
    let now_ms = web_time::SystemTime::now()
        .duration_since(web_time::SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let now = datetime_from_millis_utc(i64::try_from(now_ms).unwrap_or(i64::MAX));
    let is_today = dt.year() == now.year() && dt.month() == now.month() && dt.day() == now.day();
    if is_today { time_short(ms) } else { datetime(ms) }
}
