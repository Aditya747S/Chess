//! FSRS-compatible spaced-repetition scheduler.
//!
//! The current app persists `ts-fsrs` cards (`due`, `stability`, `difficulty`,
//! `elapsed_days`, `scheduled_days`, `reps`, `lapses`, `state`, `last_review`)
//! and uses `ts-fsrs` 3.5.7 with `generatorParameters({ enable_fuzz: true })`.
//! This module preserves those fields and the FSRS-4.5 scheduling formulas
//! (default weights and retention 0.9). Timestamps are stored as epoch
//! milliseconds; legacy ISO-8601 date strings are accepted when deserializing.
//!
//! Fuzz reproduces `ts-fsrs` 3.5.7 exactly: seed `String(date.getTime()) +
//! String(card.reps)` through `seedrandom` (David Bau's RC4-based generator,
//! including its RC4-drop[256]), then floors into the computed fuzz range.

use std::fmt;

use serde::de::{self, Error as _, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Deserializer, Serialize};

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;

/// FSRS forgetting-curve decay.
pub const DECAY: f64 = -0.5;
/// `0.9^(1 / DECAY) - 1`, i.e. 19/81.
pub const FACTOR: f64 = 19.0 / 81.0;
/// Maximum stored interval in days.
pub const DEFAULT_MAXIMUM_INTERVAL: u32 = 36_500;
/// Target recall probability.
pub const DEFAULT_REQUEST_RETENTION: f64 = 0.9;
/// `ts-fsrs` 3.5.7 default weights (FSRS-4.5).
pub const DEFAULT_W: [f64; 17] = [
    0.5701, 1.4436, 4.1386, 10.9355, 5.1443, 1.2006, 0.8627, 0.0362, 1.629, 0.1342, 1.0166,
    2.1174, 0.0839, 0.3204, 1.4676, 0.219, 2.8237,
];

/// Epoch milliseconds. Serializes as an integer and deserializes from an
/// integer, float or ISO-8601 date string (matching persisted JS `Date` JSON).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(pub i64);

impl Timestamp {
    pub const fn from_ms(ms: i64) -> Self {
        Self(ms)
    }

    pub const fn ms(self) -> i64 {
        self.0
    }

    pub fn days_between(later: Timestamp, earlier: Timestamp) -> i64 {
        date_diff_days(later, earlier)
    }

    fn plus_minutes(self, minutes: i64) -> Self {
        Self(self.0.saturating_add(minutes.saturating_mul(MINUTE_MS)))
    }

    fn plus_days(self, days: u32) -> Self {
        Self(self.0.saturating_add(i64::from(days).saturating_mul(DAY_MS)))
    }
}

impl From<i64> for Timestamp {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<Timestamp> for i64 {
    fn from(value: Timestamp) -> Self {
        value.0
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_i64(self.0)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TimestampVisitor;
        impl Visitor<'_> for TimestampVisitor {
            type Value = Timestamp;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("epoch milliseconds or an ISO-8601 timestamp")
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                Ok(Timestamp(value))
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(Timestamp(value as i64))
            }
            fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
                if value.is_finite() {
                    Ok(Timestamp(value as i64))
                } else {
                    Err(E::custom("non-finite timestamp"))
                }
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                parse_iso_ms(value)
                    .map(Timestamp)
                    .ok_or_else(|| E::custom(format!("invalid timestamp: {value}")))
            }
            fn visit_string<E: de::Error>(self, value: String) -> Result<Self::Value, E> {
                self.visit_str(&value)
            }
        }
        deserializer.deserialize_any(TimestampVisitor)
    }
}

fn date_diff_days(now: Timestamp, before: Timestamp) -> i64 {
    let diff = now.0.saturating_sub(before.0);
    // JS date_diff uses Math.floor(diff / day), which rounds negative values down.
    diff.div_euclid(DAY_MS)
}

/// Parse an ISO-8601 UTC/offset timestamp (`YYYY-MM-DDTHH:MM:SS[.fff][Z|±HH:MM]`)
/// into epoch milliseconds. Also accepts a plain integer string.
pub fn parse_iso_ms(value: &str) -> Option<i64> {
    let value = value.trim();
    if value.is_empty() || !value.is_ascii() {
        return None;
    }
    if let Ok(ms) = value.parse::<i64>() {
        return Some(ms);
    }
    let bytes = value.as_bytes();
    if bytes.len() < 19 {
        return None;
    }
    let y: i64 = value.get(0..4)?.parse().ok()?;
    let mo: u32 = value.get(5..7)?.parse().ok()?;
    let d: u32 = value.get(8..10)?.parse().ok()?;
    if value.as_bytes().get(4) != Some(&b'-') || value.as_bytes().get(7) != Some(&b'-') {
        return None;
    }
    let sep = *value.as_bytes().get(10)?;
    if sep != b'T' && sep != b't' && sep != b' ' {
        return None;
    }
    let hh: u32 = value.get(11..13)?.parse().ok()?;
    let mm: u32 = value.get(14..16)?.parse().ok()?;
    let ss: u32 = value.get(17..19)?.parse().ok()?;
    if value.as_bytes().get(13) != Some(&b':') || value.as_bytes().get(16) != Some(&b':') {
        return None;
    }
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let mut rest = &value[19..];
    let mut millis: i64 = 0;
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        let frac = &after_dot[..digits];
        let mut scaled = frac.chars().take(3).collect::<String>();
        while scaled.len() < 3 {
            scaled.push('0');
        }
        millis = scaled.parse().ok()?;
        rest = &after_dot[digits..];
    }
    let offset_minutes: i64 = if rest.is_empty() || rest == "Z" || rest == "z" {
        0
    } else if let Some(sign) = rest.strip_prefix('+').or_else(|| rest.strip_prefix('-')) {
        let positive = rest.starts_with('+');
        let (oh, om) = if let Some((h, m)) = sign.split_once(':') {
            (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)
        } else if sign.len() == 4 {
            (sign[..2].parse::<i64>().ok()?, sign[2..].parse::<i64>().ok()?)
        } else {
            return None;
        };
        if oh > 23 || om > 59 {
            return None;
        }
        let total = oh * 60 + om;
        if positive { total } else { -total }
    } else {
        return None;
    };
    let days = days_from_civil(y, mo, d);
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(i64::from(hh) * 3_600 + i64::from(mm) * 60 + i64::from(ss))?;
    let ms = seconds
        .checked_mul(1_000)?
        .checked_add(millis)?
        .checked_sub(offset_minutes * 60_000)?;
    Some(ms)
}

/// Days since 1970-01-01 for a proleptic Gregorian date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (i64::from(month) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Card lifecycle state, numeric values matching `ts-fsrs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum State {
    #[default]
    New = 0,
    Learning = 1,
    Review = 2,
    Relearning = 3,
}

impl State {
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => State::New,
            1 => State::Learning,
            2 => State::Review,
            3 => State::Relearning,
            _ => return None,
        })
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

impl Serialize for State {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.as_u8())
    }
}

impl<'de> Deserialize<'de> for State {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StateVisitor;
        impl Visitor<'_> for StateVisitor {
            type Value = State;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a state number or name")
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                u8::try_from(value)
                    .ok()
                    .and_then(State::from_u8)
                    .ok_or_else(|| E::custom(format!("invalid state: {value}")))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                if value < 0 {
                    return Err(E::custom(format!("invalid state: {value}")));
                }
                self.visit_u64(value as u64)
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                let normalized = value.to_ascii_lowercase();
                match normalized.as_str() {
                    "new" => Ok(State::New),
                    "learning" => Ok(State::Learning),
                    "review" => Ok(State::Review),
                    "relearning" => Ok(State::Relearning),
                    _ => Err(E::custom(format!("invalid state: {value}"))),
                }
            }
        }
        deserializer.deserialize_any(StateVisitor)
    }
}

/// User answer grade for a review (numeric values matching `ts-fsrs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Rating {
    Manual = 0,
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Rating {
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Rating::Manual,
            1 => Rating::Again,
            2 => Rating::Hard,
            3 => Rating::Good,
            4 => Rating::Easy,
            _ => return None,
        })
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn grade(self) -> Option<Grade> {
        Some(match self {
            Rating::Manual => return None,
            Rating::Again => Grade::Again,
            Rating::Hard => Grade::Hard,
            Rating::Good => Grade::Good,
            Rating::Easy => Grade::Easy,
        })
    }
}

impl Serialize for Rating {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.as_u8())
    }
}

impl<'de> Deserialize<'de> for Rating {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RatingVisitor;
        impl Visitor<'_> for RatingVisitor {
            type Value = Rating;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a rating number or name")
            }
            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
                u8::try_from(value)
                    .ok()
                    .and_then(Rating::from_u8)
                    .ok_or_else(|| E::custom(format!("invalid rating: {value}")))
            }
            fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
                if value < 0 {
                    return Err(E::custom(format!("invalid rating: {value}")));
                }
                self.visit_u64(value as u64)
            }
            fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
                let normalized = value.to_ascii_lowercase();
                match normalized.as_str() {
                    "manual" => Ok(Rating::Manual),
                    "again" => Ok(Rating::Again),
                    "hard" => Ok(Rating::Hard),
                    "good" => Ok(Rating::Good),
                    "easy" => Ok(Rating::Easy),
                    _ => Err(E::custom(format!("invalid rating: {value}"))),
                }
            }
        }
        deserializer.deserialize_any(RatingVisitor)
    }
}

/// Review grade the scheduler accepts (Manual is log-only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Grade {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::Again, Grade::Hard, Grade::Good, Grade::Easy];

    pub const fn rating(self) -> Rating {
        match self {
            Grade::Again => Rating::Again,
            Grade::Hard => Rating::Hard,
            Grade::Good => Rating::Good,
            Grade::Easy => Rating::Easy,
        }
    }

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            1 => Grade::Again,
            2 => Grade::Hard,
            3 => Grade::Good,
            4 => Grade::Easy,
            _ => return None,
        })
    }
}

impl From<Grade> for Rating {
    fn from(grade: Grade) -> Self {
        grade.rating()
    }
}

impl Serialize for Grade {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(self.as_u8())
    }
}

impl<'de> Deserialize<'de> for Grade {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let rating = Rating::deserialize(deserializer)?;
        rating
            .grade()
            .ok_or_else(|| D::Error::custom("manual rating cannot schedule a card"))
    }
}

/// Persisted scheduling state for one card. Field names and semantics match
/// the `ts-fsrs` `Card` stored in the current app's practice decks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    pub due: Timestamp,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: u32,
    pub scheduled_days: u32,
    pub reps: u32,
    pub lapses: u32,
    pub state: State,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_review: Option<Timestamp>,
}

impl Default for Card {
    fn default() -> Self {
        Self::new(0)
    }
}

/// Coarse practice state used by the current app's deck list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardStatus {
    Unseen,
    Due,
    Practiced,
}

impl Card {
    /// Equivalent of `createEmptyCard(now)`.
    pub fn new(now_ms: i64) -> Self {
        Self {
            due: Timestamp(now_ms),
            stability: 0.0,
            difficulty: 0.0,
            elapsed_days: 0,
            scheduled_days: 0,
            reps: 0,
            lapses: 0,
            state: State::New,
            last_review: None,
        }
    }

    /// True when the card has been reviewed and is due (new cards are unseen,
    /// matching `getPositionStatus` in the current app).
    pub fn is_due(&self, now_ms: i64) -> bool {
        self.reps > 0 && self.due.0 <= now_ms
    }

    pub fn status(&self, now_ms: i64) -> CardStatus {
        if self.reps == 0 {
            CardStatus::Unseen
        } else if self.due.0 <= now_ms {
            CardStatus::Due
        } else {
            CardStatus::Practiced
        }
    }

    /// Grades the card with the default scheduler (current app parameters).
    pub fn answered(self, grade: Grade, now_ms: i64) -> Self {
        Scheduler::default().review(&self, grade, now_ms).card
    }
}

/// Review log entry matching the `ts-fsrs` `ReviewLog` fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewLog {
    pub rating: Rating,
    pub state: State,
    pub due: Timestamp,
    pub stability: f64,
    pub difficulty: f64,
    pub elapsed_days: u32,
    pub last_elapsed_days: u32,
    pub scheduled_days: u32,
    pub review: Timestamp,
}

/// The resulting card and its log for one grade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecordLogItem {
    pub card: Card,
    pub log: ReviewLog,
}

/// The four possible outcomes of reviewing a card, matching `f.repeat`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewChoices {
    pub again: RecordLogItem,
    pub hard: RecordLogItem,
    pub good: RecordLogItem,
    pub easy: RecordLogItem,
}

impl ReviewChoices {
    pub fn get(&self, grade: Grade) -> &RecordLogItem {
        match grade {
            Grade::Again => &self.again,
            Grade::Hard => &self.hard,
            Grade::Good => &self.good,
            Grade::Easy => &self.easy,
        }
    }

    pub fn into_get(self, grade: Grade) -> RecordLogItem {
        match grade {
            Grade::Again => self.again,
            Grade::Hard => self.hard,
            Grade::Good => self.good,
            Grade::Easy => self.easy,
        }
    }
}

/// Scheduler parameters. Defaults match the current app's `ts-fsrs` setup
/// (`enable_fuzz: true`), unlike the upstream default of `false`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FsrsParams {
    pub request_retention: f64,
    pub maximum_interval: u32,
    pub w: [f64; 17],
    pub enable_fuzz: bool,
}

impl Default for FsrsParams {
    fn default() -> Self {
        Self {
            request_retention: DEFAULT_REQUEST_RETENTION,
            maximum_interval: DEFAULT_MAXIMUM_INTERVAL,
            w: DEFAULT_W,
            enable_fuzz: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scheduler {
    params: FsrsParams,
    interval_modifier: f64,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new(FsrsParams::default())
    }
}

impl Scheduler {
    pub fn new(mut params: FsrsParams) -> Self {
        params.maximum_interval = params.maximum_interval.max(1);
        let interval_modifier = Self::calculate_interval_modifier(params.request_retention);
        Self {
            params,
            interval_modifier,
        }
    }

    pub fn params(&self) -> &FsrsParams {
        &self.params
    }

    /// `I(r, s) = (r^(1 / DECAY) - 1) / FACTOR`.
    fn calculate_interval_modifier(request_retention: f64) -> f64 {
        let retention = if request_retention.is_finite() && request_retention > 0.0 {
            request_retention.min(1.0)
        } else {
            DEFAULT_REQUEST_RETENTION
        };
        round8((retention.powf(1.0 / DECAY) - 1.0) / FACTOR)
    }

    fn init_stability(&self, grade: Grade) -> f64 {
        self.params.w[(grade as usize) - 1].max(0.1)
    }

    fn init_difficulty(&self, grade: Grade) -> f64 {
        let raw = self.params.w[4] - (f64::from(grade.as_u8()) - 3.0) * self.params.w[5];
        round8(raw.clamp(1.0, 10.0))
    }

    fn next_difficulty(&self, difficulty: f64, grade: Grade) -> f64 {
        let current = difficulty - self.params.w[6] * (f64::from(grade.as_u8()) - 3.0);
        let mean = round8(self.params.w[7] * self.params.w[4] + (1.0 - self.params.w[7]) * current);
        round8(mean.clamp(1.0, 10.0))
    }

    fn next_recall_stability(
        &self,
        difficulty: f64,
        stability: f64,
        retrievability: f64,
        grade: Grade,
    ) -> f64 {
        let hard_factor = if grade == Grade::Hard {
            self.params.w[15]
        } else {
            1.0
        };
        let easy_factor = if grade == Grade::Easy {
            self.params.w[16]
        } else {
            1.0
        };
        let value = stability
            * (1.0
                + self.params.w[8].exp()
                    * (11.0 - difficulty)
                    * stability.powf(-self.params.w[9])
                    * (((1.0 - retrievability) * self.params.w[10]).exp() - 1.0)
                    * hard_factor
                    * easy_factor);
        round8(value)
    }

    fn next_forget_stability(&self, difficulty: f64, stability: f64, retrievability: f64) -> f64 {
        let value = self.params.w[11]
            * difficulty.powf(-self.params.w[12])
            * ((stability + 1.0).powf(self.params.w[13]) - 1.0)
            * ((1.0 - retrievability) * self.params.w[14]).exp();
        round8(value)
    }

    pub fn forgetting_curve(&self, elapsed_days: f64, stability: f64) -> f64 {
        if stability <= 0.0 {
            return 0.0;
        }
        round8((1.0 + FACTOR * elapsed_days / stability).powf(DECAY))
    }

    fn fuzz_range(&self, interval: u32, elapsed_days: u32) -> (u32, u32) {
        let interval_f = f64::from(interval);
        let mut delta = 1.0;
        for (start, end, factor) in [
            (2.5, 7.0, 0.15),
            (7.0, 20.0, 0.10),
            (20.0, f64::INFINITY, 0.05),
        ] {
            delta += factor * (interval_f.min(end) - start).max(0.0);
        }
        let clamped = interval_f.min(f64::from(self.params.maximum_interval));
        let mut min_ivl = 2i64.max((clamped - delta).round() as i64);
        let max_ivl = ((clamped + delta).round() as i64).min(i64::from(self.params.maximum_interval));
        if clamped > f64::from(elapsed_days) {
            min_ivl = min_ivl.max(i64::from(elapsed_days) + 1);
        }
        min_ivl = min_ivl.min(max_ivl);
        (min_ivl.max(0) as u32, max_ivl.max(0) as u32)
    }

    fn apply_fuzz(
        &self,
        interval: u32,
        elapsed_days: u32,
        enable_fuzz: bool,
        now_ms: i64,
        reps: u32,
    ) -> u32 {
        if !enable_fuzz || interval < 3 {
            return interval;
        }
        let (min_ivl, max_ivl) = self.fuzz_range(interval, elapsed_days);
        if max_ivl <= min_ivl {
            return min_ivl;
        }
        let roll = fuzz_roll(now_ms, reps);
        let width = f64::from(max_ivl - min_ivl + 1);
        min_ivl + (roll * width).floor() as u32
    }

    fn next_interval_for(
        &self,
        stability: f64,
        elapsed_days: u32,
        now_ms: i64,
        reps: u32,
        enable_fuzz: bool,
    ) -> u32 {
        let interval = (stability * self.interval_modifier)
            .round()
            .clamp(1.0, f64::from(self.params.maximum_interval)) as u32;
        self.apply_fuzz(interval, elapsed_days, enable_fuzz, now_ms, reps)
    }

    /// Next interval in days for a stability value, using this scheduler's
    /// fuzz setting and a fixed seed (use [`Scheduler::repeat`] for a card).
    pub fn next_interval(&self, stability: f64, elapsed_days: u32) -> u32 {
        self.next_interval_for(stability, elapsed_days, 0, 0, self.params.enable_fuzz)
    }

    fn schedule(
        now: Timestamp,
        again: &mut Card,
        hard: &mut Card,
        good: &mut Card,
        easy: &mut Card,
        hard_interval: u32,
        good_interval: u32,
        easy_interval: u32,
    ) {
        again.scheduled_days = 0;
        hard.scheduled_days = hard_interval;
        good.scheduled_days = good_interval;
        easy.scheduled_days = easy_interval;
        again.due = now.plus_minutes(5);
        hard.due = if hard_interval > 0 {
            now.plus_days(hard_interval)
        } else {
            now.plus_minutes(10)
        };
        good.due = now.plus_days(good_interval);
        easy.due = now.plus_days(easy_interval);
    }

    /// Computes all four possible outcomes for `card` at `now_ms`.
    pub fn repeat(&self, card: &Card, now_ms: i64) -> ReviewChoices {
        let now = Timestamp(now_ms);
        let last_review_for_log = card.last_review.unwrap_or(card.due);
        let last_elapsed_days = card.elapsed_days;

        let mut base = card.clone();
        base.elapsed_days = if card.state == State::New {
            0
        } else {
            date_diff_days(now, last_review_for_log).max(0) as u32
        };
        base.last_review = Some(now);
        base.reps = card.reps.saturating_add(1);

        let mut again = base.clone();
        let mut hard = base.clone();
        let mut good = base.clone();
        let mut easy = base.clone();

        match card.state {
            State::New => {
                again.state = State::Learning;
                hard.state = State::Learning;
                good.state = State::Learning;
                easy.state = State::Review;
            }
            State::Learning | State::Relearning => {
                again.state = card.state;
                hard.state = card.state;
                good.state = State::Review;
                easy.state = State::Review;
            }
            State::Review => {
                again.state = State::Relearning;
                hard.state = State::Review;
                good.state = State::Review;
                easy.state = State::Review;
                again.lapses = again.lapses.saturating_add(1);
            }
        }

        let fuzz = self.params.enable_fuzz;
        let reps = base.reps;
        match card.state {
            State::New => {
                for (target, grade) in [
                    (&mut again, Grade::Again),
                    (&mut hard, Grade::Hard),
                    (&mut good, Grade::Good),
                    (&mut easy, Grade::Easy),
                ] {
                    target.difficulty = self.init_difficulty(grade);
                    target.stability = self.init_stability(grade);
                }
                again.due = now.plus_minutes(1);
                hard.due = now.plus_minutes(5);
                good.due = now.plus_minutes(10);
                let easy_interval = self.next_interval_for(
                    easy.stability,
                    base.elapsed_days,
                    now_ms,
                    reps,
                    fuzz,
                );
                easy.scheduled_days = easy_interval;
                easy.due = now.plus_days(easy_interval);
            }
            State::Learning | State::Relearning => {
                let good_interval = self.next_interval_for(
                    good.stability,
                    base.elapsed_days,
                    now_ms,
                    reps,
                    fuzz,
                );
                let easy_interval = self
                    .next_interval_for(easy.stability, base.elapsed_days, now_ms, reps, fuzz)
                    .max(good_interval.saturating_add(1));
                Self::schedule(
                    now,
                    &mut again,
                    &mut hard,
                    &mut good,
                    &mut easy,
                    0,
                    good_interval,
                    easy_interval,
                );
            }
            State::Review => {
                let last_difficulty = card.difficulty;
                let last_stability = card.stability;
                let retrievability =
                    self.forgetting_curve(f64::from(base.elapsed_days), last_stability);
                for (target, grade) in [
                    (&mut again, Grade::Again),
                    (&mut hard, Grade::Hard),
                    (&mut good, Grade::Good),
                    (&mut easy, Grade::Easy),
                ] {
                    target.difficulty = self.next_difficulty(last_difficulty, grade);
                    target.stability = if grade == Grade::Again {
                        self.next_forget_stability(
                            last_difficulty,
                            last_stability,
                            retrievability,
                        )
                    } else {
                        self.next_recall_stability(
                            last_difficulty,
                            last_stability,
                            retrievability,
                            grade,
                        )
                    };
                }
                let hard_interval = self.next_interval_for(
                    hard.stability,
                    base.elapsed_days,
                    now_ms,
                    reps,
                    fuzz,
                );
                let mut good_interval = self.next_interval_for(
                    good.stability,
                    base.elapsed_days,
                    now_ms,
                    reps,
                    fuzz,
                );
                let hard_interval = hard_interval.min(good_interval);
                good_interval = good_interval.max(hard_interval.saturating_add(1));
                let easy_interval = self
                    .next_interval_for(easy.stability, base.elapsed_days, now_ms, reps, fuzz)
                    .max(good_interval.saturating_add(1));
                Self::schedule(
                    now,
                    &mut again,
                    &mut hard,
                    &mut good,
                    &mut easy,
                    hard_interval,
                    good_interval,
                    easy_interval,
                );
            }
        }

        let log = |rating: Rating| ReviewLog {
            rating,
            state: card.state,
            due: last_review_for_log,
            stability: card.stability,
            difficulty: card.difficulty,
            elapsed_days: base.elapsed_days,
            last_elapsed_days,
            scheduled_days: card.scheduled_days,
            review: now,
        };

        ReviewChoices {
            again: RecordLogItem {
                card: again,
                log: log(Rating::Again),
            },
            hard: RecordLogItem {
                card: hard,
                log: log(Rating::Hard),
            },
            good: RecordLogItem {
                card: good,
                log: log(Rating::Good),
            },
            easy: RecordLogItem {
                card: easy,
                log: log(Rating::Easy),
            },
        }
    }

    /// Grades one card with a single grade.
    pub fn review(&self, card: &Card, grade: Grade, now_ms: i64) -> RecordLogItem {
        self.repeat(card, now_ms).into_get(grade)
    }

    /// Preview of the next due times for each grade.
    pub fn next_review_times(&self, card: &Card, now_ms: i64) -> [Timestamp; 4] {
        let choices = self.repeat(card, now_ms);
        [
            choices.again.card.due,
            choices.hard.card.due,
            choices.good.card.due,
            choices.easy.card.due,
        ]
    }

    /// Probability of recall after `elapsed_days` given card stability.
    pub fn get_retrievability(&self, card: &Card, now_ms: i64) -> Option<f64> {
        if card.state != State::Review {
            return None;
        }
        let elapsed = card
            .last_review
            .map(|last| date_diff_days(Timestamp(now_ms), last).max(0))
            .unwrap_or(0);
        Some(self.forgetting_curve(elapsed as f64, card.stability.round()))
    }

    /// ts-fsrs `reschedule`: recompute only review cards whose fuzz interval
    /// differs from their stored scheduled_days. The seed uses each card's
    /// last review timestamp and reps (deterministic replacement for ts-fsrs'
    /// scheduler-level seed).
    pub fn reschedule(&self, cards: &[Card], enable_fuzz: Option<bool>) -> Vec<Card> {
        let fuzz = enable_fuzz.unwrap_or(true);
        let mut out = Vec::new();
        for card in cards {
            if card.state != State::Review {
                continue;
            }
            let Some(last_review) = card.last_review else {
                continue;
            };
            let stored = card.scheduled_days;
            let stability = (card.stability * 100.0).round() / 100.0;
            let interval = self.next_interval_for(
                stability,
                card.elapsed_days,
                last_review.ms(),
                card.reps,
                fuzz,
            );
            if interval == stored || interval == 0 {
                continue;
            }
            let mut next = card.clone();
            next.scheduled_days = interval;
            next.due = Timestamp(
                last_review
                    .ms()
                    .saturating_add(i64::from(interval).saturating_mul(DAY_MS)),
            );
            out.push(next);
        }
        out
    }

    /// "Forget" a card without logging a user rating (Manual log).
    pub fn forget(&self, card: &Card, now_ms: i64, reset_counts: bool) -> RecordLogItem {
        let now = Timestamp(now_ms);
        let scheduled_days = if card.state == State::New {
            0
        } else {
            card.last_review
                .map(|last| date_diff_days(now, last).max(0) as u32)
                .unwrap_or(0)
        };
        let log = ReviewLog {
            rating: Rating::Manual,
            state: card.state,
            due: card.due,
            stability: card.stability,
            difficulty: card.difficulty,
            elapsed_days: 0,
            last_elapsed_days: card.elapsed_days,
            scheduled_days,
            review: now,
        };
        let mut next = card.clone();
        next.due = now;
        next.stability = 0.0;
        next.difficulty = 0.0;
        next.elapsed_days = 0;
        next.scheduled_days = 0;
        next.state = State::New;
        if reset_counts {
            next.reps = 0;
            next.lapses = 0;
        }
        RecordLogItem { card: next, log }
    }

    /// Undo a review using its log. Manual logs cannot be rolled back.
    pub fn rollback(&self, card: &Card, log: &ReviewLog) -> Result<Card, RollbackError> {
        if log.rating == Rating::Manual {
            return Err(RollbackError::Manual);
        }
        let (due, last_review, lapses) = match log.state {
            State::New => (log.due, None, 0),
            State::Learning | State::Relearning | State::Review => {
                let mut lapses = card.lapses;
                if log.rating == Rating::Again && log.state == State::Review {
                    lapses = lapses.saturating_sub(1);
                }
                (log.review, Some(log.due), lapses)
            }
        };
        Ok(Card {
            due,
            stability: log.stability,
            difficulty: log.difficulty,
            elapsed_days: log.last_elapsed_days,
            scheduled_days: log.scheduled_days,
            reps: card.reps.saturating_sub(1),
            lapses,
            state: log.state,
            last_review,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RollbackError {
    #[error("manual reviews cannot be rolled back")]
    Manual,
}

impl RollbackError {
    pub const fn translation_key(self) -> &'static str {
        "Trainer.Error.RollbackManual"
    }
}

fn round8(value: f64) -> f64 {
    (value * 1e8).round() / 1e8
}

/// `seedrandom(seed)()` from seedrandom 3.0.5 (RC4 + drop-256), matching
/// `ts-fsrs` 3.5.7's `apply_fuzz` seed exactly.
pub fn seedrandom(seed: &str) -> f64 {
    let key = seedrandom_key(seed);
    let mut arc = Arc4::new(&key);
    let mut n = arc.g(6) as f64;
    let mut d = 256f64.powi(6);
    let mut x: u32 = 0;
    let significance = 2f64.powi(52);
    let overflow = 2f64.powi(53);
    while n < significance {
        n = (n + f64::from(x)) * 256.0;
        d *= 256.0;
        x = arc.g(1) as u32;
    }
    while n >= overflow {
        n /= 2.0;
        d /= 2.0;
        x >>= 1;
    }
    (n + f64::from(x)) / d
}

fn seedrandom_key(seed: &str) -> Vec<u8> {
    let mut key: Vec<u8> = Vec::new();
    let mut seen = [false; 256];
    let mut smear: i32 = 0;
    for (j, code) in seed.encode_utf16().enumerate() {
        let idx = j & 255;
        if !seen[idx] {
            // First assignment: undefined * 19 is NaN and `smear ^= NaN` is 0.
            smear = 0;
            key.push((code & 255) as u8);
            seen[idx] = true;
        } else {
            smear ^= i32::from(key[idx]).wrapping_mul(19);
            key[idx] = ((smear.wrapping_add(i32::from(code))) & 255) as u8;
        }
    }
    if key.is_empty() {
        key.push(0);
    }
    key
}

struct Arc4 {
    s: [u8; 256],
    i: u8,
    j: u8,
}

impl Arc4 {
    fn new(key: &[u8]) -> Self {
        const ZERO: [u8; 1] = [0];
        let key: &[u8] = if key.is_empty() { &ZERO } else { key };
        let mut s = [0u8; 256];
        for (index, value) in s.iter_mut().enumerate() {
            *value = index as u8;
        }
        let mut j: u8 = 0;
        for i in 0..256usize {
            j = j
                .wrapping_add(key[i % key.len()])
                .wrapping_add(s[i]);
            s.swap(i, j as usize);
        }
        let mut arc = Self { s, i: 0, j: 0 };
        arc.g(256);
        arc
    }

    fn g(&mut self, count: usize) -> u64 {
        let mut r: u64 = 0;
        for _ in 0..count {
            self.i = self.i.wrapping_add(1);
            let t = self.s[self.i as usize];
            self.j = self.j.wrapping_add(t);
            self.s[self.i as usize] = self.s[self.j as usize];
            self.s[self.j as usize] = t;
            let index = self.s[self.i as usize].wrapping_add(self.s[self.j as usize]);
            r = r.wrapping_mul(256).wrapping_add(u64::from(self.s[index as usize]));
        }
        r
    }
}

/// Deterministic fuzz roll for a review timestamp and card reps.
fn fuzz_roll(now_ms: i64, reps: u32) -> f64 {
    seedrandom(&format!("{now_ms}{reps}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_card_matches_create_empty_card_and_first_steps() {
        let now = 1_700_000_000_000i64;
        let card = Card::new(now);
        assert_eq!(card.state, State::New);
        assert_eq!(card.reps, 0);
        assert!(!card.is_due(now));

        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let choices = scheduler.repeat(&card, now);
        assert_eq!(choices.again.card.state, State::Learning);
        assert_eq!(choices.again.card.due.ms(), now + 60_000);
        assert_eq!(choices.hard.card.due.ms(), now + 5 * 60_000);
        assert_eq!(choices.good.card.due.ms(), now + 10 * 60_000);
        assert_eq!(choices.good.card.state, State::Learning);
        assert_eq!(choices.easy.card.state, State::Review);
        // Easy initial stability w[3] = 10.9355 days -> 11 day interval.
        assert_eq!(choices.easy.card.scheduled_days, 11);
        assert_eq!(choices.easy.card.due.ms(), now + 11 * 86_400_000);
        assert!((choices.good.card.difficulty - 5.1443).abs() < 1e-6);
        assert_eq!(choices.good.log.rating, Rating::Good);
        assert_eq!(choices.good.log.state, State::New);
        assert_eq!(choices.good.log.due.ms(), now);
        assert_eq!(choices.good.log.review.ms(), now);
    }

    #[test]
    fn review_good_growing_intervals_are_deterministic() {
        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let mut card = Card::new(0);
        let mut now = 0i64;
        let mut history = Vec::new();
        for _ in 0..4 {
            let item = scheduler.review(&card, Grade::Good, now);
            card = item.card;
            history.push(card.scheduled_days);
            now = card.due.ms();
        }
        // First step is minutes (0 scheduled days), then review intervals grow.
        assert_eq!(history[0], 0);
        assert_eq!(history[1], 4);
        assert!(history[2] > history[1]);
        assert!(history[3] > history[2]);
        assert_eq!(card.state, State::Review);
        assert_eq!(card.reps, 4);
        assert!(scheduler.review(&card, Grade::Good, now).card.scheduled_days > history[3]);

        let mut other = Card::new(0);
        let mut other_now = 0i64;
        for _ in 0..4 {
            let item = scheduler.review(&other, Grade::Good, other_now);
            other = item.card;
            other_now = other.due.ms();
        }
        assert_eq!(card, other);
    }

    #[test]
    fn again_lapses_and_lowers_ease_like_fsrs() {
        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let card = Card::new(0);
        let first = scheduler.review(&card, Grade::Good, 0).card;
        assert_eq!(first.state, State::Learning);
        // Learning review keeps stability/difficulty and moves to Review with day steps.
        let second = scheduler.review(&first, Grade::Good, first.due.ms()).card;
        assert_eq!(second.state, State::Review);
        assert_eq!(second.stability, first.stability);
        let third = scheduler.review(&second, Grade::Again, second.due.ms()).card;
        assert_eq!(third.state, State::Relearning);
        assert_eq!(third.lapses, 1);
        assert_eq!(third.scheduled_days, 0);
        assert_eq!(third.due.ms(), second.due.ms() + 5 * 60_000);
        assert!(third.stability < second.stability);
        assert!(third.difficulty > second.difficulty);
        // Learning/relearning case is due in 5 minutes; answer Good after it.
        let recovered = scheduler.review(&third, Grade::Good, third.due.ms()).card;
        assert_eq!(recovered.state, State::Review);
        assert!(recovered.scheduled_days >= 1);
    }

    #[test]
    fn difficulty_and_intervals_clamp() {
        let params = FsrsParams {
            w: [0.1; 17],
            maximum_interval: 10,
            enable_fuzz: false,
            ..FsrsParams::default()
        };
        let scheduler = Scheduler::new(params);
        let mut card = scheduler.review(&Card::new(0), Grade::Easy, 0).card;
        let mut now = card.due.ms();
        assert!((1.0..=10.0).contains(&card.difficulty));
        for _ in 0..20 {
            let item = scheduler.review(&card, Grade::Easy, now);
            assert!(item.card.difficulty <= 10.0);
            assert!(item.card.difficulty >= 1.0);
            assert!(item.card.scheduled_days <= 10);
            assert!(item.card.scheduled_days >= 1);
            assert_eq!(
                item.card.due.ms(),
                now + i64::from(item.card.scheduled_days) * 86_400_000
            );
            card = item.card;
            now = card.due.ms();
        }
        // Fuzzed intervals stay inside the computed range.
        let fuzzed = Scheduler::default();
        for interval in [1u32, 2, 3, 4, 7, 20, 100, 365] {
            let (min, max) = fuzzed.fuzz_range(interval, 0);
            for reps in 0..50u32 {
                let fuzzed_interval = fuzzed.apply_fuzz(interval, 0, true, 1_700_000_000_000, reps);
                if interval < 3 {
                    assert_eq!(fuzzed_interval, interval);
                } else {
                    assert!(
                        fuzzed_interval >= min && fuzzed_interval <= max,
                        "{interval}: {fuzzed_interval} not in {min}..={max}"
                    );
                }
            }
        }
    }

    #[test]
    fn fuzz_is_deterministic_for_the_same_time_and_reps() {
        let scheduler = Scheduler::default();
        let card = Card::new(1_000_000);
        let a = scheduler.repeat(&card, 2_000_000);
        let b = scheduler.repeat(&card, 2_000_000);
        assert_eq!(a, b);
        assert_eq!(a.easy.card.due, b.easy.card.due);
        let roll_a = fuzz_roll(2_000_000, 1);
        let roll_b = fuzz_roll(3_000_000, 1);
        assert!((0.0..1.0).contains(&roll_a));
        assert!((0.0..1.0).contains(&roll_b));
        assert_ne!(roll_a, roll_b);
    }

    #[test]
    fn log_fields_preserve_pre_review_card() {
        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let card = Card::new(10_000);
        let item = scheduler.review(&card, Grade::Hard, 100_000);
        assert_eq!(item.log.rating, Rating::Hard);
        assert_eq!(item.log.state, State::New);
        assert_eq!(item.log.difficulty, 0.0);
        assert_eq!(item.log.stability, 0.0);
        assert_eq!(item.log.due.ms(), 10_000);
        assert_eq!(item.log.last_elapsed_days, 0);
        assert_eq!(item.log.elapsed_days, 0);
        assert_eq!(item.log.review.ms(), 100_000);
        assert_eq!(item.card.last_review, Some(Timestamp(100_000)));
        assert_eq!(item.card.reps, 1);
    }

    #[test]
    fn forget_and_rollback_round_trip() {
        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let card = Card::new(0);
        let first = scheduler.review(&card, Grade::Good, 0).card;
        let back = scheduler.rollback(&first, &scheduler.review(&card, Grade::Good, 0).log).unwrap();
        assert_eq!(back, card);

        let forgotten = scheduler.forget(&first, 500_000, true);
        assert_eq!(forgotten.card.state, State::New);
        assert_eq!(forgotten.card.reps, 0);
        assert_eq!(forgotten.card.lapses, 0);
        assert_eq!(forgotten.card.due, Timestamp(500_000));
        assert_eq!(forgotten.log.rating, Rating::Manual);
        assert!(matches!(
            scheduler.rollback(&forgotten.card, &forgotten.log),
            Err(RollbackError::Manual)
        ));
    }

    #[test]
    fn timestamps_deserialize_from_iso_and_numbers() {
        let ms = parse_iso_ms("2026-01-05T00:00:00.000Z").unwrap();
        assert_eq!(
            ms,
            days_from_civil(2026, 1, 5) * 86_400_000 + 0
        );
        assert_eq!(parse_iso_ms("1970-01-01T00:00:01Z"), Some(1000));
        assert_eq!(parse_iso_ms("1970-01-01T01:00:00+01:00"), Some(0));
        assert_eq!(parse_iso_ms("1700000000000"), Some(1_700_000_000_000));
        assert!(parse_iso_ms("not a date").is_none());

        let ts: Timestamp = serde_json::from_str("\"2026-01-05T00:00:00.000Z\"").unwrap();
        assert_eq!(ts.ms(), ms);
        let ts: Timestamp = serde_json::from_str("1234").unwrap();
        assert_eq!(ts, Timestamp(1234));
        assert_eq!(serde_json::to_string(&ts).unwrap(), "1234");
    }

    #[test]
    fn legacy_card_json_defaults_and_round_trips() {
        let legacy = serde_json::json!({
            "due": "2026-01-05T00:00:00.000Z",
            "stability": 1.5,
            "difficulty": 5.0,
            "elapsed_days": 2,
            "scheduled_days": 3,
            "reps": 4,
            "lapses": 1,
            "state": 2,
            "last_review": "2026-01-02T00:00:00.000Z"
        });
        let card: Card = serde_json::from_value(legacy).unwrap();
        assert_eq!(card.state, State::Review);
        assert_eq!(card.reps, 4);
        assert!(card.is_due(parse_iso_ms("2026-01-05T00:00:00.000Z").unwrap()));
        let back: Card = serde_json::from_str(&serde_json::to_string(&card).unwrap()).unwrap();
        assert_eq!(back, card);
    }

    #[test]
    fn retrievability_only_applies_to_review_cards() {
        let scheduler = Scheduler::new(FsrsParams {
            enable_fuzz: false,
            ..FsrsParams::default()
        });
        let card = Card::new(0);
        assert!(scheduler.get_retrievability(&card, 0).is_none());
        let mut review = Card {
            due: Timestamp(10 * 86_400_000),
            stability: 10.0,
            difficulty: 5.0,
            elapsed_days: 0,
            scheduled_days: 10,
            reps: 3,
            lapses: 0,
            state: State::Review,
            last_review: Some(Timestamp(0)),
        };
        let r = scheduler.get_retrievability(&review, 10 * 86_400_000).unwrap();
        assert!((r - 0.9).abs() < 0.01, "{r}");
        review.last_review = Some(Timestamp(0));
        assert!(scheduler.get_retrievability(&review, 0).unwrap() > 0.99);
    }
}
