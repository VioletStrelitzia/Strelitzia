//! Default full case folding for Markdown labels. Source and displayed
//! footnote spelling stay untouched. See tools/text_tables.py for the format.
const TABLE: &[u8] = include_bytes!("../tables/fold.bin");
const COUNT: usize = u32::from_le_bytes([TABLE[0], TABLE[1], TABLE[2], TABLE[3]]) as usize;
const KEY: u32 = (1 << 21) - 1;

enum Change {
    One(char),
    Many(&'static str),
}

#[inline]
fn word(offset: usize) -> u32 {
    u32::from_le_bytes(TABLE[offset..offset + 4].try_into().unwrap())
}

fn mapping(c: char) -> Option<Change> {
    let cp = c as u32;
    let (mut low, mut high) = (0, COUNT);
    while low < high {
        let mid = (low + high) / 2;
        if word(4 + 8 * mid) & KEY <= cp {
            low = mid + 1
        } else {
            high = mid
        }
    }
    let at = 4 + 8 * low.checked_sub(1)?;
    let descriptor = word(at);
    let delta = cp - (descriptor & KEY);
    if delta > (descriptor >> 21) & 511 || delta & (descriptor >> 30) & 1 != 0 {
        return None;
    }
    let value = word(at + 4);
    if descriptor >> 31 == 0 {
        char::from_u32(value + delta).map(Change::One)
    } else {
        let start = 4 + 8 * COUNT + (value & 0xffffff) as usize;
        let bytes = &TABLE[start..start + (value >> 24) as usize];
        Some(Change::Many(std::str::from_utf8(bytes).unwrap()))
    }
}

/// Borrow an unchanged label. All changed lookups in a document share one
/// scratch allocation, bounded by the 999-scalar label limit.
pub(super) fn key<'a>(label: &'a str, scratch: &'a mut String) -> &'a str {
    let mut start = 0;
    for (i, c) in label.char_indices() {
        let change = if c.is_ascii_uppercase() {
            Change::One(c.to_ascii_lowercase())
        } else if c.is_ascii() || ('\u{3400}'..='\u{9fff}').contains(&c) {
            continue;
        } else if let Some(change) = mapping(c) {
            change
        } else {
            continue;
        };
        if start == 0 {
            scratch.clear();
            scratch.reserve(label.len());
        }
        scratch.push_str(&label[start..i]);
        match change {
            Change::One(v) => scratch.push(v),
            Change::Many(s) => scratch.push_str(s),
        }
        start = i + c.len_utf8();
    }
    if start == 0 {
        return label;
    }
    scratch.push_str(&label[start..]);
    scratch
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_case_folding_matches_every_scalar() {
        let mut rows = include_str!("../tests/data/fold.txt")
            .lines()
            .map(|s| {
                let (left, right) = s.split_once(';').unwrap();
                (u32::from_str_radix(left, 16).unwrap(), right)
            })
            .peekable();
        let mut scratch = String::new();
        let mut num = 0;
        for c in (0..=0x10ffff).filter_map(char::from_u32) {
            let mut buf = [0; 4];
            let text = &*c.encode_utf8(&mut buf);
            let actual = key(text, &mut scratch);
            if let Some((_, values)) = rows.next_if(|(n, _)| *n == c as u32) {
                assert!(
                    actual.chars().map(u32::from).eq(values
                        .split_ascii_whitespace()
                        .map(|v| u32::from_str_radix(v, 16).unwrap())),
                    "{c:?}"
                );
                num += 1;
            } else {
                assert_eq!(actual, text, "{c:?}");
            }
        }
        assert_eq!(num, 1606);
        assert!(rows.next().is_none());
    }

    // Adapted from unicase 2.10.0, src/lib.rs and src/unicode/mod.rs.
    // Copyright (c) 2014–2026 Sean McArthur. See tests/data/unicase-LICENSE.txt.
    #[test]
    fn inherited_full_simple_and_substring_cases() {
        for (label, expected) in [
            ("FoO BAR", "foo bar"),
            ("στιγμας", "στιγμασ"),
            ("ﬂour", "flour"),
            ("Maße", "masse"),
            ("MASSE", "masse"),
            ("ᾲ στο διάολο", "ὰι στο διάολο"),
            ("ﬃ", "ffi"),
            ("ﬄ", "ffl"),
            ("ΐ", "ι\u{308}\u{301}"),
            ("ᾷ", "α\u{342}ι"),
            ("大写İẞΣ", "大写i\u{307}ssσ"),
        ] {
            assert_eq!(key(label, &mut String::new()), expected);
        }
        assert_ne!(
            key("foo", &mut String::new()),
            key("FOOBAR", &mut String::new())
        );
        let mut temporary = String::new();
        assert_eq!(key("汉字abc42", &mut temporary), "汉字abc42");
        assert_eq!(temporary.capacity(), 0);
    }
}
