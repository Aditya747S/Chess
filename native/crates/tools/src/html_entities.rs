//! Port of `src/utils/htmlEntities.ts` used by opening names/display data.

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{00a0}",
        _ => return None,
    })
}

/// Decodes HTML entities in display strings (e.g. `Alekhine&#39;s Defence`).
/// Unknown entities are left untouched, matching the v0.3.3 helper.
pub fn decode_html_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'&' {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let Some(rel_end) = text[i + 1..].find(';') else {
            out.push('&');
            i += 1;
            continue;
        };
        let end = i + 1 + rel_end;
        let body = &text[i + 1..end];
        if let Some(decoded) = decode_entity_body(body) {
            out.push_str(&decoded);
            i = end + 1;
        } else {
            out.push('&');
            i += 1;
        }
    }
    out
}

fn decode_entity_body(body: &str) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    if let Some(rest) = body.strip_prefix('#') {
        let code = if let Some(hex) = rest.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            rest.parse::<u32>().ok()?
        };
        let ch = char::from_u32(code)?;
        return Some(ch.to_string());
    }
    if !body
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic())
        || !body
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric())
    {
        return None;
    }
    named_entity(body).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_named_and_numeric_entities() {
        assert_eq!(
            decode_html_entities("Alekhine&#39;s Defence &amp; &lt;x&gt;"),
            "Alekhine's Defence & <x>"
        );
        assert_eq!(decode_html_entities("&#x41;&#66;"), "AB");
        assert_eq!(decode_html_entities("&unknown; &amp"), "&unknown; &amp");
        assert_eq!(decode_html_entities("plain"), "plain");
    }
}
