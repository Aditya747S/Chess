//! Pure duration/time-input helpers matching the current app's clock and engine
//! time control fields. Callers localize unit labels; symbols/suffixes are
//! protocol units ("ms", "s", "m", "h").

use crate::widgets::state::ValidationIssue;

/// Time unit for duration inputs (matches the old `TimeInput` select).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DurationUnit {
    #[default]
    Milliseconds,
    Seconds,
    Minutes,
    Hours,
}

impl DurationUnit {
    pub const ALL: [Self; 4] = [
        Self::Milliseconds,
        Self::Seconds,
        Self::Minutes,
        Self::Hours,
    ];

    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Milliseconds => "ms",
            Self::Seconds => "s",
            Self::Minutes => "m",
            Self::Hours => "h",
        }
    }

    /// Milliseconds represented by one unit. All values stay exact in `u64`.
    pub const fn multiplier_ms(self) -> u64 {
        match self {
            Self::Milliseconds => 1,
            Self::Seconds => 1_000,
            Self::Minutes => 60_000,
            Self::Hours => 3_600_000,
        }
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Converts a stored millisecond value into the displayed unit.
    pub fn from_ms(self, ms: u64) -> f64 {
        ms as f64 / self.multiplier_ms() as f64
    }

    /// Converts a displayed value in this unit into exact milliseconds.
    /// Fractional inputs that do not land on a whole millisecond are rejected.
    pub fn to_ms(self, value: f64) -> Result<u64, ValidationIssue> {
        if !value.is_finite() || value < 0.0 {
            return Err(ValidationIssue::InvalidDuration);
        }
        let ms = (value * self.multiplier_ms() as f64).round();
        if !ms.is_finite() || ms < 0.0 || ms > u64::MAX as f64 {
            return Err(ValidationIssue::InvalidDuration);
        }
        Ok(ms as u64)
    }
}

/// Formats milliseconds as exact decimal seconds for engine time controls.
pub fn time_seconds(ms: u64) -> String {
    if ms.is_multiple_of(1_000) {
        (ms / 1_000).to_string()
    } else {
        let raw = format!("{}.{:03}", ms / 1_000, ms % 1_000);
        let trimmed = raw.trim_end_matches('0');
        trimmed.trim_end_matches('.').to_owned()
    }
}

/// Parses decimal durations with optional `ms`, `s`, `min`, `m` or `h` suffix
/// without losing millisecond precision. `default_unit` is used when no
/// suffix is present.
pub fn parse_duration_ms(input: &str, default_unit: DurationUnit) -> Result<u64, ValidationIssue> {
    let text = input.trim();
    if text.is_empty() {
        return Err(ValidationIssue::InvalidDuration);
    }
    let (number, unit) = [
        ("ms", 1u64),
        ("min", 60_000),
        ("s", 1_000),
        ("m", 60_000),
        ("h", 3_600_000),
    ]
    .into_iter()
    .find_map(|(suffix, unit)| text.strip_suffix(suffix).map(|n| (n.trim(), unit)))
    .unwrap_or((text, default_unit.multiplier_ms()));

    let (whole, fraction) = match number.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (number, ""),
    };
    if (whole.is_empty() && fraction.is_empty())
        || number.matches('.').count() > 1
        || !whole.bytes().chain(fraction.bytes()).all(|byte| byte.is_ascii_digit())
    {
        return Err(ValidationIssue::InvalidDuration);
    }
    let whole = if whole.is_empty() {
        0
    } else {
        whole
            .parse::<u64>()
            .map_err(|_| ValidationIssue::InvalidDuration)?
    };
    let scale_u32 = u32::try_from(fraction.len()).map_err(|_| ValidationIssue::InvalidDuration)?;
    let scale = 10u64
        .checked_pow(scale_u32)
        .ok_or(ValidationIssue::InvalidDuration)?;
    let fraction_value = if fraction.is_empty() {
        0
    } else {
        fraction
            .parse::<u64>()
            .map_err(|_| ValidationIssue::InvalidDuration)?
    };
    let fractional_ms = fraction_value
        .checked_mul(unit)
        .ok_or(ValidationIssue::InvalidDuration)?;
    if !fractional_ms.is_multiple_of(scale) {
        return Err(ValidationIssue::InvalidDuration);
    }
    whole
        .checked_mul(unit)
        .and_then(|whole_ms| whole_ms.checked_add(fractional_ms / scale))
        .ok_or(ValidationIssue::InvalidDuration)
}

/// Formats a duration value in its selected unit without unnecessary decimals.
pub fn format_duration(ms: u64, unit: DurationUnit) -> String {
    let value = unit.from_ms(ms);
    let raw = format!("{value:.2}");
    let trimmed = raw.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_preserve_milliseconds() {
        for ms in [0, 1, 100, 1_001, 60_000, u64::MAX / 1_000] {
            assert_eq!(
                parse_duration_ms(&time_seconds(ms), DurationUnit::Seconds),
                Ok(ms)
            );
        }
    }

    #[test]
    fn durations_accept_units_and_fractions() {
        assert_eq!(parse_duration_ms("0.1s", DurationUnit::Minutes), Ok(100));
        assert_eq!(parse_duration_ms(" 0.1 s ", DurationUnit::Minutes), Ok(100));
        assert_eq!(parse_duration_ms("1.5", DurationUnit::Minutes), Ok(90_000));
        assert_eq!(parse_duration_ms("250ms", DurationUnit::Seconds), Ok(250));
        assert_eq!(parse_duration_ms(".5min", DurationUnit::Seconds), Ok(30_000));
        assert_eq!(parse_duration_ms("1h", DurationUnit::Milliseconds), Ok(3_600_000));
        assert_eq!(parse_duration_ms("0", DurationUnit::Seconds), Ok(0));
        for invalid in [
            "",
            ".",
            "-1",
            "NaN",
            "inf",
            "1+2",
            "0.0001s",
            "18446744073709551615h",
            "1.2.3",
        ] {
            assert_eq!(
                parse_duration_ms(invalid, DurationUnit::Seconds),
                Err(ValidationIssue::InvalidDuration),
                "{invalid}"
            );
        }
    }

    #[test]
    fn unit_conversion_and_formatting() {
        assert_eq!(DurationUnit::from_index(0), Some(DurationUnit::Milliseconds));
        assert_eq!(DurationUnit::from_index(3), Some(DurationUnit::Hours));
        assert_eq!(DurationUnit::from_index(4), None);
        assert_eq!(DurationUnit::Seconds.from_ms(1_500), 1.5);
        assert_eq!(DurationUnit::Hours.to_ms(1.5), Ok(5_400_000));
        assert_eq!(DurationUnit::Seconds.to_ms(-1.0), Err(ValidationIssue::InvalidDuration));
        assert_eq!(DurationUnit::Seconds.to_ms(f64::NAN), Err(ValidationIssue::InvalidDuration));
        assert_eq!(format_duration(90_000, DurationUnit::Minutes), "1.5");
        assert_eq!(format_duration(0, DurationUnit::Seconds), "0");
        assert_eq!(time_seconds(1_500), "1.5");
        assert_eq!(time_seconds(1_001), "1.001");
    }
}
