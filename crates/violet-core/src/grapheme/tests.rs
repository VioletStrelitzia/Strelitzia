use super::*;
use unicode_segmentation::UnicodeSegmentation;

fn check(s: &str, expected: &[usize], inside: bool) {
    let t = Rope::from_str(s);
    let starts: Vec<_> = grapheme_starts(s).collect();
    assert_eq!(starts, expected, "{s:?}");
    let mut at = 0;
    for &end in starts.iter().skip(1).chain(std::iter::once(&s.len())) {
        if s.is_empty() {
            break;
        }
        assert_eq!(grapheme(&t, at, true), end, "forward from {at} in {s:?}");
        assert_eq!(grapheme(&t, end, false), at, "backward from {end} in {s:?}");
        if inside {
            for i in at..end {
                let pos = s.floor_char_boundary(i);
                assert_eq!(boundary(&t, i), pos);
                assert_eq!(grapheme(&t, i, true), end);
                if pos > at {
                    assert_eq!(grapheme(&t, i, false), at);
                }
            }
        }
        at = end;
    }
    assert_eq!(grapheme(&t, 0, false), 0);
    assert_eq!(grapheme(&t, usize::MAX, true), s.len());
    assert_eq!(boundary(&t, usize::MAX), s.len());
}

fn differential(s: &str, inside: bool) {
    let starts: Vec<_> = s.grapheme_indices(true).map(|(i, _)| i).collect();
    check(s, &starts, inside)
}

#[test]
fn unicode_18_official_breaks_match_layout_and_cursor_in_both_directions() {
    let mut cases = 0;
    for line in include_str!("../../tests/data/grapheme.txt").lines() {
        let mut text = String::new();
        let mut expected = Vec::new();
        for token in line.split_whitespace() {
            match token {
                "÷" => expected.push(text.len()),
                "×" => (),
                cp => text.push(char::from_u32(u32::from_str_radix(cp, 16).unwrap()).unwrap()),
            }
        }
        assert_eq!(expected.pop(), Some(text.len()));
        check(&text, &expected, true);
        cases += 1;
    }
    assert_eq!(cases, 853);
}

// Extended-mode cases adapted from unicode-segmentation 1.14.0 tests/test.rs,
// Rust Project Developers. See tests/data/segmentation-LICENSE.txt.
#[test]
fn inherited_prepend_modifier_and_ascii_boundaries() {
    for s in [
        "",
        " \u{600}\u{600} ",
        "\u{600}  ",
        "\u{94d}\u{93c}\u{915}",
        "👨‍👧‍👦",
        "🤸🏾🏾",
        "\u{6dd}\r",
        "\u{6dd}\n",
        "\u{6dd}\0",
        "\u{600}\r",
        "a\u{6dd}\r",
        "\u{600}a",
        "ab\r\ncd\r\n",
        "\r\r\n\n\r",
        "a\u{301}bc",
        "ab\u{200d}cd",
        "xy\u{200d}😀z",
        "ab🏻c",
        "a\u{94d}\u{915}b",
        "ab🇺🇸🇺cd",
        "\u{600}ab\u{903}c",
        "hello, world!\tfoo\u{7f}bar\0",
    ] {
        differential(s, true);
    }
}

#[test]
fn long_sequences_cross_real_rope_leaves() {
    let combining = "\u{301}".repeat(1100);
    for s in [
        format!("{}👩{combining}‍🔬文", "中".repeat(256)),
        format!("a\u{94d}{combining}कb"),
        format!("a{combining}b"),
        "旗🇦🇧🇨🇩🇪文字\r\n각".repeat(128),
        "🇦".repeat(513),
    ] {
        let rope = Rope::from_str(&s);
        assert!(rope.chunks().count() > 1);
        differential(&s, false);
        let mut pos = 0;
        for part in rope.chunks() {
            pos += part.len();
            for byte in pos.saturating_sub(3)..=(pos + 3).min(s.len()) {
                assert_eq!(boundary(&rope, byte), s.floor_char_boundary(byte));
            }
        }
    }
}

#[test]
fn mixed_chunks_match_the_upstream_iterator() {
    let alphabet = [
        'a',
        '中',
        '\r',
        '\n',
        '🪶',
        '°',
        '👩',
        '🔬',
        '\u{200d}',
        '\u{200c}',
        '\u{301}',
        '🏻',
        '\u{e0020}',
        '\u{e007f}',
        '\u{fe0f}',
        '\u{6dd}',
        '\u{1cf6}',
        'क',
        '\u{94d}',
        '\u{903}',
        '🇲',
        '🇴',
        'ᄀ',
        'ᅡ',
        'ᆨ',
        '각',
        '가',
        '\0',
        '𠀀',
        '\u{e0100}',
    ];
    let mut seed = 0x3197_1772u32;
    let s: String = (0..4096)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            alphabet[seed as usize % alphabet.len()]
        })
        .collect();
    differential(&s, true);
}

#[test]
fn word_navigation_preserves_the_editor_policy_across_leaves() {
    let s = format!(
        "甲_乙 {} b\u{301}C—👨‍👩‍👧a{}!?𠀀 \r\n{}",
        "a".repeat(1024),
        "🇨🇳".repeat(319),
        "中文".repeat(503)
    );
    let t = Rope::from_str(&s);
    let mut runs: Vec<(std::ops::Range<usize>, bool)> = vec![];
    for (i, g) in s.grapheme_indices(true) {
        let c = g.chars().next().unwrap();
        let class = c == '_' || c.is_alphanumeric();
        if let Some((span, old)) = runs.last_mut()
            && class == *old
        {
            span.end = i + g.len()
        } else {
            runs.push((i..i + g.len(), class))
        }
    }
    for (range, word) in runs {
        assert_eq!(word_step(&t, range.start, true), range.end);
        assert_eq!(word_step(&t, range.end, false), range.start);
        if word {
            assert_eq!(word_range(&t, range.start), range);
            assert_eq!(word_range(&t, range.end), range);
        }
    }
    assert_eq!(word_step(&t, t.len_bytes(), true), s.len());
    assert_eq!(word_step(&t, 0, false), 0);
    assert_eq!(word_range(&Rope::new(), 0), 0..0);
}
