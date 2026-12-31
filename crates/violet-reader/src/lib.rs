//! Window-independent reading model. This crate never starts a tool or owns a GPU handle.
#![forbid(unsafe_code)]
pub mod pixels;
pub mod provider;
pub mod text;
pub mod viewport;

use serde::{Deserialize, Serialize};
use std::ops::Range;

pub const MAX_BOXES: usize = 4096;
pub const COMMENT_LIMIT: usize = 16 << 10;
pub const MAX_NOTES: usize = 4096;
pub const NOTE_BYTES: u64 = 4 << 20;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Anchor {
    Text(Range<usize>),
    Image { at: usize, rect: [f32; 4] },
    Pdf(Vec<[f32; 4]>),
    Page,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: u64,
    pub unit: usize,
    pub anchor: Anchor,
    pub quote: String,
    pub comment: String,
    pub color: u8,
}

impl Note {
    pub fn valid(&self) -> bool {
        let normalized =
            |b: &[f32; 4]| b.iter().all(|c| (0.0..=1.0).contains(c)) && b[0] < b[2] && b[1] < b[3];
        self.unit < 1_000_000
            && self.id != 0
            && self.color < 4
            && self.quote.len() <= 2048
            && self.comment.len() <= COMMENT_LIMIT
            && match &self.anchor {
                Anchor::Page => true,
                Anchor::Image { at, rect } => *at <= 16 << 20 && normalized(rect),
                Anchor::Text(r) => !r.is_empty() && r.end <= 16 << 20,
                Anchor::Pdf(boxes) => {
                    (1..=MAX_BOXES).contains(&boxes.len()) && boxes.iter().all(normalized)
                }
            }
    }

    pub fn start(&self) -> usize {
        match &self.anchor {
            Anchor::Image { at, .. } => *at,
            Anchor::Text(r) => r.start,
            Anchor::Pdf(boxes) => boxes.first().map_or(0, |b| (b[1] * 100_000.0) as usize),
            Anchor::Page => 0,
        }
    }

    pub fn order(&self) -> (usize, usize, u64) {
        (self.unit, self.start(), self.id)
    }

    pub fn tint(&self) -> u32 {
        [0xe6b633, 0x53bc93, 0x719fe8, 0xe97e95][self.color as usize % 4]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Page,
    Chapter,
}

/// An optional fallback when a note is shared without the local annotation file.
/// Coordinates are quantized *only in the link*, never in a saved annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locator {
    Text(u32, u32),
    Rect([u16; 4]),
}
impl Locator {
    pub fn for_anchor(anchor: &Anchor) -> Option<Self> {
        match anchor {
            Anchor::Text(range) => Some(Self::Text(
                range.start.try_into().ok()?,
                range.end.try_into().ok()?,
            )),
            Anchor::Image { at, .. } => {
                Some(Self::Text((*at).try_into().ok()?, (*at).try_into().ok()?))
            }
            Anchor::Pdf(boxes) => {
                let rect = boxes
                    .first()?
                    .map(|x| (x.clamp(0., 1.) * 65535.).round() as u16);
                (rect[0] < rect[2] && rect[1] < rect[3]).then_some(Self::Rect(rect))
            }
            Anchor::Page => None,
        }
    }
    pub fn region(self) -> Option<[f32; 4]> {
        match self {
            Self::Rect(rect) => Some(rect.map(|v| f32::from(v) / 65535.)),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Passage {
    /// One based in a portable link. The file's local sidecar uses zero based units.
    pub number: usize,
    pub unit: Unit,
    pub mark: Option<u64>,
    pub source: Option<u64>,
    pub locator: Option<Locator>,
}

impl Passage {
    pub fn parse(fragment: &str) -> Option<Self> {
        let mut fields = fragment.split('&');
        let (key, raw) = fields.next()?.split_once('=')?;
        let unit = match key {
            "page" => Unit::Page,
            "chapter" => Unit::Chapter,
            _ => return None,
        };
        let number = raw.parse::<usize>().ok()?;
        if !(1..=1_000_000).contains(&number) {
            return None;
        }
        let (mut mark, mut source, mut locator) = (None, None, None);
        for item in fields {
            let (key, raw) = item.split_once('=')?;
            if raw.len() != 16 || !raw.bytes().all(|n| n.is_ascii_hexdigit()) {
                return None;
            }
            let key_value = u64::from_str_radix(raw, 16).ok()?;
            match key {
                "mark" if mark.is_none() && key_value != 0 => mark = Some(key_value),
                "src" if source.is_none() => source = Some(key_value),
                "at" if locator.is_none() => {
                    let (a, b) = ((key_value >> 32) as u32, key_value as u32);
                    if a > b || b > 16 << 20 {
                        return None;
                    }
                    locator = Some(Locator::Text(a, b));
                }
                "box" if locator.is_none() && unit == Unit::Page => {
                    let rect = [48, 32, 16, 0].map(|shift| (key_value >> shift) as u16);
                    if rect[0] >= rect[2] || rect[1] >= rect[3] {
                        return None;
                    }
                    locator = Some(Locator::Rect(rect));
                }
                _ => return None,
            }
        }
        Some(Self {
            number,
            unit,
            mark,
            source,
            locator,
        })
    }

    pub fn fragment(self) -> String {
        use std::fmt::Write;
        let mut name = format!(
            "{}={}",
            if self.unit == Unit::Page {
                "page"
            } else {
                "chapter"
            },
            self.number
        );
        if let Some(id) = self.mark {
            let _ = write!(name, "&mark={id:016x}");
        }
        if let Some(at) = self.locator {
            match at {
                Locator::Text(a, b) => {
                    let _ = write!(name, "&at={a:08x}{b:08x}");
                }
                Locator::Rect(boxes) => {
                    name.push_str("&box=");
                    for v in boxes {
                        let _ = write!(name, "{v:04x}");
                    }
                }
            }
        }
        if let Some(s) = self.source {
            let _ = write!(name, "&src={s:016x}");
        }
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passage_is_strict_and_stable() {
        let target = Passage {
            number: 42,
            unit: Unit::Page,
            mark: Some(14),
            source: Some(u64::MAX),
            locator: Some(Locator::Rect([45, 67, 55555, 65535])),
        };
        assert_eq!(Passage::parse(&target.fragment()), Some(target));
        for bad in [
            "page=0",
            "chapter=1000001",
            "page=2&mark=0",
            "page=3&mark=0000000000000000",
            "page=3&src=0000000000000001&src=0000000000000001",
            "heading",
            "page=33&at=ffffffff00001234",
            "chapter=3&box=0000000000010001",
        ] {
            assert!(Passage::parse(bad).is_none());
        }
    }
}
