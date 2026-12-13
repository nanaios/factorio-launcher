//! 画面に出す値の書式。

use jiff::{Timestamp, tz::TimeZone};

/// ローカル時刻で `2026-12-12 15:30` の形にする。
pub fn local_datetime(ts: Timestamp) -> String {
    datetime_in(ts, TimeZone::system())
}

fn datetime_in(ts: Timestamp, tz: TimeZone) -> String {
    ts.to_zoned_datetime(tz)
        .strftime("%Y-%m-%d %H:%M")
        .to_string()
}

/// 今からどれくらい前かを `3 時間前` の形にする。1 週間より前は `12月5日`、年が違えば `2025年12月5日`。
pub fn relative_time(ts: Timestamp) -> String {
    relative_in(ts, Timestamp::now(), TimeZone::system())
}

fn relative_in(ts: Timestamp, now: Timestamp, tz: TimeZone) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let seconds = now.as_second() - ts.as_second();
    match seconds {
        // 時計のずれで少し先の日時になっていることもある
        ..MINUTE => "たった今".to_owned(),
        MINUTE..HOUR => format!("{} 分前", seconds / MINUTE),
        HOUR..DAY => format!("{} 時間前", seconds / HOUR),
        _ if seconds < 7 * DAY => format!("{} 日前", seconds / DAY),
        _ => {
            let date = ts.to_zoned_datetime(tz.clone());
            let same_year = date.year() == now.to_zoned_datetime(tz).year();
            let format = if same_year {
                "%-m月%-d日"
            } else {
                "%Y年%-m月%-d日"
            };
            date.strftime(format).to_string()
        }
    }
}

/// ファイルサイズを `12.3 MB` の形にする（1 KB = 1024 バイト）。
pub fn file_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[expect(clippy::cast_precision_loss, reason = "表示用なので丸めてよい")]
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value < 10.0 {
        format!("{value:.1} {}", UNITS[unit])
    } else {
        format!("{value:.0} {}", UNITS[unit])
    }
}

/// 3 桁ごとに区切る（`399,242`）。
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts() {
        for (n, text) in [
            (0, "0"),
            (999, "999"),
            (1000, "1,000"),
            (1_234_567, "1,234,567"),
        ] {
            assert_eq!(count(n), text);
        }
    }

    #[test]
    fn datetime_format() {
        let ts: Timestamp = "2026-12-12T06:30:00Z".parse().unwrap();
        let tz = TimeZone::get("Asia/Tokyo").unwrap();
        assert_eq!(datetime_in(ts, tz), "2026-12-12 15:30");
    }

    #[test]
    fn relative_times() {
        let at = |text: &str| -> Timestamp { text.parse().unwrap() };
        let now = at("2026-12-12T06:30:00Z");
        for (ts, text) in [
            ("2026-12-12T06:31:00Z", "たった今"),
            ("2026-12-12T06:29:01Z", "たった今"),
            ("2026-12-12T06:29:00Z", "1 分前"),
            ("2026-12-12T05:30:01Z", "59 分前"),
            ("2026-12-12T05:30:00Z", "1 時間前"),
            ("2026-12-11T06:30:01Z", "23 時間前"),
            ("2026-12-11T06:30:00Z", "1 日前"),
            ("2026-12-05T06:30:01Z", "6 日前"),
            ("2026-12-05T06:30:00Z", "12月5日"),
            // 日付は手元の時刻で数える（日本では年が明けている）
            ("2025-12-31T15:00:00Z", "1月1日"),
            ("2025-12-31T14:59:59Z", "2025年12月31日"),
        ] {
            let tz = TimeZone::get("Asia/Tokyo").unwrap();
            assert_eq!(relative_in(at(ts), now, tz), text, "{ts}");
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(file_size(0), "0 B");
        assert_eq!(file_size(1023), "1023 B");
        assert_eq!(file_size(1536), "1.5 KB");
        assert_eq!(file_size(25 * 1024 * 1024), "25 MB");
        assert_eq!(file_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
