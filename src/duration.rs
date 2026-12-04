use chrono::NaiveDate;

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
}

pub fn format_millis(nanos: i128) -> String {
    let sign = if nanos < 0 { "-" } else { "" };
    let abs = nanos.abs();
    let number = format!("{}.{:06}", abs / 1_000_000, abs % 1_000_000);
    format!(
        "{sign}{} ms",
        number.trim_end_matches('0').trim_end_matches('.')
    )
}
