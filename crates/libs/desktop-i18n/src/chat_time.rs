use chrono::Offset;
use once_cell::sync::Lazy;
use runtime_time::zones::{NamedTimeZone, UTC};
use time::{UtcOffset, format_description::FormatItem};

pub fn format_chat_time_label(ts_ms: u64) -> String {
    format_chat_time_label_in_timezone(ts_ms, UTC)
}

pub(crate) fn format_chat_time_label_in_timezone(ts_ms: u64, timezone: NamedTimeZone) -> String {
    static FMT: Lazy<Vec<FormatItem<'static>>> = Lazy::new(|| {
        // time 保存该结构在渲染、解析或测试断言中需要直接访问的数据。
        time::format_description::parse_borrowed::<2>("[year]-[month]-[day] [hour]:[minute]")
            .unwrap_or_default()
    });

    if ts_ms == 0 {
        return "刚刚".to_string();
    }

    let nanos = (ts_ms as i128).saturating_mul(1_000_000);
    time::OffsetDateTime::from_unix_timestamp_nanos(nanos)
        .ok()
        .and_then(|instant| {
            let utc = chrono::DateTime::from_timestamp(instant.unix_timestamp(), 0)?;
            let local = utc.with_timezone(&timezone);
            let offset =
                UtcOffset::from_whole_seconds(local.offset().fix().local_minus_utc()).ok()?;
            instant.checked_to_offset(offset)?.format(&FMT).ok()
        })
        .unwrap_or_else(|| "刚刚".to_string())
}
