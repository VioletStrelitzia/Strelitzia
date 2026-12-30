//! Compiled inside cosmic-text by tools/gpui.py. Reuse the unscaled output
//! of one complete shaping run, before tab expansion or bidi reordering.
use crate::{AttrsList, AttrsOwned, FamilyOwned, FontSystem, ShapeGlyph, Shaping};
use std::ops::Range;

const SLOTS: usize = 256;
const MAX_BYTES: usize = 32;
const MAX_GLYPHS: usize = 12;

/// Only a complete, uniform run can bypass the grapheme-specific font
/// selection. Mixed spans and basic shaping stay on the upstream path.
pub(super) fn try_shape(
    font_system: &mut FontSystem,
    line: &str,
    attrs_list: &AttrsList,
    range: &Range<usize>,
    rtl: bool,
    glyphs: &mut Vec<ShapeGlyph>,
) -> Option<()> {
    let (span, attrs) = attrs_list.spans.get_key_value(&range.start)?;
    if span.end < range.end {
        return None;
    }
    let word = &line[range.clone()];
    let cache = &mut font_system.shape_buffer.word_cache;
    let slot = cache.slot(word, attrs)?;
    if !cache.get(slot, word, attrs, rtl, range.start, glyphs) {
        Shaping::Advanced.run(
            glyphs,
            font_system,
            line,
            attrs_list,
            range.start,
            range.end,
            rtl,
        );
        font_system
            .shape_buffer
            .word_cache
            .insert(slot, word, attrs, rtl, range.start, glyphs);
    }
    Some(())
}

struct Word {
    text: Box<str>,
    attrs: AttrsOwned,
    rtl: bool,
    glyphs: Box<[ShapeGlyph]>,
}

#[derive(Default)]
pub(crate) struct WordCache {
    entries: Vec<Option<Box<Word>>>,
    disabled: Option<bool>,
}

impl WordCache {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    // A collision can only displace a word. Compare the original text and
    // all attributes below, including the selected font, features and color.
    fn slot(&mut self, text: &str, attrs: &AttrsOwned) -> Option<usize> {
        if text.is_empty()
            || text.len() > MAX_BYTES
            || attrs.font_features.features.len() > 16
            || matches!(&attrs.family_owned, FamilyOwned::Name(n) if n.len() > 96)
            || *self.disabled.get_or_insert_with(|| {
                std::env::var_os("VIOLET_WORD_CACHE").is_some_and(|v| v == "0")
            })
        {
            return None;
        }
        let hash = text.bytes().fold(attrs.metadata as u32, |hash, b| {
            (hash ^ u32::from(b)).wrapping_mul(16777619)
        });
        Some((hash ^ (hash >> 16)) as usize % SLOTS)
    }

    fn get(
        &self,
        slot: usize,
        text: &str,
        attrs: &AttrsOwned,
        rtl: bool,
        start: usize,
        glyphs: &mut Vec<ShapeGlyph>,
    ) -> bool {
        let Some(Some(word)) = self.entries.get(slot) else {
            return false;
        };
        if word.rtl != rtl || &*word.text != text || &word.attrs != attrs {
            return false;
        }
        glyphs.clear();
        glyphs.extend_from_slice(&word.glyphs);
        for glyph in glyphs {
            glyph.start += start;
            glyph.end += start;
        }
        true
    }

    fn insert(
        &mut self,
        slot: usize,
        text: &str,
        attrs: &AttrsOwned,
        rtl: bool,
        start: usize,
        glyphs: &[ShapeGlyph],
    ) {
        if glyphs.is_empty()
            || glyphs.len() > MAX_GLYPHS
            || glyphs.iter().any(|g| {
                g.glyph_id == 0 || g.start < start || g.end < g.start || g.end > start + text.len()
            })
        {
            return;
        }
        let mut glyphs: Box<[_]> = glyphs.into();
        for glyph in &mut glyphs {
            glyph.start -= start;
            glyph.end -= start;
        }
        self.entries.resize_with(SLOTS, || None);
        self.entries[slot] = Some(Box::new(Word {
            text: text.into(),
            attrs: attrs.clone(),
            rtl,
            glyphs,
        }));
    }
}
