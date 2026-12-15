//! 时间戳与多格式日期时间/多时区双向转换。

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;

use crate::{ToolError, ToolResult};

/// 时间戳精度单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimestampUnit {
    /// 根据位数自动识别（≤11位秒 / ≤14位毫秒 / ≤17位微秒 / 其余纳秒）
    #[default]
    Auto,
    Seconds,
    Milliseconds,
    Microseconds,
    Nanoseconds,
}

impl TimestampUnit {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Auto => "自动识别",
            Self::Seconds => "秒 (s)",
            Self::Milliseconds => "毫秒 (ms)",
            Self::Microseconds => "微秒 (µs)",
            Self::Nanoseconds => "纳秒 (ns)",
        }
    }
}

/// 常用时区选项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TimezoneChoice {
    #[default]
    Local,
    Utc,
    AsiaShanghai,
    AsiaTokyo,
    AmericaNewYork,
    EuropeLondon,
}

impl TimezoneChoice {
    pub const ALL: &'static [Self] = &[
        Self::Local,
        Self::Utc,
        Self::AsiaShanghai,
        Self::AsiaTokyo,
        Self::AmericaNewYork,
        Self::EuropeLondon,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Local => "本地时区",
            Self::Utc => "UTC (协调世界时)",
            Self::AsiaShanghai => "Asia/Shanghai (UTC+8)",
            Self::AsiaTokyo => "Asia/Tokyo (UTC+9)",
            Self::AmericaNewYork => "America/New_York",
            Self::EuropeLondon => "Europe/London",
        }
    }

    fn format_utc(self, utc: DateTime<Utc>) -> String {
        const FMT: &str = "%Y-%m-%d %H:%M:%S%.3f %:z";
        match self {
            Self::Local => utc.with_timezone(&Local).format(FMT).to_string(),
            Self::Utc => utc.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string(),
            Self::AsiaShanghai => utc
                .with_timezone(&Tz::Asia__Shanghai)
                .format(FMT)
                .to_string(),
            Self::AsiaTokyo => utc.with_timezone(&Tz::Asia__Tokyo).format(FMT).to_string(),
            Self::AmericaNewYork => utc
                .with_timezone(&Tz::America__New_York)
                .format(FMT)
                .to_string(),
            Self::EuropeLondon => utc
                .with_timezone(&Tz::Europe__London)
                .format(FMT)
                .to_string(),
        }
    }

    fn localize_naive(self, naive: NaiveDateTime) -> ToolResult<DateTime<Utc>> {
        match self {
            Self::Local => Local
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| ToolError::InvalidInput("本地时区下该时间不存在（可能处于夏令时跳变）".into())),
            Self::Utc => Ok(Utc.from_utc_datetime(&naive)),
            Self::AsiaShanghai => Tz::Asia__Shanghai
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| ToolError::InvalidInput("Asia/Shanghai 时区解析失败".into())),
            Self::AsiaTokyo => Tz::Asia__Tokyo
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| ToolError::InvalidInput("Asia/Tokyo 时区解析失败".into())),
            Self::AmericaNewYork => Tz::America__New_York
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| ToolError::InvalidInput("America/New_York 时区下该时间不存在".into())),
            Self::EuropeLondon => Tz::Europe__London
                .from_local_datetime(&naive)
                .earliest()
                .map(|dt| dt.with_timezone(&Utc))
                .ok_or_else(|| ToolError::InvalidInput("Europe/London 时区下该时间不存在".into())),
        }
    }
}

/// 当前实时时钟快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowSnapshot {
    pub unix_seconds: i64,
    pub unix_millis: i64,
    pub local_formatted: String,
    pub utc_formatted: String,
}

/// 时间戳 -> 日期时间转换结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimestampToDateResult {
    pub detected_unit: TimestampUnit,
    pub selected_tz_formatted: String,
    pub local_formatted: String,
    pub utc_formatted: String,
    pub rfc3339: String,
    pub weekday_zh: &'static str,
    pub relative_desc: String,
}

/// 日期时间 -> 时间戳转换结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DateToTimestampResult {
    pub seconds: i64,
    pub milliseconds: i64,
    pub microseconds: i64,
    pub nanoseconds: i128,
    pub normalized_rfc3339: String,
}

fn weekday_to_zh(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "星期一",
        Weekday::Tue => "星期二",
        Weekday::Wed => "星期三",
        Weekday::Thu => "星期四",
        Weekday::Fri => "星期五",
        Weekday::Sat => "星期六",
        Weekday::Sun => "星期日",
    }
}

fn format_relative(target: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let diff = now.signed_duration_since(target).num_seconds();
    let abs = diff.unsigned_abs();
    if abs < 5 {
        return "刚刚".into();
    }
    let (val, unit) = if abs < 60 {
        (abs, "秒")
    } else if abs < 3600 {
        (abs / 60, "分钟")
    } else if abs < 86_400 {
        (abs / 3600, "小时")
    } else if abs < 86_400 * 30 {
        (abs / 86_400, "天")
    } else if abs < 86_400 * 365 {
        (abs / (86_400 * 30), "个月")
    } else {
        (abs / (86_400 * 365), "年")
    };

    if diff > 0 {
        format!("{val} {unit}前")
    } else {
        format!("{val} {unit}后")
    }
}

fn detect_unit(raw: i128) -> TimestampUnit {
    let abs = raw.unsigned_abs();
    if abs < 100_000_000_000 {
        TimestampUnit::Seconds
    } else if abs < 100_000_000_000_000 {
        TimestampUnit::Milliseconds
    } else if abs < 100_000_000_000_000_000 {
        TimestampUnit::Microseconds
    } else {
        TimestampUnit::Nanoseconds
    }
}

/// 获取当前实时时间快照。
pub fn now_snapshot() -> NowSnapshot {
    let utc = Utc::now();
    let local = utc.with_timezone(&Local);
    NowSnapshot {
        unix_seconds: utc.timestamp(),
        unix_millis: utc.timestamp_millis(),
        local_formatted: local.format("%Y-%m-%d %H:%M:%S").to_string(),
        utc_formatted: utc.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
    }
}

/// 将时间戳字符串转换为多格式日期时间。
pub fn timestamp_to_date(
    raw_ts: &str,
    unit: TimestampUnit,
    tz: TimezoneChoice,
) -> ToolResult<TimestampToDateResult> {
    let trimmed = raw_ts.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput("请输入整数时间戳".into()));
    }
    let val: i128 = trimmed.parse().map_err(|_| {
        ToolError::InvalidInput(format!("时间戳 \"{trimmed}\" 不是合法整数"))
    })?;

    let effective_unit = match unit {
        TimestampUnit::Auto => detect_unit(val),
        explicit => explicit,
    };

    let (secs, nanos): (i64, u32) = match effective_unit {
        TimestampUnit::Seconds | TimestampUnit::Auto => {
            let s = i64::try_from(val).map_err(|_| ToolError::InvalidInput("秒级时间戳溢出".into()))?;
            (s, 0)
        }
        TimestampUnit::Milliseconds => {
            let s = i64::try_from(val.div_euclid(1_000))
                .map_err(|_| ToolError::InvalidInput("毫秒级时间戳溢出".into()))?;
            let rem = val.rem_euclid(1_000) as u32;
            (s, rem * 1_000_000)
        }
        TimestampUnit::Microseconds => {
            let s = i64::try_from(val.div_euclid(1_000_000))
                .map_err(|_| ToolError::InvalidInput("微秒级时间戳溢出".into()))?;
            let rem = val.rem_euclid(1_000_000) as u32;
            (s, rem * 1_000)
        }
        TimestampUnit::Nanoseconds => {
            let s = i64::try_from(val.div_euclid(1_000_000_000))
                .map_err(|_| ToolError::InvalidInput("纳秒级时间戳溢出".into()))?;
            let rem = val.rem_euclid(1_000_000_000) as u32;
            (s, rem)
        }
    };

    let utc = DateTime::<Utc>::from_timestamp(secs, nanos)
        .ok_or_else(|| ToolError::InvalidInput("时间戳超出可表示的日期范围".into()))?;
    let local = utc.with_timezone(&Local);

    Ok(TimestampToDateResult {
        detected_unit: effective_unit,
        selected_tz_formatted: tz.format_utc(utc),
        local_formatted: local.format("%Y-%m-%d %H:%M:%S%.3f %:z").to_string(),
        utc_formatted: utc.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string(),
        rfc3339: utc.to_rfc3339(),
        weekday_zh: weekday_to_zh(local.weekday()),
        relative_desc: format_relative(utc, Utc::now()),
    })
}

/// 将常见日期时间格式转换为多种精度时间戳。
pub fn date_to_timestamp(
    raw_date: &str,
    default_tz: TimezoneChoice,
) -> ToolResult<DateToTimestampResult> {
    let trimmed = raw_date.trim();
    if trimmed.is_empty() {
        return Err(ToolError::InvalidInput(
            "请输入日期时间，例如 2026-12-15 13:30:00 或 2026-12-15T13:30:00+08:00".into(),
        ));
    }

    let utc: DateTime<Utc> = if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        dt.with_timezone(&Utc)
    } else if let Ok(dt) = DateTime::parse_from_rfc2822(trimmed) {
        dt.with_timezone(&Utc)
    } else {
        const NAIVE_FORMATS: &[&str] = &[
            "%Y-%m-%d %H:%M:%S%.f",
            "%Y-%m-%d %H:%M:%S",
            "%Y/%m/%d %H:%M:%S%.f",
            "%Y/%m/%d %H:%M:%S",
            "%Y-%m-%dT%H:%M:%S%.f",
            "%Y-%m-%dT%H:%M:%S",
            "%Y-%m-%d %H:%M",
            "%Y/%m/%d %H:%M",
        ];

        let mut parsed_naive = None;
        for fmt in NAIVE_FORMATS {
            if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
                parsed_naive = Some(ndt);
                break;
            }
        }
        if parsed_naive.is_none() {
            for dfmt in ["%Y-%m-%d", "%Y/%m/%d"] {
                if let Ok(nd) = NaiveDate::parse_from_str(trimmed, dfmt) {
                    parsed_naive = nd.and_hms_opt(0, 0, 0);
                    break;
                }
            }
        }

        let naive = parsed_naive.ok_or_else(|| {
            ToolError::InvalidInput(format!(
                "无法识别日期格式 \"{trimmed}\"，支持 YYYY-MM-DD HH:mm:ss、ISO8601、RFC3339 等"
            ))
        })?;
        default_tz.localize_naive(naive)?
    };

    let seconds = utc.timestamp();
    let milliseconds = utc.timestamp_millis();
    let microseconds = utc.timestamp_micros();
    let nanoseconds = (seconds as i128) * 1_000_000_000 + (utc.timestamp_subsec_nanos() as i128);

    Ok(DateToTimestampResult {
        seconds,
        milliseconds,
        microseconds,
        nanoseconds,
        normalized_rfc3339: utc.to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_timestamp_auto_detect_and_tz() {
        let res = timestamp_to_date("1700000000", TimestampUnit::Auto, TimezoneChoice::AsiaShanghai)
            .unwrap();
        assert_eq!(res.detected_unit, TimestampUnit::Seconds);
        assert!(res.selected_tz_formatted.starts_with("2023-11-15 06:13:20"));

        let res_ms =
            timestamp_to_date("1700000000123", TimestampUnit::Auto, TimezoneChoice::Utc).unwrap();
        assert_eq!(res_ms.detected_unit, TimestampUnit::Milliseconds);
        assert!(res_ms.utc_formatted.starts_with("2023-11-14 22:13:20.123"));
    }

    #[test]
    fn test_date_to_timestamp_formats() {
        let r1 = date_to_timestamp("2023-11-15 06:13:20", TimezoneChoice::AsiaShanghai).unwrap();
        assert_eq!(r1.seconds, 1_700_000_000);
        assert_eq!(r1.milliseconds, 1_700_000_000_000);

        let r2 = date_to_timestamp("2023-11-14T22:13:20Z", TimezoneChoice::Local).unwrap();
        assert_eq!(r2.seconds, 1_700_000_000);
    }
}
