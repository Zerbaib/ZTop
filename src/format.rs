//! Human readable formatting helpers.

const UNITS: [&str; 6] = ["B", "KiB", "MiB", "GiB", "TiB", "PiB"];

/// Formats a byte count with a binary unit, e.g. `1.5 GiB`.
pub fn bytes(value: u64) -> String {
    let mut scaled = value as f64;
    let mut unit = 0;
    // 1023.95 would be printed as "1024.0", so move to the next unit first.
    while scaled >= 1023.95 && unit < UNITS.len() - 1 {
        scaled /= 1024.0;
        unit += 1;
    }
    if unit == 0 { format!("{value} B") } else { format!("{scaled:.1} {}", UNITS[unit]) }
}

/// Formats a throughput in bytes per second.
pub fn rate(value: f64) -> String {
    format!("{}/s", bytes(value.max(0.0) as u64))
}

/// Formats a duration in seconds as `3d 04:05:06`.
pub fn duration(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let clock = format!("{:02}:{:02}:{:02}", rest / 3600, rest % 3600 / 60, rest % 60);
    if days > 0 { format!("{days}d {clock}") } else { clock }
}

/// Returns `part / total` as a percentage between 0 and 100.
pub fn percent(part: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (part as f64 / total as f64 * 100.0).clamp(0.0, 100.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes() {
        assert_eq!(bytes(0), "0 B");
        assert_eq!(bytes(1023), "1023 B");
        assert_eq!(bytes(1024), "1.0 KiB");
        assert_eq!(bytes(1024 * 1024 - 1), "1.0 MiB");
        assert_eq!(bytes(1536 * 1024 * 1024), "1.5 GiB");
        assert_eq!(bytes(u64::MAX), "16384.0 PiB");
    }

    #[test]
    fn formats_rates() {
        assert_eq!(rate(2048.0), "2.0 KiB/s");
        assert_eq!(rate(-5.0), "0 B/s");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(duration(3_661), "01:01:01");
        assert_eq!(duration(90_061), "1d 01:01:01");
    }

    #[test]
    fn computes_percentages() {
        assert_eq!(percent(1, 4), 25.0);
        assert_eq!(percent(1, 0), 0.0);
        assert_eq!(percent(9, 3), 100.0);
    }
}
