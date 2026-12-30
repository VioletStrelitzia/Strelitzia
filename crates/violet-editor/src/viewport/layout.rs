//! The geometry shared by painting, hit testing and navigation. All coordinates
//! here are logical pixels relative to a paragraph. Textures live in the frame.
use super::*;
use gpui::WrappedLineLayout;
use inline::Shaping;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ObjectBox {
    pub index: usize,
    pub advance: Pixels,
    pub height: Pixels,
    /// Distance from the top to the text baseline. None centers an image.
    pub rise: Option<Pixels>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LineBox {
    pub top: Pixels,
    pub height: Pixels,
    pub baseline: Pixels,
}

impl LineBox {
    pub fn bottom(self) -> Pixels {
        self.top + self.height
    }

    fn include(&mut self, object: ObjectBox, axis: Pixels) {
        let rise = object.rise.unwrap_or(object.height * 0.5 + axis);
        let above = (rise - self.baseline).max(px(0.));
        let below = (object.height - rise - (self.height - self.baseline)).max(px(0.));
        self.height += above + below;
        self.baseline += above;
    }
}

pub(super) struct RowLayout {
    pub text: Shaping,
    normal: LineBox,
    // Only a wrapped paragraph with overflowing objects needs per-line storage.
    lines: Box<[LineBox]>,
    objects: Box<[ObjectBox]>,
}

impl std::ops::Deref for RowLayout {
    type Target = WrappedLineLayout;

    fn deref(&self) -> &Self::Target {
        &self.text
    }
}

impl RowLayout {
    pub fn new(text: Shaping, minimum: Pixels, objects: Box<[ObjectBox]>) -> Self {
        // Match GPUI's native text baseline including fractional leading.
        let axis = (text.ascent() - text.descent()) * 0.5;
        let normal = LineBox {
            top: px(0.),
            height: minimum,
            baseline: minimum * 0.5 + axis,
        };
        let mut result = Self {
            text,
            normal,
            lines: Box::default(),
            objects,
        };
        let count = result.wrap_boundaries.len() + 1;
        for &object in &result.objects {
            if matches!(result.text, Shaping::Native(_)) {
                // Native painting (including the bidi fallback) requires one
                // centered line height for the whole paragraph.
                let rise = object.rise.unwrap_or(object.height * 0.5 + axis);
                let half = (rise - axis).max(object.height - rise + axis);
                result.normal.height = result.normal.height.max(half * 2.);
                result.normal.baseline = result.normal.height * 0.5 + axis;
            } else if count == 1 {
                result.normal.include(object, axis);
            } else {
                let line = result.line_for_index(object.index);
                let mut metrics = result.line(line);
                let original = metrics.height;
                metrics.include(object, axis);
                if metrics.height > original {
                    if result.lines.is_empty() {
                        result.lines = vec![normal; count].into_boxed_slice();
                    }
                    result.lines[line] = metrics;
                }
            }
        }
        let mut extra = px(0.);
        for (i, line) in result.lines.iter_mut().enumerate() {
            // Avoid accumulating the entire fractional line height thousands
            // of times. Only lines with overflow contribute a correction.
            line.top = normal.height * i + extra;
            extra += line.height - normal.height;
        }
        result
    }

    pub fn fits_images(&self, images: &[PlacedImage]) -> bool {
        self.objects
            .iter()
            .copied()
            .eq(images.iter().map(|i| i.layout))
    }

    pub fn extra_bytes(&self) -> usize {
        self.text.extra_bytes() + size_of_val(&*self.lines) + size_of_val(&*self.objects)
    }

    pub fn indent(&self, line: usize) -> Pixels {
        self.text.indent(line)
    }

    /// Center of the normal text line inside an asymmetrically expanded line.
    pub fn text_center(&self, line: LineBox) -> Pixels {
        line.baseline - (self.ascent() - self.descent()) * 0.5
    }

    pub fn line(&self, i: usize) -> LineBox {
        if self.lines.is_empty() {
            LineBox {
                top: self.normal.height * i,
                ..self.normal
            }
        } else {
            self.lines[i]
        }
    }

    pub fn height(&self) -> Pixels {
        self.lines.last().map_or_else(
            || self.normal.height * (self.wrap_boundaries.len() + 1),
            |line| line.bottom(),
        )
    }

    pub fn line_at(&self, y: Pixels) -> usize {
        if self.lines.is_empty() {
            let i = ((y / self.normal.height) as usize).min(self.wrap_boundaries.len());
            if i < self.wrap_boundaries.len() && y >= self.normal.height * (i + 1) {
                i + 1
            } else if i > 0 && y < self.normal.height * i {
                i - 1
            } else {
                i
            }
        } else {
            self.lines.partition_point(|l| l.top <= y).saturating_sub(1)
        }
    }

    fn boundary(&self, i: usize) -> (usize, Pixels) {
        let Some(at) = self.wrap_boundaries.get(i) else {
            return (self.len(), self.unwrapped_layout.width);
        };
        let g = &self.runs()[at.run_ix].glyphs[at.glyph_ix];
        (g.index, g.position.x)
    }

    fn start(&self, i: usize) -> (usize, Pixels) {
        i.checked_sub(1)
            .map_or((0, px(0.)), |prev| self.boundary(prev))
    }

    pub fn line_width(&self, i: usize) -> Pixels {
        self.boundary(i).1 - self.start(i).1
    }

    pub fn line_for_index(&self, index: usize) -> usize {
        // An insertion point on the wrap belongs to the following line.
        self.wrap_boundaries
            .partition_point(|b| self.runs()[b.run_ix].glyphs[b.glyph_ix].index <= index)
    }

    pub fn coords(&self, index: usize) -> (usize, Pixels) {
        let i = self.line_for_index(index);
        (
            i,
            self.unwrapped_layout.x_for_index(index) - self.start(i).1,
        )
    }

    pub fn hit(&self, i: usize, x: Pixels) -> usize {
        let (from, left) = self.start(i);
        let (to, right) = self.boundary(i);
        let at = x + left;
        if at <= left {
            return from;
        }
        if at >= right {
            return to;
        }
        // The last cluster has no following glyph. Use the paragraph's end
        // as its trailing edge, including for a single formula or CJK glyph.
        let index = self.unwrapped_layout.closest_index_for_x(at);
        if index == self.len()
            && let Some(last) = self.runs().iter().rev().find_map(|run| run.glyphs.last())
            && last.index >= from
            && at < (last.position.x + right) * 0.5
        {
            return last.index;
        }
        index
    }
}
