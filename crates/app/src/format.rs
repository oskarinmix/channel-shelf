//! Numbers, dates and durations as the interface shows them.

use crate::i18n::Lang;
use jiff::{Timestamp, tz::TimeZone};

/// "12K views", "1,2 M de visualizaciones".
pub fn views(count: u64, lang: Lang) -> String {
    if count == 1 {
        return match lang {
            Lang::En => "1 view".into(),
            Lang::Es => "1 visualización".into(),
        };
    }
    let (number, unit) = compact(count);
    match lang {
        Lang::En => format!("{number}{} views", ["", "K", "M", "B"][unit]),
        Lang::Es => {
            let number = number.replace('.', ",");
            let suffix = ["", " mil", " M de", " mil M de"][unit];
            format!("{number}{suffix} visualizaciones")
        }
    }
}

/// The count in thousands (unit 1), millions (2) or billions (3), with one
/// decimal below ten.
fn compact(count: u64) -> (String, usize) {
    if count < 1_000 {
        return (count.to_string(), 0);
    }
    let mut unit = 1;
    loop {
        let scale = 1000_f64.powi(unit);
        let value = count as f64 / scale;
        let tenths = (value * 10.0).round() / 10.0;
        let shown = if tenths < 10.0 { tenths } else { value.round() };
        // 999,999 rounds to "1000K", which reads as the next unit.
        if shown >= 1000.0 && unit < 3 {
            unit += 1;
            continue;
        }
        return (shown.to_string(), unit as usize);
    }
}

/// "3 days ago", "hace 3 días". Times in the future read as "just now".
pub fn relative_date(time: i64, now: i64, lang: Lang) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;

    let seconds = now.saturating_sub(time);
    let (count, one, many) = match seconds {
        ..MINUTE => {
            return match lang {
                Lang::En => "just now".into(),
                Lang::Es => "ahora mismo".into(),
            };
        }
        MINUTE..HOUR => (
            seconds / MINUTE,
            ("minute", "minuto"),
            ("minutes", "minutos"),
        ),
        HOUR..DAY => (seconds / HOUR, ("hour", "hora"), ("hours", "horas")),
        _ => match seconds / DAY {
            days @ ..7 => (days, ("day", "día"), ("days", "días")),
            days @ 7..30 => (days / 7, ("week", "semana"), ("weeks", "semanas")),
            // Days 360 to 364 would otherwise read "12 months ago".
            days @ 30..365 => ((days / 30).min(11), ("month", "mes"), ("months", "meses")),
            days => (days / 365, ("year", "año"), ("years", "años")),
        },
    };
    let (english, spanish) = if count == 1 { one } else { many };
    match lang {
        Lang::En => format!("{count} {english} ago"),
        Lang::Es => format!("hace {count} {spanish}"),
    }
}

/// The local calendar date: "Dec 31, 2026", "31 dic 2026".
pub fn date(time: i64, lang: Lang) -> String {
    date_in(time, TimeZone::system(), lang)
}

fn date_in(time: i64, zone: TimeZone, lang: Lang) -> String {
    let Ok(timestamp) = Timestamp::from_second(time) else {
        return String::new();
    };
    let date = timestamp.to_zoned(zone);
    let (day, month, year) = (date.day(), date.month() as usize - 1, date.year());
    match lang {
        Lang::En => {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            format!("{} {day}, {year}", MONTHS[month])
        }
        Lang::Es => {
            const MONTHS: [&str; 12] = [
                "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
            ];
            format!("{day} {} {year}", MONTHS[month])
        }
    }
}

/// "4:05", "1:02:03".
pub fn duration(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_in_english() {
        for (count, text) in [
            (0, "0 views"),
            (1, "1 view"),
            (999, "999 views"),
            (1_000, "1K views"),
            (1_250, "1.3K views"),
            (9_949, "9.9K views"),
            (9_950, "10K views"),
            (12_345, "12K views"),
            (999_499, "999K views"),
            (999_500, "1M views"),
            (999_999, "1M views"),
            (1_200_000, "1.2M views"),
            (999_999_999, "1B views"),
            (2_500_000_000, "2.5B views"),
        ] {
            assert_eq!(views(count, Lang::En), text, "{count}");
        }
    }

    #[test]
    fn views_in_spanish() {
        for (count, text) in [
            (1, "1 visualización"),
            (2, "2 visualizaciones"),
            (12_345, "12 mil visualizaciones"),
            (1_200_000, "1,2 M de visualizaciones"),
            (999_999, "1 M de visualizaciones"),
            (3_000_000_000, "3 mil M de visualizaciones"),
        ] {
            assert_eq!(views(count, Lang::Es), text, "{count}");
        }
    }

    #[test]
    fn relative_dates() {
        const DAY: i64 = 86_400;
        let now = 1_000_000_000;
        for (ago, english, spanish) in [
            (-500, "just now", "ahora mismo"),
            (59, "just now", "ahora mismo"),
            (60, "1 minute ago", "hace 1 minuto"),
            (3_599, "59 minutes ago", "hace 59 minutos"),
            (3_600, "1 hour ago", "hace 1 hora"),
            (DAY, "1 day ago", "hace 1 día"),
            (3 * DAY, "3 days ago", "hace 3 días"),
            (7 * DAY, "1 week ago", "hace 1 semana"),
            (30 * DAY, "1 month ago", "hace 1 mes"),
            (364 * DAY, "11 months ago", "hace 11 meses"),
            (365 * DAY, "1 year ago", "hace 1 año"),
            (800 * DAY, "2 years ago", "hace 2 años"),
        ] {
            assert_eq!(relative_date(now - ago, now, Lang::En), english, "{ago}");
            assert_eq!(relative_date(now - ago, now, Lang::Es), spanish, "{ago}");
        }
    }

    #[test]
    fn dates() {
        assert_eq!(date_in(0, TimeZone::UTC, Lang::En), "Jan 1, 1970");
        assert_eq!(date_in(0, TimeZone::UTC, Lang::Es), "1 ene 1970");
        assert_eq!(date_in(i64::MAX, TimeZone::UTC, Lang::En), "");
    }

    #[test]
    fn durations() {
        assert_eq!(duration(0), "0:00");
        assert_eq!(duration(245), "4:05");
        assert_eq!(duration(3_599), "59:59");
        assert_eq!(duration(3_723), "1:02:03");
    }
}
