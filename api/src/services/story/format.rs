//! Words for sizes, speeds, durations and times, the way the story and rows say them.

use time::{Duration, OffsetDateTime};

pub fn bytes(n: i64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    let mut value = n.max(0) as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    match unit {
        0 => format!("{} bytes", n.max(0)),
        _ if value >= 100.0 => format!("{value:.0} {}", UNITS[unit]),
        _ => format!("{value:.1} {}", UNITS[unit]).replace(".0 ", " "),
    }
}

pub fn rate(bps: i64) -> String {
    format!("{}/s", bytes(bps))
}

/// "1m 26s", "29s", "2h 4m": for numbers and titles.
pub fn short_duration(d: Duration) -> String {
    let secs = d.whole_seconds().max(0);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, _) if s == 0 => format!("{m}m"),
        (0, _) => format!("{m}m {s}s"),
        _ if m == 0 => format!("{h}h"),
        _ => format!("{h}h {m}m"),
    }
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// "29 seconds", "1 minute 12 seconds", "2 hours 4 minutes": for sentences.
pub fn long_duration(d: Duration) -> String {
    let secs = d.whole_seconds().max(0);
    let (days, h, m, s) = (
        secs / 86400,
        secs % 86400 / 3600,
        secs % 3600 / 60,
        secs % 60,
    );
    if days > 0 {
        return if h > 0 {
            format!("{} {}", plural(days, "day"), plural(h, "hour"))
        } else {
            plural(days, "day")
        };
    }
    match (h, m) {
        (0, 0) => plural(s, "second"),
        (0, _) if s == 0 => plural(m, "minute"),
        (0, _) => format!("{} {}", plural(m, "minute"), plural(s, "second")),
        _ if m == 0 => plural(h, "hour"),
        _ => format!("{} {}", plural(h, "hour"), plural(m, "minute")),
    }
}

/// "2 hours earlier", "6 days later".
pub fn apart(earlier: OffsetDateTime, later: OffsetDateTime) -> String {
    let d = later - earlier;
    let (amount, word) = if d.is_negative() {
        (-d, "later")
    } else {
        (d, "earlier")
    };
    let secs = amount.whole_seconds();
    let rough = if secs < 3600 {
        plural((secs / 60).max(1), "minute")
    } else if secs < 86400 {
        plural(secs / 3600, "hour")
    } else {
        plural(secs / 86400, "day")
    };
    format!("{rough} {word}")
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "17 Dec".
pub fn day(at: OffsetDateTime) -> String {
    format!(
        "{} {}",
        at.day(),
        MONTHS[usize::from(u8::from(at.month())) - 1]
    )
}

/// "17 Dec at 20:22".
pub fn day_time(at: OffsetDateTime) -> String {
    format!("{} at {:02}:{:02}", day(at), at.hour(), at.minute())
}

pub fn ms(d: Duration) -> i64 {
    i64::try_from(d.whole_milliseconds())
        .unwrap_or(i64::MAX)
        .max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_durations_read_like_the_boards() {
        assert_eq!(bytes(6_700_000_000), "6.7 GB");
        assert_eq!(bytes(686_000_000), "686 MB");
        assert_eq!(bytes(2_000_000_000), "2 GB");
        assert_eq!(rate(78_000_000), "78 MB/s");
        assert_eq!(short_duration(Duration::seconds(86)), "1m 26s");
        assert_eq!(short_duration(Duration::seconds(29)), "29s");
        assert_eq!(long_duration(Duration::seconds(72)), "1 minute 12 seconds");
        assert_eq!(long_duration(Duration::seconds(29)), "29 seconds");
        assert_eq!(
            apart(
                OffsetDateTime::UNIX_EPOCH,
                OffsetDateTime::UNIX_EPOCH + Duration::hours(2)
            ),
            "2 hours earlier"
        );
    }
}
