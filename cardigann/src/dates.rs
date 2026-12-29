//! Dates as torrent sites write them, turned into RFC 3339.

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Months, NaiveDate, NaiveDateTime, NaiveTime, Utc,
};

use crate::pattern::compiled;

const MONTHS: [&str; 12] = [
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

const COMMON_FORMATS: [&str; 9] = [
    "yyyy-MM-dd HH:mm:ss zzz",
    "yyyy-MM-dd HH:mm:ss",
    "yyyy-MM-dd HH:mm",
    "yyyy-MM-dd",
    "yyyy/MM/dd HH:mm:ss",
    "yyyy/MM/dd",
    "dd MMM yyyy",
    "MMM d, yyyy",
    "MM-dd HH:mm",
];

/// Any date a definition's filters left behind; `None` when it is not one.
pub fn normalize(value: &str, now: DateTime<Utc>) -> Option<String> {
    let value = value.trim();
    parse_any(value, now).map(|date| date.to_rfc3339())
}

fn parse_any(value: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if value.is_empty() {
        return None;
    }
    if let Ok(stamp) = value.parse::<i64>() {
        return (stamp >= 100_000_000)
            .then(|| DateTime::from_timestamp(stamp, 0))
            .flatten();
    }
    DateTime::parse_from_rfc3339(value)
        .or_else(|_| DateTime::parse_from_rfc2822(value))
        .map(|date| date.to_utc())
        .ok()
        .or_else(|| fuzzy(value, now))
        .or_else(|| COMMON_FORMATS.iter().find_map(|f| exact(value, f, now)))
}

/// "2 hours ago", "1 year, 3 months", "Today 14:05", "Yesterday", "12:25am", "now".
pub fn fuzzy(value: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let lower = value.trim().to_lowercase();
    if matches!(lower.as_str(), "now" | "just now") {
        return Some(now);
    }
    let day = |back: i64, rest: &str| {
        let time = clock(rest).unwrap_or(NaiveTime::MIN);
        Some(
            (now - Duration::days(back))
                .date_naive()
                .and_time(time)
                .and_utc(),
        )
    };
    for (word, back) in [("today", 0), ("yesterday", 1), ("y-day", 1)] {
        if let Some(rest) = lower.strip_prefix(word) {
            return day(back, rest);
        }
    }
    if lower.contains("ago") || !lower.contains([':', '-', '/']) {
        if let Some(date) = ago(&lower, now) {
            return Some(date);
        }
    }
    clock(&lower).and_then(|_| day(0, &lower))
}

fn clock(text: &str) -> Option<NaiveTime> {
    let re = compiled(r"^\W*(?:at )?(\d{1,2}):(\d{2})(?::(\d{2}))?\s*([ap]m)?$")?;
    let caps = re.captures(text.trim()).ok()??;
    let number = |i| caps.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let hour = twelve_hour(number(1)?, caps.get(4).map(|m| m.as_str() == "pm"));
    NaiveTime::from_hms_opt(hour, number(2)?, number(3).unwrap_or(0))
}

fn twelve_hour(hour: u32, pm: Option<bool>) -> u32 {
    match pm {
        Some(true) if hour < 12 => hour + 12,
        Some(false) if hour == 12 => 0,
        _ => hour,
    }
}

fn ago(lower: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let re = compiled(r"(\d+(?:\.\d+)?|\ban?\b)\s*([a-z]+)")?;
    let mut date = now;
    let mut found = false;
    for caps in re.captures_iter(lower) {
        let caps = caps.ok()?;
        let amount: f64 = caps[1].parse().unwrap_or(1.0);
        let seconds = match &caps[2] {
            u if u.starts_with("mo") => {
                date = date.checked_sub_months(Months::new(amount as u32))?;
                found = true;
                continue;
            }
            u if u.starts_with('s') => 1.0,
            u if u.starts_with('m') => 60.0,
            u if u.starts_with('h') => 3_600.0,
            u if u.starts_with('d') => 86_400.0,
            u if u.starts_with('w') => 604_800.0,
            u if u.starts_with('y') => 31_536_000.0,
            _ => return None,
        };
        date = date.checked_sub_signed(Duration::try_seconds((amount * seconds) as i64)?)?;
        found = true;
    }
    found.then_some(date)
}

/// Reads `value` by a .NET custom format such as `yyyy-MM-dd HH:mm zzz`. A missing year is the
/// latest one that is not in the future, a missing date is today.
pub fn exact(value: &str, format: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let mut text = value.trim();
    let format: Vec<char> = format.trim().chars().collect();
    let (mut year, mut month, mut day) = (None, None, None);
    let (mut hour, mut minute, mut second) = (0, 0, 0);
    let (mut pm, mut offset) = (None, 0);
    let mut at = 0;
    while at < format.len() {
        let c = format[at];
        let run = format[at..].iter().take_while(|&&f| f == c).count();
        at += run;
        let mut number = |max: usize| {
            let digits = text
                .bytes()
                .take(max)
                .take_while(u8::is_ascii_digit)
                .count();
            let (n, rest) = text.split_at(digits);
            text = rest;
            n.parse::<u32>().ok()
        };
        match c {
            'y' if run >= 3 => year = Some(number(4)? as i32),
            'y' => year = Some(2000 + number(2)? as i32),
            'M' if run >= 3 => {
                let letters = text.chars().take_while(|c| c.is_alphabetic()).count();
                let end = text
                    .char_indices()
                    .nth(letters)
                    .map_or(text.len(), |(i, _)| i);
                let name = text[..end].to_lowercase();
                let index = MONTHS
                    .iter()
                    .position(|m| {
                        name.len() >= 3 && m.starts_with(&name[..name.len().min(m.len())])
                    })
                    .or_else(|| {
                        let short = name.get(..3)?;
                        MONTHS.iter().position(|m| m.starts_with(short))
                    })?;
                month = Some(index as u32 + 1);
                text = &text[end..];
            }
            'M' => month = Some(number(2)?),
            'd' if run >= 3 => {
                text = text.trim_start_matches(|c: char| c.is_alphabetic());
            }
            'd' => day = Some(number(2)?),
            'H' | 'h' => hour = number(2)?,
            'm' => minute = number(2)?,
            's' => second = number(2)?,
            't' => {
                let mark = text.get(..run.min(2))?.to_lowercase();
                pm = Some(mark.starts_with('p'));
                text = &text[mark.len()..];
            }
            'z' => {
                let (seconds, rest) = zone(text)?;
                offset = seconds;
                text = rest;
            }
            _ if c.is_whitespace() => text = text.trim_start(),
            _ => {
                for _ in 0..run {
                    text = text.strip_prefix(c)?;
                }
            }
        }
    }
    if !text.trim().is_empty() {
        return None;
    }

    let time = NaiveTime::from_hms_opt(twelve_hour(hour, pm), minute, second)?;
    let on = |year| {
        let date = match (month, day) {
            (None, None) if year == now.year() => now.date_naive(),
            _ => NaiveDate::from_ymd_opt(year, month.unwrap_or(1), day.unwrap_or(1))?,
        };
        Some(utc(date.and_time(time), offset))
    };
    match year {
        Some(year) => on(year)?,
        None => on(now.year())?
            .filter(|date| *date <= now + Duration::days(1))
            .or_else(|| on(now.year() - 1)?),
    }
}

fn utc(local: NaiveDateTime, offset: i32) -> Option<DateTime<Utc>> {
    local
        .and_local_timezone(FixedOffset::east_opt(offset)?)
        .single()
        .map(|date| date.to_utc())
}

fn zone(text: &str) -> Option<(i32, &str)> {
    let re = compiled(r"^(?:(Z|UTC|GMT)|([+-])(\d{1,2}):?(\d{2})?)")?;
    let caps = re.captures(text).ok()??;
    let rest = &text[caps.get(0)?.end()..];
    if caps.get(1).is_some() {
        return Some((0, rest));
    }
    let part = |i| {
        caps.get(i)
            .map_or(Some(0), |m| m.as_str().parse::<i32>().ok())
    };
    let seconds = part(3)? * 3600 + part(4)? * 60;
    let sign = if &caps[2] == "-" { -1 } else { 1 };
    Some((sign * seconds, rest))
}
