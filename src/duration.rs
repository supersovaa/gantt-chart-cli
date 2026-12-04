use chrono::NaiveDate;

const NANOS: i128 = 1_000_000_000;

// Fixed-point arithmetic keeps equivalent decimal durations exactly equal.
fn seconds_in_nanos(label: &str) -> Option<i128> {
    let label = label.trim();
    let (number, factor) = [("秒", 1), ("分", 60), ("時間", 3600)]
        .iter()
        .find_map(|(unit, factor)| label.strip_suffix(unit).map(|n| (n.trim(), factor)))?;
    let unsigned = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|c| c.is_ascii_digit())
        || fraction.len() > 9
    {
        return None;
    }
    let mut nanos = i128::from(whole.parse::<u64>().ok()?) * NANOS;
    if !fraction.is_empty() {
        nanos += fraction.parse::<i128>().ok()? * 10_i128.pow(9 - fraction.len() as u32);
    }
    Some(
        if number.starts_with('-') {
            -nanos
        } else {
            nanos
        } * factor,
    )
}

fn format_seconds(nanos: i128) -> String {
    let sign = if nanos < 0 { "-" } else { "" };
    let abs = nanos.abs();
    let number = format!("{}.{:09}", abs / NANOS, abs % NANOS);
    format!(
        "{sign}{}秒",
        number.trim_end_matches('0').trim_end_matches('.')
    )
}

/// Returns the computed difference only when all three labels are comparable and disagree.
pub fn mismatch(start: &str, end: &str, duration: &str) -> Option<String> {
    if let (Some(start), Some(end), Some(given)) = (
        seconds_in_nanos(start),
        seconds_in_nanos(end),
        seconds_in_nanos(duration),
    ) {
        let diff = end - start;
        return (diff != given).then(|| format_seconds(diff));
    }
    let start = NaiveDate::parse_from_str(start.trim(), "%Y-%m-%d").ok()?;
    let end = NaiveDate::parse_from_str(end.trim(), "%Y-%m-%d").ok()?;
    let given = duration
        .trim()
        .strip_suffix('日')?
        .trim()
        .parse::<i64>()
        .ok()?;
    let days = (end - start).num_days();
    (days != given).then(|| format!("{days}日"))
}

#[cfg(test)]
mod tests {
    use super::mismatch;
    #[test]
    fn compares_units_exactly_and_leaves_free_text_alone() {
        assert_eq!(mismatch("0秒", "120秒", "2分"), None);
        assert_eq!(mismatch("0秒", "120秒", "3分").as_deref(), Some("120秒"));
        assert_eq!(mismatch("0.1時間", "6.5分", "30秒"), None);
        assert_eq!(mismatch("1秒", "0.99秒", "0秒").as_deref(), Some("-0.01秒"));
        assert_eq!(mismatch("10秒", "25秒", "未定"), None);
    }
    #[test]
    fn counts_elapsed_calendar_days() {
        assert_eq!(mismatch("2026-12-04", "2026-12-04", "0日"), None);
        assert_eq!(
            mismatch("2026-12-04", "2026-12-05", "2日").as_deref(),
            Some("1日")
        );
        assert_eq!(mismatch("2024-02-28", "2024-03-01", "2日"), None);
    }
}
