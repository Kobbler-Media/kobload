use chrono::{DateTime, Utc};

use crate::dates::{exact, normalize};

fn now() -> DateTime<Utc> {
    "2026-03-10T12:00:00Z".parse().unwrap()
}

#[test]
fn dates_are_read_by_their_dotnet_format() {
    for (value, format, expected) in [
        (
            "2024-03-01 10:20 +00:00",
            "yyyy-MM-dd HH:mm zzz",
            "2024-03-01T10:20:00+00:00",
        ),
        (
            "2024-03-01 10:20 -00:00",
            "yyyy-MM-dd HH:mm zzz",
            "2024-03-01T10:20:00+00:00",
        ),
        (
            "2024-03-0110:20:30 +02:00",
            "yyyy-MM-ddHH:mm:ss zzz",
            "2024-03-01T08:20:30+00:00",
        ),
        ("7am Feb. 14", "htt MMM. d", "2026-02-14T07:00:00+00:00"),
        ("7am Sep. 14", "htt MMM. d", "2025-09-14T07:00:00+00:00"),
        ("Apr. 18 11", "MMM. d yy", "2011-04-18T00:00:00+00:00"),
        (
            "Mon, 04 March 2024 01:02:03 GMT",
            "ddd, dd MMM yyyy HH:mm:ss zzz",
            "2024-03-04T01:02:03+00:00",
        ),
        (
            "Mar 4 2024 12:05 AM",
            "MMM d yyyy hh:mm tt",
            "2024-03-04T00:05:00+00:00",
        ),
        ("09:30", "HH:mm", "2026-03-10T09:30:00+00:00"),
        ("31/12/2023", "dd/MM/yyyy", "2023-12-31T00:00:00+00:00"),
    ] {
        let date = exact(value, format, now()).map(|d| d.to_rfc3339());
        assert_eq!(date.as_deref(), Some(expected), "{value} as {format}");
    }
    for (value, format) in [
        ("soon", "yyyy-MM-dd"),
        ("2024-13-01", "yyyy-MM-dd"),
        ("2024-03-01 extra", "yyyy-MM-dd"),
        ("é", "htt"),
        ("2024 드라마", "yyyy MMM"),
        ("1 mașină", "d MMM"),
    ] {
        assert_eq!(exact(value, format, now()), None, "{value}");
    }
}

#[test]
fn whatever_is_left_becomes_a_date_or_nothing() {
    for (value, expected) in [
        ("1700000000", "2023-11-14T22:13:20+00:00"),
        ("now", "2026-03-10T12:00:00+00:00"),
        ("2 hours ago", "2026-03-10T10:00:00+00:00"),
        ("an hour ago", "2026-03-10T11:00:00+00:00"),
        ("1 month ago", "2026-02-08T12:00:00+00:00"),
        ("1 week, 2 days", "2026-03-01T12:00:00+00:00"),
        ("5 min. ago", "2026-03-10T11:55:00+00:00"),
        ("Today 08:15", "2026-03-10T08:15:00+00:00"),
        ("Yesterday", "2026-03-09T00:00:00+00:00"),
        ("12:25am", "2026-03-10T00:25:00+00:00"),
        ("2024-03-01 10:20:30", "2024-03-01T10:20:30+00:00"),
        (
            "Fri, 01 Mar 2024 10:20:30 +0000",
            "2024-03-01T10:20:30+00:00",
        ),
    ] {
        assert_eq!(
            normalize(value, now()).as_deref(),
            Some(expected),
            "{value}"
        );
    }
    for value in ["", "N/A", "12", "unknown"] {
        assert_eq!(normalize(value, now()), None, "{value}");
    }
}
