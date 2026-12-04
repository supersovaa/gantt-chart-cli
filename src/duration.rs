use chrono::NaiveDate;

const NANOS: i128 = 1_000_000_000;

// Keep decimal timestamps exact, including JSON numbers written with an exponent.
fn decimal_nanos(number: &str, decimal_places: i32, multiplier: i128) -> Option<i128> {
    let unsigned = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (mantissa, exponent) = unsigned.split_once(['e', 'E']).unwrap_or((unsigned, "0"));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let exponent = exponent.parse::<i32>().ok()?;
    let digits = format!("{whole}{fraction}");
    let significant = digits.trim_end_matches('0');
    if significant.is_empty() {
        return Some(0);
    }
    let shift = exponent
        .checked_add(decimal_places)?
        .checked_sub(i32::try_from(fraction.len()).ok()?)?
        .checked_add(i32::try_from(digits.len() - significant.len()).ok()?)?;
    let n = significant.parse::<i128>().ok()?.checked_mul(multiplier)?;
    let scale = 10_i128.checked_pow(shift.unsigned_abs())?;
    let nanos = if shift >= 0 {
        n.checked_mul(scale)?
    } else {
        if n % scale != 0 {
            return None;
        }
        n / scale
    };
    // Two accepted timestamps can always be subtracted.
    (nanos <= i128::MAX / 2).then_some(if number.starts_with('-') {
        -nanos
    } else {
        nanos
    })
}

pub fn millis_in_nanos(number: &str) -> Option<i128> {
    decimal_nanos(number, 6, 1)
}

fn elapsed(label: &str) -> Option<i128> {
    let label = label.trim();
    let (number, places, multiplier) = [
        ("ms", 6, 1),
        ("µs", 3, 1),
        ("μs", 3, 1),
        ("us", 3, 1),
        ("秒", 9, 1),
        ("分", 9, 60),
        ("時間", 9, 3600),
    ]
    .into_iter()
    .find_map(|(unit, places, multiplier)| {
        label
            .strip_suffix(unit)
            .map(|n| (n.trim(), places, multiplier))
    })?;
    decimal_nanos(number, places, multiplier)
}

#[derive(Clone, Copy)]
pub enum Time {
    Elapsed(i128),
    Date(NaiveDate),
}

impl Time {
    pub fn parse(label: &str) -> Option<Self> {
        elapsed(label).map(Self::Elapsed).or_else(|| {
            NaiveDate::parse_from_str(label.trim(), "%Y-%m-%d")
                .ok()
                .map(Self::Date)
        })
    }

    pub fn since(self, start: Self) -> Option<i128> {
        match (self, start) {
            (Self::Elapsed(b), Self::Elapsed(a)) => Some(b - a),
            (Self::Date(b), Self::Date(a)) => Some((b - a).num_days().into()),
            _ => None,
        }
    }

    pub fn mismatch(self, start: Self, duration: &str) -> Option<String> {
        let diff = self.since(start)?;
        match self {
            Self::Elapsed(_) => {
                (diff != elapsed(duration)?).then(|| format_time(diff, NANOS, 9, "秒"))
            }
            Self::Date(_) => {
                let days: i128 = duration.trim().strip_suffix('日')?.trim().parse().ok()?;
                (diff != days).then(|| format!("{diff}日"))
            }
        }
    }
}

fn format_time(nanos: i128, factor: i128, decimals: usize, unit: &str) -> String {
    let sign = if nanos < 0 { "-" } else { "" };
    let abs = nanos.abs();
    let number = format!("{}.{:0decimals$}", abs / factor, abs % factor);
    format!(
        "{sign}{}{unit}",
        number.trim_end_matches('0').trim_end_matches('.')
    )
}

pub fn format_millis(nanos: i128) -> String {
    format_time(nanos, 1_000_000, 6, " ms")
}

#[cfg(test)]
mod tests {
    use super::Time;
    fn mismatch(start: &str, end: &str, duration: &str) -> Option<String> {
        Time::parse(end)?.mismatch(Time::parse(start)?, duration)
    }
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
