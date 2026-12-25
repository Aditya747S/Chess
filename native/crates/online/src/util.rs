//! Small dependency-free helpers shared across the online crate.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// `encodeURIComponent` semantics from JavaScript: unreserved characters are
/// `A-Z a-z 0-9 - _ . ! ~ * ' ( )`; UTF-8 bytes are percent-encoded uppercase.
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if unreserved {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

/// `URLSearchParams` serializer semantics: `application/x-www-form-urlencoded`.
/// Alphanumerics and `* - . _` stay; space becomes `+`; everything else is
/// percent-encoded with uppercase hex.
pub fn form_url_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for &byte in value.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'*' | b'-' | b'.' | b'_');
        if keep {
            out.push(byte as char);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

/// Builds `key=value&key=value` using `URLSearchParams` encoding.
pub fn query_string(params: &[(&str, String)]) -> String {
    let mut out = String::new();
    for (index, (key, value)) in params.iter().enumerate() {
        if index > 0 {
            out.push('&');
        }
        out.push_str(&form_url_encode(key));
        out.push('=');
        out.push_str(&form_url_encode(value));
    }
    out
}

pub fn percent_decode(value: &str, plus_as_space: bool) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'%' && index + 2 < bytes.len() {
            let hi = (bytes[index + 1] as char).to_digit(16);
            let lo = (bytes[index + 2] as char).to_digit(16);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                out.push(((hi << 4) | lo) as u8);
                index += 3;
                continue;
            }
        }
        if plus_as_space && byte == b'+' {
            out.push(b' ');
        } else {
            out.push(byte);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_query_pairs(query: &str) -> Vec<(String, String)> {
    query
        .trim_start_matches('?')
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((
                percent_decode(key, true),
                percent_decode(value, true),
            ))
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SimpleUrl {
    pub schema: String,
    pub host: String,
    pub path: String,
    pub query: Option<String>,
    pub fragment: Option<String>,
}

/// Minimal URL splitter enough for the v0.3.3 import/URL handling code.
pub fn parse_http_url(raw: &str) -> Option<SimpleUrl> {
    let raw = raw.trim();
    let (schema, _rest) = raw.split_once("://")?;
    if schema.is_empty() {
        return None;
    }
    let (rest_without_fragment, fragment) = match raw.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment.to_owned())),
        None => (raw, None),
    };
    let after_schema = rest_without_fragment.split_once("://")?.1;
    let (rest, query) = match after_schema.split_once('?') {
        Some((before, query)) => (before, Some(query.to_owned())),
        None => (after_schema, None),
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if authority.is_empty() {
        return None;
    }
    let host = authority.rsplit('@').next().unwrap_or(authority).to_ascii_lowercase();
    Some(SimpleUrl {
        schema: schema.to_ascii_lowercase(),
        host,
        path: path.to_owned(),
        query,
        fragment,
    })
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (year + if month <= 2 { 1 } else { 0 }, month as u32, day as u32)
}

fn split_epoch_ms(ms: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = ms.div_euclid(86_400_000);
    let millis = ms.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let hour = (millis / 3_600_000) as u32;
    let minute = ((millis % 3_600_000) / 60_000) as u32;
    let second = ((millis % 60_000) / 1000) as u32;
    let _millis = (millis % 1000) as u32;
    (year, month, day, hour, minute, second)
}

/// `JSON.stringify(new Date(ms))` format: `YYYY-MM-DDTHH:MM:SS.mmmZ`.
pub fn format_iso8601_utc(ms: i64) -> String {
    let (year, month, day, hour, minute, second) = split_epoch_ms(ms);
    let millis = ms.rem_euclid(1000);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Parses ISO-8601 timestamps (with `Z` or `±HH:MM`) into epoch milliseconds.
/// Also accepts a bare numeric millisecond string like JavaScript `Number`.
pub fn parse_timestamp(value: &str) -> Option<i64> {
    let text = value.trim();
    if let Ok(number) = text.parse::<i64>() {
        return Some(number);
    }
    let text = text.strip_suffix('Z').or_else(|| text.strip_suffix('z')).unwrap_or(text);
    let (date_part, time_part) = text.split_once('T').or_else(|| text.split_once(' '))?;
    let mut date_fields = date_part.split('-');
    let year: i64 = date_fields.next()?.parse().ok()?;
    let month: i64 = date_fields.next()?.parse().ok()?;
    let day: i64 = date_fields.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let trimmed_time = time_part.strip_suffix('Z').or_else(|| time_part.strip_suffix('z')).unwrap_or(time_part);
    let mut offset_minutes = 0i64;
    let mut time_text = trimmed_time;
    if let Some(index) = trimmed_time.rfind(['+', '-']) {
        let (time, offset) = trimmed_time.split_at(index);
        let sign = if offset.starts_with('-') { -1i64 } else { 1i64 };
        let offset = &offset[1..];
        let mut parts = offset.split(':');
        let hours: i64 = parts.next()?.parse().ok()?;
        let minutes: i64 = parts.next().unwrap_or("0").parse().ok()?;
        offset_minutes = sign * (hours * 60 + minutes);
        time_text = time;
    }
    let mut time_fields = time_text.split(':');
    let hour: i64 = time_fields.next().unwrap_or("0").parse().ok()?;
    let minute: i64 = time_fields.next().unwrap_or("0").parse().ok()?;
    let seconds_text = time_fields.next().unwrap_or("0");
    let (second_text, fraction_text) = seconds_text
        .split_once('.')
        .map_or((seconds_text, "0"), |(seconds, fraction)| (seconds, fraction));
    let second: i64 = second_text.parse().ok()?;
    let millis = {
        let mut fraction = fraction_text.chars().take(3).collect::<String>();
        while fraction.len() < 3 {
            fraction.push('0');
        }
        fraction.parse::<i64>().unwrap_or(0)
    };
    let days = days_from_civil(year, month, day);
    let ms = days * 86_400_000
        + (hour * 3600 + minute * 60 + second) * 1000
        + millis
        - offset_minutes * 60_000;
    Some(ms)
}

/// UTC year and 1-based month for archive filtering.
pub fn year_month_from_epoch_ms(ms: i64) -> (i64, u32) {
    let (year, month, _, _, _, _) = split_epoch_ms(ms);
    (year, month)
}

static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Generates a UUID-like identifier for catalog entries lacking an `id`.
/// Not security-sensitive; matches the v0.3.3 shape (`crypto.randomUUID()`).
pub fn generate_uuid_v4() -> String {
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut state = nanos ^ seq.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (std::process::id() as u64) << 32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let a = next();
    let b = next();
    let bytes: [u8; 16] = [
        (a >> 56) as u8,
        (a >> 48) as u8,
        (a >> 40) as u8,
        (a >> 32) as u8,
        ((a >> 24) as u8 & 0x0f) | 0x40,
        (a >> 16) as u8,
        (a >> 8) as u8,
        a as u8,
        ((b >> 56) as u8 & 0x3f) | 0x80,
        (b >> 48) as u8,
        (b >> 40) as u8,
        (b >> 32) as u8,
        (b >> 24) as u8,
        (b >> 16) as u8,
        (b >> 8) as u8,
        b as u8,
    ];
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

/// JavaScript `Number.isNaN(Number(query))` approximation used by
/// `getFidePlayer`: numeric-looking strings take the id endpoint.
pub fn is_js_number(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return true; // Number("") === 0, not NaN
    }
    if let Some(hex) = trimmed.strip_prefix("0x").or_else(|| trimmed.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).is_ok();
    }
    trimmed.parse::<f64>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_components_like_javascript() {
        assert_eq!(encode_uri_component("Magnus Carlsen"), "Magnus%20Carlsen");
        assert_eq!(encode_uri_component("a/b?c=d&e"), "a%2Fb%3Fc%3Dd%26e");
        assert_eq!(form_url_encode("rnbqkbnr/pppppppp/8/8 w KQkq - 0 1"), "rnbqkbnr%2Fpppppppp%2F8%2F8+w+KQkq+-+0+1");
        assert_eq!(form_url_encode("bullet,blitz"), "bullet%2Cblitz");
        assert_eq!(parse_query_pairs("?code=a%2Fb&state=x+y"), vec![
            ("code".to_owned(), "a/b".to_owned()),
            ("state".to_owned(), "x y".to_owned()),
        ]);
    }

    #[test]
    fn formats_and_parses_timestamps_like_json_date() {
        assert_eq!(format_iso8601_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_iso8601_utc(1000), "1970-01-01T00:00:01.000Z");
        assert_eq!(parse_timestamp("1970-01-01T00:00:01.000Z"), Some(1000));
        assert_eq!(parse_timestamp("2020-02-29T12:34:56.789Z"), Some(1_582_979_696_789));
        assert_eq!(parse_timestamp("1000"), Some(1000));
        assert_eq!(year_month_from_epoch_ms(1_700_000_000_000), (2023, 11));
    }

    #[test]
    fn parses_urls() {
        let url = parse_http_url("https://lichess.org/game/export/abcd1234?clocks=true").unwrap();
        assert_eq!(url.host, "lichess.org");
        assert_eq!(url.path, "/game/export/abcd1234");
        assert_eq!(url.query.as_deref(), Some("clocks=true"));
        assert!(parse_http_url("not a url").is_none());
    }

    #[test]
    fn generates_unique_ids() {
        let a = generate_uuid_v4();
        let b = generate_uuid_v4();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
    }
}
