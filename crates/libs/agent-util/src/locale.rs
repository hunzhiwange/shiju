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

pub fn parse_timezone(value: &str) -> Result<Tz> {
    value.parse::<Tz>().with_context(|| format!("invalid IANA timezone: {value}"))
}

pub fn configured_datetime(timezone: Tz) -> String {
    configured_datetime_at(Utc::now(), timezone)
}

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

pub fn time_short(ms: i64) -> String {
    let dt = datetime_from_millis_utc(ms);
    let hour = dt.hour();
    let minute = dt.minute();
    format!("{:02}:{:02}", hour, minute)
}

pub fn datetime(ms: i64) -> String {
    let dt = datetime_from_millis_utc(ms);
    let t = time_short(ms);
    let d = format!("{:04}-{:02}-{:02}", dt.year(), u8::from(dt.month()), dt.day());
    format!("{} · {}", t, d)
}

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
