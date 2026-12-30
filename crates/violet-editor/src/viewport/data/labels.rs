//! Bounded text shaping for cells and tree properties. Source offsets
//! are translated before shaping, then clipped at visible glyph boundaries.
use super::*;
use gpui::TextRun;
impl Painter<'_> {
    pub(super) fn short(&self, range: Range<usize>, csv: bool) -> String {
        let mut raw = self
            .page
            .text
            .byte_slice(range.clone())
            .chars()
            .take(196)
            .collect::<String>();
        let clipped = raw.len() < range.len();
        if csv && raw.starts_with('"') {
            raw.remove(0);
            if !clipped {
                raw.pop();
            }
            raw = raw.replace("\"\"", "\"");
        }
        if raw.contains(['\r', '\n', '\t']) {
            raw = raw
                .replace("\r\n", "↵")
                .replace(['\n', '\r'], "↵")
                .replace('\t', "⇥");
        }
        if clipped {
            raw.push('…');
        }
        raw
    }

    fn fit(
        &mut self,
        value: String,
        mut focus: Range<usize>,
        width: Pixels,
        small: bool,
        color: u32,
        w: &Window,
    ) -> (gpui::ShapedLine, Range<usize>) {
        let font = if small {
            &self.page.fonts.sans
        } else {
            &self.page.fonts.mono
        };
        let size = px(if small { self.size * 0.88 } else { self.size });
        let shape = |value: String| {
            let run = TextRun {
                len: value.len(),
                font: font.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            w.text_system().shape_line(value.into(), size, &[run], None)
        };
        let full = shape(value);
        self.shaped += 1;
        if full.width <= width || width < size * 2. {
            return (full, focus);
        }
        // Clip on shaped glyph boundaries. Keep the match on screen and
        // indicate omitted content instead of showing half a character.
        let mut start = 0;
        let mut room = width;
        if !focus.is_empty() && full.x_for_index(focus.end) > width - size {
            let a = full.x_for_index(focus.start);
            let b = full.x_for_index(focus.end);
            let off = (b - width + size * 3.).min(a).max(px(0.));
            start = full
                .index_for_x(off)
                .unwrap_or(focus.start)
                .min(focus.start);
            if start > 0 {
                room -= size
            }
        }
        let anchor = full.x_for_index(start);
        let end = if full.width - anchor <= room {
            full.len
        } else {
            full.index_for_x(anchor + room - size).unwrap_or(full.len)
        };
        if end <= start || !focus.is_empty() && focus.start >= end {
            return (full, focus);
        }
        let Some(slice) = full.text.get(start..end) else {
            return (full, focus);
        };
        let prefix = if start > 0 { "…" } else { "" };
        let suffix = if end < full.len { "…" } else { "" };
        focus = prefix.len() + focus.start - start..prefix.len() + focus.end.min(end) - start;
        self.shaped += 1;
        (shape(format!("{prefix}{slice}{suffix}")), focus)
    }

    pub(super) fn label(
        &mut self,
        area: Bounds<Pixels>,
        value: String,
        color: u32,
        small: bool,
        w: &mut Window,
        cx: &mut App,
    ) {
        if value.is_empty() || area.size.width <= px(2.) {
            return;
        }
        let (layout, _) = self.fit(value, 0..0, area.size.width, small, color, w);
        w.with_content_mask(Some(ContentMask { bounds: area }), |w| {
            let _ = layout.paint(area.origin, area.size.height, TextAlign::Left, None, w, cx);
        });
    }

    pub(super) fn match_label(
        &mut self,
        area: Bounds<Pixels>,
        range: Range<usize>,
        csv: bool,
        small: bool,
        w: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(hit) = self.page.highlight.as_ref() else {
            return false;
        };
        if area.size.width <= px(2.) {
            return false;
        }
        let current = range.end > hit.start && range.start < hit.end;
        let other;
        let hit = if current {
            hit
        } else {
            let Some(next) = (self.related)(&range) else {
                return false;
            };
            other = next;
            &other
        };
        let Some(excerpt) = violet_document::data::matched_text(self.page.text, range, hit, csv)
        else {
            return false;
        };
        let t = self.page.theme;
        let (layout, focus) = self.fit(
            excerpt.text,
            excerpt.highlight,
            area.size.width,
            small,
            t.text,
            w,
        );
        let a = layout.x_for_index(focus.start);
        let b = layout.x_for_index(focus.end);
        let offset = (b - area.size.width + px(5.)).min(a - px(12.)).max(px(0.));
        let origin = point(area.origin.x - offset, area.origin.y);
        w.with_content_mask(Some(ContentMask { bounds: area }), |w| {
            w.paint_quad(fill(
                rect(
                    f32::from(origin.x + a) - 1.,
                    f32::from(origin.y) + 4.,
                    f32::from(b - a) + 2.,
                    self.step - 8.,
                ),
                rgb(if current { t.match_current } else { t.match_bg }),
            ));
            let _ = layout.paint(origin, area.size.height, TextAlign::Left, None, w, cx);
        });
        true
    }
}
