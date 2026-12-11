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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datetime_format() {
        let ts: Timestamp = "2026-12-12T06:30:00Z".parse().unwrap();
        let tz = TimeZone::get("Asia/Tokyo").unwrap();
        assert_eq!(datetime_in(ts, tz), "2026-12-12 15:30");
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
