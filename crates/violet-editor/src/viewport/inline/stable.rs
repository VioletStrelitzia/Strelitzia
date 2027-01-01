//! Only an exact suffix with the same shaping and line-break context may
//! reuse old wrap boundaries. Selection, spans and hit maps are always rebuilt.
use super::*;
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
