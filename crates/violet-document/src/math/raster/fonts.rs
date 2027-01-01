//! Follow the KaTeX character map, then try the appropriate system faces.
//! Fallback order and font generation semantics follow ratex-render 0.1.16,
//! Copyright (c) erweixin, MIT (tools/windows/extra-licenses.txt).
use super::*;
use ab_glyph::{Font, FontRef, FontVec, GlyphId, OutlineCurve};
use ratex_font_loader::{OutlineSourceId, ParsedFontSet, SystemFontResolver, outline_cache};
use std::{cell::OnceCell, sync::Arc};

pub(super) trait Face: Font {
    fn curves(
        &self,
        id: FontId,
        source: OutlineSourceId,
        glyph: GlyphId,
    ) -> Option<Arc<[OutlineCurve]>>;
}
impl Face for FontVec {
    fn curves(
        &self,
        id: FontId,
        source: OutlineSourceId,
        glyph: GlyphId,
    ) -> Option<Arc<[OutlineCurve]>> {
        outline_cache::get_or_compute_outline_fontvec(id, self, source, glyph)
    }
}
impl Face for FontRef<'_> {
    fn curves(
        &self,
        id: FontId,
        source: OutlineSourceId,
        glyph: GlyphId,
    ) -> Option<Arc<[OutlineCurve]>> {
        outline_cache::get_or_compute_outline_with_source_id(id, self, source, glyph)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pen<'a> {
    pub x: f32,
    pub y: f32,
    pub em: f32,
    pub color: &'a Color,
}

struct Raw<'a> {
    id: FontId,
    source: OutlineSourceId,
    bytes: &'a [u8],
    font: OnceCell<Result<FontRef<'a>, ab_glyph::InvalidFont>>,
}
impl Raw<'_> {
    fn parse(&self) -> Result<Resolved<'_>, String> {
        let face = self
            .font
            .get_or_init(|| {
                FontRef::try_from_slice_and_index(
                    self.bytes,
                    ratex_font_loader::font_face_index(self.id),
                )
            })
            .as_ref()
            .map_err(|e| format!("Failed to parse font {}: {e:?}", self.id.as_str()))?;
        Ok(Resolved {
            face,
            source: self.source,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Resolved<'a> {
    pub face: &'a dyn Face,
    pub source: OutlineSourceId,
}

pub(super) struct Faces<'a> {
    loaded: &'a ParsedFontSet,
    raw: Vec<Raw<'a>>,
    system: SystemFontResolver,
}
impl<'a> Faces<'a> {
    pub fn new(loaded: &'a ParsedFontSet) -> Self {
        let raw = loaded
            .iter_raw_with_source()
            .map(|(&id, bytes, source)| Raw {
                id,
                bytes,
                source,
                font: OnceCell::new(),
            })
            .collect();
        Self {
            loaded,
            raw,
            system: SystemFontResolver::new(),
        }
    }
    // Most formulas need just one or two embedded faces. Borrow them
    // directly rather than making two additional hash tables per formula.
    fn find(&self, id: FontId, system: bool) -> Result<Option<Resolved<'_>>, String> {
        if let Some((_, face, source)) =
            self.loaded.iter_with_source().find(|(key, ..)| **key == id)
        {
            return Ok(Some(Resolved { face, source }));
        }
        if let Some(raw) = self.raw.iter().find(|r| r.id == id) {
            return raw.parse().map(Some);
        }
        if system && let Some(font) = self.system.get(id)? {
            return Ok(Some(Resolved {
                face: font.font(),
                source: font.source_id(),
            }));
        }
        Ok(None)
    }
    fn fallback(
        &self,
        canvas: &mut Pixmap,
        pen: Pen<'_>,
        ch: char,
        ids: &[FontId],
    ) -> Result<(), String> {
        for &id in ids {
            if id == FontId::EmojiFallback {
                if !ratex_unicode_font::is_emoji_candidate(ch) {
                    continue;
                }
                if emoji::draw(canvas, pen, ch) {
                    break;
                }
            }
            if let Some(face) = self.find(id, id != FontId::MainRegular)? {
                let glyph = face.face.glyph_id(ch);
                if glyph.0 != 0 && mask::draw(canvas, pen, id, face, glyph) {
                    break;
                }
            }
        }
        Ok(())
    }

    pub fn draw(
        &self,
        canvas: &mut Pixmap,
        pen: Pen<'_>,
        id: FontId,
        code: u32,
    ) -> Result<(), String> {
        use FontId::{CjkFallback, CjkRegular, EmojiFallback, MainRegular};
        let face = match self.find(id, false)? {
            Some(v) => v,
            None => match self.find(MainRegular, false)? {
                Some(v) => v,
                None => return Ok(()),
            },
        };
        let ch = ratex_font::katex_ttf_glyph_char(id, code);
        let glyph = face.face.glyph_id(ch);
        let fallbacks = [MainRegular, CjkRegular, EmojiFallback, CjkFallback];
        if glyph.0 == 0 {
            return self.fallback(canvas, pen, ch, &fallbacks);
        }
        if id == EmojiFallback && emoji::draw(canvas, pen, ch) {
            return Ok(());
        }
        if mask::draw(canvas, pen, id, face, glyph) {
            return Ok(());
        }
        let remaining: &[FontId] = match id {
            EmojiFallback => return Ok(()),
            CjkRegular => &fallbacks[2..],
            CjkFallback => &fallbacks[2..3],
            MainRegular => &fallbacks[1..],
            _ => &fallbacks,
        };
        self.fallback(canvas, pen, ch, remaining)
    }
}

#[test]
fn malformed_optional_face_is_rejected_only_when_used() {
    let set = ratex_font_loader::FontSet::from(std::collections::HashMap::from([(
        FontId::CjkRegular,
        vec![1, 2, 3],
    )]));
    let (_, bytes, source) = set.iter_with_source().next().unwrap();
    let raw = Raw {
        id: FontId::CjkRegular,
        bytes,
        source,
        font: OnceCell::new(),
    };
    assert!(raw.font.get().is_none());
    assert!(raw.parse().is_err());
    assert!(raw.font.get().is_some());
}
