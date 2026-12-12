use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateFormat {
    Relative,
    Date,
    DateTime,
}

impl DateFormat {
    pub fn from_str(s: &str) -> Self {
        match s {
            "date" => Self::Date,
            "datetime" => Self::DateTime,
            _ => Self::Relative,
        }
    }
}

pub fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn format_timestamp(
    ts: i64,
    now: i64,
    format: DateFormat,
    tz_offset_secs: i64,
    is_zh: bool,
) -> String {
    if ts <= 0 {
        return String::new();
    }
    match format {
        DateFormat::Relative => format_relative(ts, now, is_zh),
        DateFormat::Date => format_date(ts, tz_offset_secs),
        DateFormat::DateTime => format_datetime(ts, tz_offset_secs),
    }
}

pub fn format_relative(ts: i64, now: i64, is_zh: bool) -> String {
    let diff = now.saturating_sub(ts);
    if diff < 60 {
        return if is_zh { "刚刚".into() } else { "just now".into() };
    }
    let minutes = diff / 60;
    if minutes < 60 {
        return if is_zh {
            format!("{minutes} 分钟前")
        } else if minutes == 1 {
            "1 minute ago".into()
        } else {
            format!("{minutes} minutes ago")
        };
    }
    let hours = minutes / 60;
    if hours < 24 {
        return if is_zh {
            format!("{hours} 小时前")
        } else if hours == 1 {
            "1 hour ago".into()
        } else {
            format!("{hours} hours ago")
        };
    }
    let days = hours / 24;
    if days < 30 {
        return if is_zh {
            format!("{days} 天前")
        } else if days == 1 {
            "1 day ago".into()
        } else {
            format!("{days} days ago")
        };
    }
    let months = days / 30;
    if months < 12 {
        return if is_zh {
            format!("{months} 个月前")
        } else if months == 1 {
            "1 month ago".into()
        } else {
            format!("{months} months ago")
        };
    }
    let years = (days / 365).max(1);
    if is_zh {
        format!("{years} 年前")
    } else if years == 1 {
        "1 year ago".into()
    } else {
        format!("{years} years ago")
    }
}

/// Converts a Unix timestamp (seconds) shifted by `tz_offset_secs` to
/// `(year, month, day, hour, minute, second)` using Howard Hinnant's algorithm.
pub fn unix_to_datetime(ts: i64, tz_offset_secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    let local = ts.saturating_add(tz_offset_secs);
    let days = local.div_euclid(86_400);
    let secs_of_day = local.rem_euclid(86_400) as u32;
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;

    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m, d, hour, minute, second)
}

pub fn format_date(ts: i64, tz_offset_secs: i64) -> String {
    let (y, m, d, _, _, _) = unix_to_datetime(ts, tz_offset_secs);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn format_datetime(ts: i64, tz_offset_secs: i64) -> String {
    let (y, m, d, h, min, sec) = unix_to_datetime(ts, tz_offset_secs);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{sec:02}")
}
