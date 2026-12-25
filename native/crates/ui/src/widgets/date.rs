//! Pure date/time-input models matching v0.3.3 DateInput / MonthPicker /
//! YearPicker / TimeInput usage (strict dash/dot formats, min/max, clearable,
//! day-picker month grid). Localized month/day labels are caller supplied.

/// Date input display format (`YYYY-MM-DD` or `YYYY.MM.DD`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DateFormat {
    #[default]
    Dash,
    Dot,
}

impl DateFormat {
    pub const fn separator(self) -> char {
        match self {
            Self::Dash => '-',
            Self::Dot => '.',
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn new(year: i32, month: u32, day: u32) -> Option<Self> {
        if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
            return None;
        }
        let max = days_in_month(year, month);
        if day == 0 || day > max {
            return None;
        }
        Some(Self { year, month, day })
    }

    pub fn parse(input: &str, format: DateFormat) -> Option<Self> {
        let sep = format.separator();
        let parts: Vec<&str> = input.trim().split(sep).collect();
        if parts.len() != 3 {
            return None;
        }
        if parts[0].len() == 4
            && parts[1].len() == 2
            && parts[2].len() == 2
            && parts.iter().all(|p| p.bytes().all(|b| b.is_ascii_digit()))
        {
            Self::new(
                parts[0].parse().ok()?,
                parts[1].parse().ok()?,
                parts[2].parse().ok()?,
            )
        } else {
            None
        }
    }

    pub fn format(self, format: DateFormat) -> String {
        let sep = format.separator();
        format!("{:04}{sep}{:02}{sep}{:02}", self.year, self.month, self.day)
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Clamps `date` into the optional min/max bounds (Mantine `minDate`/`maxDate`).
pub fn clamp_date(date: Date, min: Option<Date>, max: Option<Date>) -> Date {
    let mut out = date;
    if let Some(min) = min
        && out < min
    {
        out = min;
    }
    if let Some(max) = max
        && out > max
    {
        out = max;
    }
    out
}

pub fn date_allowed(date: Date, min: Option<Date>, max: Option<Date>) -> bool {
    min.is_none_or(|m| date >= m) && max.is_none_or(|m| date <= m)
}

/// Parses a date input value and enforces min/max and optional clearable empty
/// text. Returns `Ok(None)` for an empty clearable value.
pub fn parse_date_input(
    input: &str,
    format: DateFormat,
    min: Option<Date>,
    max: Option<Date>,
    clearable: bool,
) -> Result<Option<Date>, DateInputError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return if clearable {
            Ok(None)
        } else {
            Err(DateInputError::Empty)
        };
    }
    let date = Date::parse(trimmed, format).ok_or(DateInputError::InvalidFormat)?;
    if !date_allowed(date, min, max) {
        return Err(DateInputError::OutOfRange);
    }
    Ok(Some(date))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateInputError {
    Empty,
    InvalidFormat,
    OutOfRange,
}

/// Month input value (`YYYY-MM`) used by LichessOptionsPanel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Month {
    pub year: i32,
    pub month: u32,
}

impl Month {
    pub fn new(year: i32, month: u32) -> Option<Self> {
        ((1..=9999).contains(&year) && (1..=12).contains(&month))
            .then_some(Self { year, month })
    }

    pub fn parse(input: &str) -> Option<Self> {
        let (year, month) = input.trim().split_once('-')?;
        if year.len() != 4
            || month.len() != 2
            || !year.bytes().chain(month.bytes()).all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Self::new(year.parse().ok()?, month.parse().ok()?)
    }

    pub fn format(self) -> String {
        format!("{:04}-{:02}", self.year, self.month)
    }
}

/// Year input value (`YYYY`) used by MastersOptionsPanel.
pub fn parse_year(input: &str) -> Option<i32> {
    let trimmed = input.trim();
    if trimmed.len() != 4 || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let year: i32 = trimmed.parse().ok()?;
    (1..=9999).contains(&year).then_some(year)
}

/// Day-of-week independent calendar grid for a month, matching Mantine
/// `DatePicker` six-week (42-cell) grid. `week_starts_monday` covers both
/// locale conventions; cells outside the month are `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalendarMonth {
    pub year: i32,
    pub month: u32,
}

impl CalendarMonth {
    pub fn of(date: Date) -> Self {
        Self {
            year: date.year,
            month: date.month,
        }
    }

    pub fn shift_month(self, delta: i32) -> Option<Self> {
        let total = self.year * 12 + (self.month as i32 - 1) + delta;
        let year = total.div_euclid(12);
        let month = total.rem_euclid(12) as u32 + 1;
        Self::new(year, month)
    }

    pub fn shift_year(self, delta: i32) -> Option<Self> {
        Self::new(self.year + delta, self.month)
    }

    pub fn new(year: i32, month: u32) -> Option<Self> {
        ((1..=9999).contains(&year) && (1..=12).contains(&month))
            .then_some(Self { year, month })
    }

    /// `true` for Sunday; `false` for Saturday (Gregorian).
    fn weekday(self, day: u32) -> u32 {
        // Zeller-like calculation via days since epoch; practical range.
        let (y, m) = if self.month < 3 {
            (self.year - 1, self.month as i32 + 12)
        } else {
            (self.year, self.month as i32)
        };
        let k = y.rem_euclid(100);
        let j = y.div_euclid(100);
        let h = (day as i32
            + (13 * (m + 1)) / 5
            + k
            + k / 4
            + j / 4
            + 5 * j)
            .rem_euclid(7);
        // Zeller: 0=Saturday,1=Sunday,... convert to 0=Sunday.
        ((h + 6) % 7) as u32
    }

    /// 42 cells; `None` for padding days outside the month.
    pub fn cells(self, week_starts_monday: bool) -> [Option<u32>; 42] {
        let mut cells = [None; 42];
        let total = days_in_month(self.year, self.month);
        let first = self.weekday(1);
        let offset = if week_starts_monday {
            (first + 6) % 7
        } else {
            first
        } as usize;
        for day in 1..=total {
            let index = offset + (day as usize - 1);
            if index < 42 {
                cells[index] = Some(day);
            }
        }
        cells
    }

    pub fn date(self, day: u32) -> Option<Date> {
        Date::new(self.year, self.month, day)
    }
}

/// Calendar navigation keyboard action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalendarKey {
    PrevMonth,
    NextMonth,
    PrevYear,
    NextYear,
    None,
}

pub fn calendar_key_action(key: &str) -> CalendarKey {
    match key {
        "arrowleft" | "pageup" => CalendarKey::PrevMonth,
        "arrowright" | "pagedown" => CalendarKey::NextMonth,
        "arrowup" => CalendarKey::PrevYear,
        "arrowdown" => CalendarKey::NextYear,
        _ => CalendarKey::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_validation_leap_years_and_strict_formats() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2024, 4), 30);
        assert!(Date::new(2024, 2, 29).is_some());
        assert!(Date::new(2023, 2, 29).is_none());
        assert!(Date::new(2024, 13, 1).is_none());
        assert!(Date::new(2024, 0, 1).is_none());

        let date = Date::parse("2024-03-09", DateFormat::Dash).unwrap();
        assert_eq!(date, Date { year: 2024, month: 3, day: 9 });
        assert_eq!(date.format(DateFormat::Dash), "2024-03-09");
        assert_eq!(date.format(DateFormat::Dot), "2024.03.09");
        assert!(Date::parse("2024.03.09", DateFormat::Dash).is_none());
        assert!(Date::parse("2024-3-9", DateFormat::Dash).is_none());
        assert!(Date::parse("2024-13-09", DateFormat::Dash).is_none());
        assert!(Date::parse("2023-02-29", DateFormat::Dash).is_none());
    }

    #[test]
    fn date_input_bounds_and_clearable_behavior() {
        let min = Date::new(2024, 1, 1);
        let max = Date::new(2024, 12, 31);
        assert_eq!(
            parse_date_input(" 2024-06-15 ", DateFormat::Dash, min, max, true),
            Ok(Some(Date { year: 2024, month: 6, day: 15 }))
        );
        assert_eq!(
            parse_date_input("", DateFormat::Dash, min, max, true),
            Ok(None)
        );
        assert_eq!(
            parse_date_input("", DateFormat::Dash, min, max, false),
            Err(DateInputError::Empty)
        );
        assert_eq!(
            parse_date_input("2023-12-31", DateFormat::Dash, min, max, true),
            Err(DateInputError::OutOfRange)
        );
        assert_eq!(
            parse_date_input("bad", DateFormat::Dash, min, max, true),
            Err(DateInputError::InvalidFormat)
        );
        let clamped = clamp_date(Date::new(2025, 5, 5).unwrap(), min, max);
        assert_eq!(clamped, max.unwrap());
        assert!(date_allowed(Date::new(2024, 1, 1).unwrap(), min, max));
    }

    #[test]
    fn month_year_parsing_and_calendar_grid() {
        assert_eq!(Month::parse("2024-09"), Month::new(2024, 9));
        assert_eq!(Month::parse("2024-13"), None);
        assert_eq!(Month::parse("24-09"), None);
        assert_eq!(Month::new(2024, 9).unwrap().format(), "2024-09");
        assert_eq!(parse_year(" 2024 "), Some(2024));
        assert_eq!(parse_year("24"), None);
        assert_eq!(parse_year("0000"), None);

        let month = CalendarMonth::new(2024, 3).unwrap();
        // 2024-03-01 was a Friday.
        let sunday = month.cells(false);
        assert_eq!(sunday[5], Some(1));
        assert_eq!(sunday[5 + 30], Some(31));
        let monday = month.cells(true);
        assert_eq!(monday[4], Some(1));
        let next = month.shift_month(1).unwrap();
        assert_eq!(next, CalendarMonth { year: 2024, month: 4 });
        let prev_year = CalendarMonth::new(2024, 1).unwrap().shift_month(-1).unwrap();
        assert_eq!(prev_year, CalendarMonth { year: 2023, month: 12 });
        assert_eq!(month.shift_year(-1).unwrap().year, 2023);
        assert_eq!(
            calendar_key_action("arrowleft"),
            CalendarKey::PrevMonth
        );
        assert_eq!(calendar_key_action("x"), CalendarKey::None);
        assert!(month.date(31).is_some());
        assert!(month.date(32).is_none());
    }
}
