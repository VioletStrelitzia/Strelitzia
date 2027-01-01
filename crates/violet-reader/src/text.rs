//! Poppler word boxes in extraction order. Normalization is a secondary index;
//! a hit, selection, copied text and annotation always refer back to these boxes.
mod refine;
use anyhow::{Context as _, Result, ensure};
pub use refine::QueryPlan;
use std::{collections::VecDeque, ops::Range, sync::Arc};

pub const MAX_WORDS: usize = 65_535;
pub const MAX_MATCHES: usize = 512;
pub const MAX_PAGES: usize = 2048;

#[derive(Clone, Debug)]
pub struct Word {
    pub label: Box<str>,
    pub coords: [f32; 4],
    /// X and Y are independently normalized. Convert horizontal gaps to
    /// fractions of page height before comparing with a vertical line height.
    pub aspect: f32,
}

/// Poppler can report the unrotated MediaBox dimensions beside already
/// rotated word positions. Correct the denominators, never rotate the
/// coordinates again. The raw shared text cache remains independent of DPI.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct WordPlane(Option<f32>);

impl WordPlane {
    pub fn infer(aspect: f32, raster: [f32; 2]) -> Self {
        let [w, h] = raster;
        if !aspect.is_finite()
            || aspect <= 0.
            || !w.is_finite()
            || !h.is_finite()
            || w < 1.
            || h < 1.
        {
            return Self::default();
        }
        // Either dimension can be rounded up by the rasterizer. If both
        // interpretations fit (near-square pages), keep the supplied units.
        let fits = |a: f32| (w - a * h).abs() <= a.max(1.) + 0.01;
        Self((!fits(aspect) && fits(aspect.recip())).then_some(aspect))
    }
    pub fn map(self, [x, y, r, b]: [f32; 4]) -> [f32; 4] {
        if let Some(a) = self.0 {
            [x * a, y / a, r * a, b / a]
        } else {
            [x, y, r, b]
        }
    }
}

fn decode_label(s: &str) -> Box<str> {
    if !s.contains('&') {
        return s.into();
    }
    // Decode the XML layer exactly once. Preserve literal "&lt;" in "&amp;lt;".
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .into_boxed_str()
}

fn number(tag: &str, key: &str) -> Result<f32> {
    let (_, s) = tag.split_once(key).context("Missing coordinate")?;
    let n: f32 = s.split_once('"').context("Missing end quote")?.0.parse()?;
    ensure!(n.is_finite(), "Invalid coordinate");
    Ok(n)
}
pub fn pages(data: &str) -> Result<Vec<Vec<Word>>> {
    let mut pages = vec![];
    for chunk in data.split("<page ").skip(1) {
        let (content, _) = chunk.split_once("</page>").context("Incomplete page")?;
        let (tag, body) = content.split_once('>').context("Missing page size")?;
        let width = number(tag, "width=\"")?;
        let height = number(tag, "height=\"")?;
        ensure!(width > 0.0 && height > 0.0, "Invalid page bounds");
        let aspect = width / height;
        ensure!(aspect.is_finite() && aspect > 0., "Invalid page aspect");
        let mut words = vec![];
        for row in body.split("<word ").skip(1) {
            let (tag, rest) = row.split_once('>').context("Invalid text layer")?;
            let (s, _) = rest.split_once("</word>").context("Missing word")?;
            let coords = [
                number(tag, "xMin=\"")? / width,
                number(tag, "yMin=\"")? / height,
                number(tag, "xMax=\"")? / width,
                number(tag, "yMax=\"")? / height,
            ];
            if coords.iter().all(|c| c.is_finite())
                && coords[0] < coords[2]
                && coords[1] < coords[3]
            {
                ensure!(words.len() < MAX_WORDS, "Too many words on this page");
                words.push(Word {
                    label: decode_label(s),
                    coords,
                    aspect,
                });
            }
        }
        pages.push(words);
    }
    Ok(pages)
}

fn cjk(ch: char) -> bool {
    matches!(ch, '\u{2e80}'..='\u{30ff}' | '\u{3100}'..='\u{312f}' |
        '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' |
        '\u{ff01}'..='\u{ff60}' | '\u{20000}'..='\u{323af}')
}

/// A line break is also a search barrier. In particular the right column must
/// never complete a phrase started in the left column at the same vertical offset.
fn separator(a: &Word, b: &Word) -> &'static str {
    let [left, top, right, bot] = a.coords;
    let [x, y, _, bottom] = b.coords;
    let height = (bot - top).min(bottom - y);
    let gap = (x - right) * a.aspect;
    if bot.min(bottom) - top.max(y) <= height * 0.5
        || gap > height * 2.0
        || (x - left) * a.aspect < -height * 0.25
    {
        return "\n";
    }
    if a.label.ends_with(char::is_whitespace) || b.label.starts_with(char::is_whitespace) {
        return "";
    }
    if let (Some(end), Some(start)) = (a.label.chars().next_back(), b.label.chars().next())
        && ((cjk(end) && cjk(start) && gap <= 0.62 * height)
            || ((cjk(end) || cjk(start)) && gap <= 0.15 * height)
            || (",.;:?!%)]}".contains(start) && gap <= 0.25 * height))
    {
        return "";
    }
    " "
}

pub fn join(words: &[Word], limit: usize) -> String {
    let mut s = String::new();
    let mut left = limit;
    for (i, w) in words.iter().enumerate() {
        if left == 0 {
            break;
        }
        if i > 0 {
            let gap = separator(&words[i - 1], w);
            left -= gap.len();
            s.push_str(gap);
        }
        for c in w.label.chars().take(left) {
            s.push(c);
            left -= 1;
        }
    }
    s
}

#[derive(Default)]
pub struct SearchText {
    text: String,
    starts: Vec<usize>,
}

impl SearchText {
    /// Index after lowercasing. One original glyph can expand to several UTF-8 bytes.
    pub fn rebuild(&mut self, words: &[Word]) {
        self.text.clear();
        self.starts.clear();
        for (i, w) in words.iter().enumerate() {
            if i > 0 {
                self.text.push_str(separator(&words[i - 1], w))
            }
            self.starts.push(self.text.len());
            self.text
                .extend(w.label.chars().flat_map(char::to_lowercase));
        }
    }

    pub fn matches<'a>(&'a self, folded_query: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let valid = !folded_query.is_empty() && !folded_query.contains(['\r', '\n']);
        self.text
            .match_indices(folded_query)
            .take(if valid { usize::MAX } else { 0 })
            .map(move |(offset, s)| {
                let first = self
                    .starts
                    .partition_point(|&p| p <= offset)
                    .saturating_sub(1);
                let end = self.starts.partition_point(|&p| p < offset + s.len());
                first..end
            })
    }
}

/// Small FIFO with promotion on an actual visit. The document that owns this
/// cache is replaced when its source changes. Only hit pages and visits enter it.
#[derive(Default)]
pub struct TextCache {
    recent: VecDeque<(usize, Arc<[Word]>, usize)>,
    history: Option<Box<refine::History>>,
    epoch: u64,
    bytes: usize,
}
pub const TEXT_BUDGET: usize = 2 << 20;
impl TextCache {
    pub fn get(&mut self, page: usize) -> Option<Arc<[Word]>> {
        let i = self.recent.iter().position(|v| v.0 == page)?;
        let item = self.recent.remove(i)?;
        let words = item.1.clone();
        self.recent.push_back(item);
        Some(words)
    }

    pub fn insert(&mut self, page: usize, words: Arc<[Word]>) {
        let n = size_of_val(&*words) + words.iter().map(|w| w.label.len()).sum::<usize>();
        if n > TEXT_BUDGET - self.history.as_deref().map_or(0, refine::History::bytes) {
            return;
        }
        if let Some(i) = self.recent.iter().position(|v| v.0 == page) {
            self.bytes -= self.recent.remove(i).unwrap().2;
        }
        self.make_space(n);
        if self.recent.len() >= 32 {
            self.bytes -= self.recent.pop_front().unwrap().2;
        }
        self.bytes += n;
        self.recent.push_back((page, words, n));
    }
    fn make_space(&mut self, n: usize) {
        let limit = TEXT_BUDGET - self.history.as_deref().map_or(0, refine::History::bytes);
        while self.bytes + n > limit {
            self.bytes -= self.recent.pop_front().unwrap().2;
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes + self.history.as_deref().map_or(0, refine::History::bytes)
    }
    pub fn clear(&mut self) {
        *self = Self {
            epoch: self.epoch.wrapping_add(1),
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(name: &str, x: f32, y: f32) -> Word {
        Word {
            label: name.into(),
            coords: [x, y, x + 0.05, y + 0.03],
            aspect: 1.,
        }
    }

    #[test]
    fn page_aspect_does_not_create_a_gap_or_erase_one() {
        // 5 pt gap with 10 pt characters, then 9 pt. Both must be stable
        // when only the paper dimensions change. No real document required.
        for (width, height) in [(300, 900), (600, 600), (900, 300)] {
            let raw = format!(
                r#"<page width="{width}" height="{height}">
              <word xMin="20" yMin="20" xMax="30" yMax="30">跨</word>
              <word xMin="35" yMin="20" xMax="45" yMax="30">页</word>
              <word xMin="54" yMin="20" xMax="64" yMax="30">字</word>
              </page>"#
            );
            let words = pages(&raw).unwrap().pop().unwrap();
            assert_eq!(join(&words, 20), "跨页 字");
            let mut index = SearchText::default();
            index.rebuild(&words);
            assert_eq!(index.matches("跨页").next(), Some(0..2));
            assert!(index.matches("页字").next().is_none());
        }
        assert_eq!(&*decode_label("&amp;lt;&quot;"), "&lt;\"");
        assert!(size_of::<Word>() <= size_of::<(String, [f32; 4])>());
    }

    #[test]
    fn same_line_chinese_keeps_original_boxes_and_column_barriers() {
        let w = [
            word("连续", 0.1, 0.5),
            word("函数", 0.1501, 0.5),
            word("，", 0.2, 0.5),
            word("中文", 0.65, 0.5),
            word("示例", 0.1, 0.55),
        ];
        let mut index = SearchText::default();
        index.rebuild(&w);
        assert_eq!(join(&w, 32), "连续函数，\n中文\n示例");
        assert_eq!(index.matches("续函数").next(), Some(0..2));
        assert_eq!(index.matches("函数，").next(), Some(1..3));
        assert!(index.matches("，中文").next().is_none());
        assert!(index.matches("中文示例").next().is_none());
        assert!(index.matches("中文\n示例").next().is_none());
        assert_eq!(join(&w, 3), "连续函");
    }

    #[test]
    fn folded_offsets_do_not_join_english_or_lose_punctuation() {
        let w = [
            word("İ", 0., 0.),
            word("Quick", 0.06, 0.),
            word("fox", 0.12, 0.),
            word("!", 0.17, 0.),
        ];
        let mut index = SearchText::default();
        index.rebuild(&w);
        assert_eq!(join(&w, 32), "İ Quick fox!");
        assert_eq!(index.matches("quick fox!").next(), Some(1..4));
        assert!(index.matches("quickfox").next().is_none());
        index.rebuild(&[]);
        assert!(index.matches("").next().is_none());
    }

    #[test]
    fn repeated_visits_share_storage_and_periodic_eviction_is_bounded() {
        let mut c = TextCache::default();
        let raw: Arc<[Word]> = vec![word("字", 0., 0.)].into();
        for page in 1..=64 {
            c.insert(page, raw.clone());
        }
        assert!(c.get(1).is_none());
        assert!(Arc::ptr_eq(&raw, &c.get(64).unwrap()));
        c.insert(65, vec![word(&"X".repeat(TEXT_BUDGET), 0., 0.)].into());
        assert!(c.get(65).is_none());
        c.clear();
        assert_eq!(c.bytes(), 0);
    }
}

#[test]
fn rotated_word_boxes_follow_the_actual_surface_in_either_box() {
    // A 400 x 600 media box and a 330 x 500 crop, with the same word.
    for (w, h, x, y) in [(400., 600., 260., 120.), (330., 500., 240., 80.)] {
        for (page, point) in [
            ([w, h], [x, h - y]),
            ([h, w], [y, x]),
            ([w, h], [w - x, y]),
            ([h, w], [h - y, w - x]),
        ] {
            let raw = [
                point[0] / w,
                point[1] / h,
                (point[0] + 2.) / w,
                (point[1] + 2.) / h,
            ];
            for scale in [0.87_f32, 1., 1.5, 2.013] {
                let plane = WordPlane::infer(w / h, page.map(|v| (v * scale).ceil()));
                let [left, top, _, _] = plane.map(raw);
                assert!((left * page[0] - point[0]).abs() < 0.001);
                assert!((top * page[1] - point[1]).abs() < 0.001);
            }
        }
    }
    let identity = WordPlane::default();
    for page in [[0., 0.], [f32::NAN, 500.], [401., 600.], [550., 400.]] {
        assert_eq!(WordPlane::infer(400. / 600., page), identity);
    }
    assert_eq!(WordPlane::infer(1., [600., 600.]), identity);
}
