//! Tables contain only data. See tables/README.md for provenance.
use std::borrow::Cow;
const NAMES: &[u8] = include_bytes!("../tables/names.bin");
const PUNCT: &[u8] = include_bytes!("../tables/punct.bin");

pub fn punctuation(c: char) -> bool {
    if c.is_ascii() {
        return c.is_ascii_punctuation();
    }
    // The unified ideograph range is one gap in the generated table.
    if ('\u{4e00}'..='\u{9fff}').contains(&c) {
        return false;
    }
    category(c)
}
fn category(c: char) -> bool {
    let code = c as u32;
    let (mut lo, mut hi) = (0, PUNCT.len() / 4);
    while lo < hi {
        let m = (lo + hi) / 2;
        if code < u32::from_le_bytes(PUNCT[4 * m..][..4].try_into().unwrap()) {
            hi = m
        } else {
            lo = m + 1
        }
    }
    lo % 2 == 1
}
fn entity_name(key: &[u8]) -> Option<&'static str> {
    const COUNT: usize = 2125;
    let at = |i| 2 * (COUNT + 1) + u16::from_le_bytes([NAMES[2 * i], NAMES[2 * i + 1]]) as usize;
    let (mut l, mut h) = (0, COUNT);
    while l < h {
        let m = (l + h) / 2;
        let row = &NAMES[at(m)..at(m + 1)];
        let n = row.iter().position(|b| *b == 0)?;
        match row[..n].cmp(key) {
            std::cmp::Ordering::Less => l = m + 1,
            std::cmp::Ordering::Greater => h = m,
            std::cmp::Ordering::Equal => return std::str::from_utf8(&row[n + 1..]).ok(),
        }
    }
    None
}
pub fn entity(s: &str) -> Option<(usize, Cow<'static, str>)> {
    let end = s.as_bytes().iter().take(36).position(|b| *b == b';')?;
    let key = s.get(1..end)?;
    if let Some(digits) = key.strip_prefix('#') {
        let (d, base, max) = if let Some(h) = digits.strip_prefix(['x', 'X']) {
            (h, 16, 6)
        } else {
            (digits, 10, 7)
        };
        if d.is_empty() || d.len() > max || !d.chars().all(|c| c.is_digit(base)) {
            return None;
        }
        let code = u32::from_str_radix(d, base).ok()?;
        let c = char::from_u32(code)
            .filter(|v| *v != '\0')
            .unwrap_or('\u{fffd}');
        Some((end + 1, Cow::Owned(c.to_string())))
    } else {
        Some((end + 1, Cow::Borrowed(entity_name(key.as_bytes())?)))
    }
}
pub fn decoded(s: &str) -> Cow<'_, str> {
    if !s.contains(['\\', '&', '\r']) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    while at < s.len() {
        let tail = &s[at..];
        if tail.starts_with('&')
            && let Some((n, value)) = entity(tail)
        {
            out.push_str(&value);
            at += n;
            continue;
        }
        if tail.starts_with('\\') && tail.as_bytes().get(1).is_some_and(u8::is_ascii_punctuation) {
            out.push(tail.as_bytes()[1] as char);
            at += 2;
            continue;
        }
        if tail.starts_with('\r') {
            out.push('\n');
            at += 1 + usize::from(tail.starts_with("\r\n"));
            continue;
        }
        let c = tail.chars().next().unwrap();
        out.push(c);
        at += c.len_utf8();
    }
    Cow::Owned(out)
}
#[test]
fn references_and_categories() {
    assert_eq!(decoded("A&amp;\\*&#x56db;"), "A&*四");
    assert_eq!(decoded("&NotEqualTilde;"), "≂̸");
    assert_eq!(decoded("&#0;"), "�");
    assert!(('\u{4e00}'..='\u{9fff}').all(|c| !category(c)));
    assert!(punctuation('。') && punctuation('±') && !punctuation('甲'));
}
