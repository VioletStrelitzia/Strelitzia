//! Reuse breaks only across matching glyphs and a known segmentation
//! context. Selection, spans and hit maps are always rebuilt.
use super::*;
// Restart only at the glyph which actually overflowed, never an earlier
// word boundary chosen retrospectively. The previous wrapping decision
// cannot have inspected the changed tail. Replay two scalars for ICU and
// grapheme context, including the space after an ASCII word, if any.
pub(super) fn resume(
    old: &Projection,
    line: &RowLayout,
    p: &Projection,
    now: &mut WrappedLineLayout,
    width: Pixels,
    indent: Pixels,
) -> Option<(usize, usize, usize, Pixels)> {
    if p.text.len().min(old.text.len()) < 1024
        || line.wrap_width != Some(width)
        || line.indent(1) != indent
        || !matches!(line.text, Shaping::Inline(_))
        || old
            .parts
            .iter()
            .chain(&p.parts)
            .any(|part| part.ink == Ink::Code)
    {
        return None;
    }
    let prefix = old
        .text
        .bytes()
        .zip(p.text.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    if prefix < 512 {
        return None;
    }
    let breaks = &line.wrap_boundaries;
    let glyph = |b: WrapBoundary| &line.runs()[b.run_ix].glyphs[b.glyph_ix];
    let han = |c: char| ('\u{4e00}'..='\u{9fff}').contains(&c);
    let through = breaks.partition_point(|b| glyph(*b).index < prefix);
    for i in (1..through).rev() {
        let at = breaks[i];
        let g = glyph(at);
        let b = g.index;
        if b < 512 {
            break;
        }
        let Some(next) = line.runs()[at.run_ix].glyphs.get(at.glyph_ix + 1) else {
            continue;
        };
        let limit = glyph(breaks[i - 1]).position.x + (width - indent);
        if g.position.x > limit
            || next.position.x <= limit
            || next.index <= b
            || next.index >= prefix
        {
            continue;
        }
        let (left, right) = old.text.split_at_checked(b)?;
        let mut context = left.char_indices().rev();
        let (_, prev) = context.next()?;
        let (from, before) = context.next()?;
        let after = right.chars().next()?;
        if !(han(before) && han(prev) && han(after)
            || before.is_ascii_alphabetic() && prev == ' ' && after.is_ascii_alphabetic())
        {
            continue;
        }
        for (j, a) in line.runs()[..=at.run_ix].iter().enumerate() {
            let z = now.unwrapped_layout.runs.get(j)?;
            let len = if j == at.run_ix {
                at.glyph_ix + 2
            } else {
                if a.glyphs.len() != z.glyphs.len() {
                    return None;
                }
                a.glyphs.len()
            };
            if a.font_id != z.font_id
                || a.glyphs[..len]
                    .iter()
                    .zip(z.glyphs.get(..len)?)
                    .any(|(l, r)| {
                        l.position != r.position
                            || l.id != r.id
                            || l.index != r.index
                            || l.is_emoji != r.is_emoji
                    })
            {
                return None;
            }
        }
        now.wrap_boundaries.extend_from_slice(&breaks[..=i]);
        return Some((at.run_ix, at.glyph_ix, from, g.position.x));
    }
    None
}

pub(super) fn suffix<'a>(
    old: &Projection,
    line: &'a RowLayout,
    p: &Projection,
    now: &WrappedLineLayout,
    indent: Pixels,
) -> Option<(WrapBoundary, &'a [WrapBoundary])> {
    if p.text.len() < 1024
        || old.parts.len() != 1
        || p.parts.len() != 1
        || old.parts[0].ink != p.parts[0].ink
        || line.wrap_width != now.wrap_width
        || line.indent(1) != indent
        || line.width() != now.width()
        || line.unwrapped_layout.width != now.unwrapped_layout.width
        || old.text.len() != p.text.len()
        || !matches!(line.text, Shaping::Inline(_))
    {
        return None;
    }
    let n = old
        .text
        .bytes()
        .rev()
        .zip(p.text.bytes().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if n < 512 {
        return None;
    }
    let changed = p.text.len() - n;
    let (i, &at) = line.wrap_boundaries.iter().enumerate().find(|(_, at)| {
        let b = line.runs()[at.run_ix].glyphs[at.glyph_ix].index;
        if b <= changed + 4 {
            return false;
        }
        let l = &p.text[..b];
        l.ends_with(' ')
            || l.chars()
                .rev()
                .take(2)
                .all(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
    })?;
    if i + 1 >= line.wrap_boundaries.len() {
        return None;
    }
    let a = &line.unwrapped_layout.runs[at.run_ix..];
    let b = now.unwrapped_layout.runs.get(at.run_ix..)?;
    if a.len() != b.len() {
        return None;
    }
    for (j, (a, b)) in a.iter().zip(b).enumerate() {
        let first = if j == 0 { at.glyph_ix } else { 0 };
        if a.font_id != b.font_id
            || a.glyphs.len() != b.glyphs.len()
            || a.glyphs[first..]
                .iter()
                .zip(&b.glyphs[first..])
                .any(|(l, r)| {
                    l.position != r.position
                        || l.id != r.id
                        || l.index != r.index
                        || l.is_emoji != r.is_emoji
                })
        {
            return None;
        }
    }
    Some((at, &line.wrap_boundaries[i + 1..]))
}

#[test]
fn only_stable_shaping_can_shortcut_the_rest_of_a_long_paragraph() {
    use super::tests::row;
    let text = "甲乙丙丁".repeat(260);
    let (original, line) = row(&text, &[], 84.);
    let prev = RowLayout::new(Shaping::Inline(Box::new(line)), px(20.), Box::default());
    for (new, should_reuse) in [
        (text.replacen('乙', "一", 1), true),
        (text.replacen('乙', "一字", 1), false),
    ] {
        let (p, full) = row(&new, &[], 84.);
        let mut calc = WrappedLineLayout {
            unwrapped_layout: full.layout.unwrapped_layout.clone(),
            wrap_width: Some(px(84.)),
            ..Default::default()
        };
        assert_eq!(
            suffix(&original, &prev, &p, &calc, px(0.)).is_some(),
            should_reuse
        );
        wrap(&mut calc, &p, px(84.), px(0.), Some((&original, &prev)));
        assert_eq!(full.layout.wrap_boundaries, calc.wrap_boundaries);
    }
}

#[test]
fn late_edits_resume_after_proven_overflow_and_match_fresh_breaks() {
    use super::tests::row;
    for (prefix, w, eligible) in [
        ("甲乙丙丁".repeat(210), 83.5, true),
        ("red bed ".repeat(180), 74., false),
        ("red bed ".repeat(180), 84., true),
        ("👩🏿‍🚀🇨🇳".repeat(140), 55., false),
        (
            "甲乙丙😀 与 ，。👨‍👧‍👦 电脑科学甲乙丙丁一二三四五六七八".repeat(70),
            71.,
            true,
        ),
    ] {
        let (before, wrapped) = row(&(prefix.clone() + "尾巴"), &[], w);
        let old = RowLayout::new(Shaping::Inline(Box::new(wrapped)), px(20.), Box::default());
        for tail in [
            "再写一段",
            "A\u{301} ✈️",
            "汉语，a-b.",
            "\u{0301}测试 ZWJ 🧑🏽‍🚀",
            "",
        ] {
            let (p, full) = row(&(prefix.clone() + tail), &[], w);
            let empty = || WrappedLineLayout {
                unwrapped_layout: full.layout.unwrapped_layout.clone(),
                wrap_width: Some(px(w)),
                ..Default::default()
            };
            let mut calc = empty();
            let reused = resume(&before, &old, &p, &mut calc, px(w), px(0.)).is_some();
            assert_eq!(reused, eligible, "{tail}, width {w}");
            if eligible {
                assert!(calc.wrap_boundaries.len() * 10 > full.layout.wrap_boundaries.len() * 8);
                let mut mismatch = row(&(prefix.clone() + tail), &[], w).1.layout;
                mismatch.wrap_boundaries.clear();
                let changed = std::sync::Arc::get_mut(&mut mismatch.unwrapped_layout).unwrap();
                changed.runs[0].font_id = gpui::FontId(1);
                assert!(resume(&before, &old, &p, &mut mismatch, px(w), px(0.)).is_none());
            }
            calc = empty();
            wrap(&mut calc, &p, px(w), px(0.), Some((&before, &old)));
            assert_eq!(full.layout.wrap_boundaries, calc.wrap_boundaries);
        }
    }
}
