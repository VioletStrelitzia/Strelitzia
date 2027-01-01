//! Fixed-height virtual table and tree. Only the rows in the window are shaped.
//! Expansion and horizontal position belong to a pane, source offsets to the model.
use super::*;
mod labels;
use std::collections::BTreeSet;
use violet_document::data::{Cell, Entry, Kind, Model, Table, Tree};

const GUTTER: f32 = 54.;

// One interval per outermost collapsed branch. A row inside that branch
// maps to the disclosure line; subsequent rows skip its entire hidden span.
struct Fold {
    head: usize,
    line: usize,
    skipped: usize,
}

#[derive(Default)]
pub(super) struct Layout {
    epoch: u64,
    width: f32,
    step: f32,
    edges: Vec<f32>,
    pinned: usize,
    closed: BTreeSet<usize>,
    folds: Vec<Fold>,
}

impl Layout {
    pub(super) fn layout_bytes(&self) -> usize {
        self.folds.capacity() * size_of::<Fold>()
            + self.closed.len() * size_of::<usize>()
            + self.edges.capacity() * size_of::<f32>()
    }
    fn line(&self, row: usize) -> usize {
        let end = self.folds.partition_point(|f| f.head <= row);
        if let Some(f) = self.folds[..end].last() {
            row.saturating_sub(f.skipped).max(f.line)
        } else {
            row.saturating_sub(self.pinned)
        }
    }
    fn row(&self, line: usize) -> usize {
        let end = self.folds.partition_point(|f| f.line < line);
        line + self.folds[..end].last().map_or(self.pinned, |f| f.skipped)
    }
    fn count(&self, model: &Model) -> usize {
        model.rows() - self.folds.last().map_or(self.pinned, |f| f.skipped)
    }
    fn rebuild(&mut self, tree: &Tree) {
        self.folds.clear();
        let (mut next, mut skipped) = (0, 0);
        for &head in &self.closed {
            if head < next {
                continue;
            }
            let line = head - skipped;
            next = tree.entries[head].next as usize;
            skipped += next - head - 1;
            self.folds.push(Fold {
                head,
                line,
                skipped,
            });
        }
    }
    fn columns(&mut self, grid: &Table, text: &Rope, size: f32) {
        self.pinned = usize::from(grid.header);
        let mut widths = vec![size * 8.; grid.columns()];
        let mut floors = vec![size * 4.4; grid.columns()];
        // Bound sizing work for both very wide and very tall data. A late
        // outlier is clipped, never allowed to move everything as we scroll.
        for row in 0..grid.rows().min(12) {
            for (col, width) in widths.iter_mut().enumerate().take(grid.width(row).min(32)) {
                let r = grid.range(Cell { row, col }).unwrap();
                let units = text
                    .byte_slice(r)
                    .chars()
                    .take(40)
                    .map(|c| if c.is_ascii() { 0.62 } else { 1.05 })
                    .sum::<f32>();
                let natural = (units * size + 28.).min(size * 23.);
                *width = width.max(natural);
                // Preserve short headers and numeric fields when a side
                // panel opens; long prose can use its in-cell excerpt.
                let limit = if grid.header && row == 0 { 10. } else { 6. };
                floors[col] = floors[col].max(natural.min(size * limit));
            }
        }
        let room = self.width - GUTTER - 10.;
        let total = widths.iter().sum::<f32>();
        let minimum = floors.iter().sum::<f32>();
        let fit = room >= minimum;
        let compress = if total > minimum && fit {
            ((total - room) / (total - minimum)).clamp(0., 1.)
        } else {
            0.
        };
        let spare = (room - total).max(0.) / widths.len().max(1) as f32;
        self.edges.clear();
        let mut x = 0.;
        self.edges.push(x);
        for (width, floor) in widths.into_iter().zip(floors) {
            x += width - (width - floor) * compress + spare;
            self.edges.push(x);
        }
        if fit && self.edges.len() > 1 {
            *self.edges.last_mut().unwrap() = room
        }
    }
}

/// The host chooses the active search scope. Resolve only other matches
/// that overlap a cell actually visible in this frame.
type Related<'a> = &'a dyn Fn(&Range<usize>) -> Option<Range<usize>>;
pub struct DataView<'a> {
    pub model: &'a Model,
    pub chinese: bool,
    pub related: Related<'a>,
    pub corner: Option<Cell>,
}

impl Viewport {
    /// A hit on the leading disclosure region toggles only the group, never a value.
    pub fn data_hit(&self, model: &Model, pos: Point<Pixels>) -> Option<(Cell, bool)> {
        let layout = self.data.as_ref()?;
        let local = pos - self.bounds.origin;
        let row = if local.y < px(0.) {
            if layout.pinned == 0 {
                return None;
            }
            0
        } else {
            let line =
                self.top + ((f32::from(local.y) + self.offset) / layout.step).floor() as usize;
            layout.row(line)
        };
        let x = f32::from(local.x) + self.x as f32;
        match model {
            Model::Timeline(_) => None, // timelines have a separate native list
            Model::Grid(grid) => {
                if local.x < px(GUTTER) {
                    return (row < grid.rows()).then_some((Cell { row, col: 0 }, false));
                }
                let col = layout
                    .edges
                    .partition_point(|v| *v <= x - GUTTER)
                    .checked_sub(1)?;
                (col < grid.width(row)).then_some((Cell { row, col }, false))
            }
            Model::Outline(tree) => {
                let n = tree.entries.get(row)?;
                Some((
                    Cell { row, col: 0 },
                    n.children != 0 && x < indent(n, layout.width) + 24.,
                ))
            }
        }
    }

    pub fn toggle_data(&mut self, model: &Model, row: usize) {
        if let Some(layout) = &mut self.data
            && let Model::Outline(tree) = model
            && tree.entries.get(row).is_some_and(|n| n.children != 0)
        {
            if !layout.closed.remove(&row) {
                layout.closed.insert(row);
            }
            layout.rebuild(tree);
            self.follow = true;
        }
    }

    pub fn data_move(
        &mut self,
        model: &Model,
        mut cell: Cell,
        key: &str,
        ctrl: bool,
        shift: bool,
    ) -> Cell {
        let Some(layout) = self.data.as_deref() else {
            return cell;
        };
        let step = if key.starts_with("page") {
            (f32::from(self.bounds.size.height) / layout.step)
                .floor()
                .max(1.) as usize
        } else {
            1
        };
        let count = layout.count(model);
        let line = layout.line(cell.row);
        match key {
            "up" | "pageup" => {
                cell.row = if line < step {
                    0
                } else {
                    layout.row(line - step)
                }
            }
            "down" | "pagedown" if count > 0 => {
                let next = if cell.row < layout.pinned {
                    step - 1
                } else {
                    line + step
                };
                cell.row = layout.row(next.min(count - 1));
            }
            "home" | "end" if ctrl || matches!(model, Model::Outline(_)) => {
                cell.row = if key == "home" || count == 0 {
                    0
                } else {
                    layout.row(count - 1)
                };
            }
            _ => {}
        }
        match model {
            Model::Timeline(_) => {}
            Model::Grid(grid) => {
                let last = grid.width(cell.row).saturating_sub(1);
                cell.col = match key {
                    "home" => 0,
                    "end" => last,
                    "left" => cell.col.saturating_sub(1),
                    "right" => (cell.col + 1).min(last),
                    "tab" if shift && cell.col == 0 && cell.row > 0 => {
                        cell.row -= 1;
                        grid.width(cell.row) - 1
                    }
                    "tab" if shift => cell.col.saturating_sub(1),
                    "tab" if cell.col == last && cell.row + 1 < model.rows() => {
                        cell.row += 1;
                        0
                    }
                    "tab" => (cell.col + 1).min(last),
                    _ => cell.col.min(last),
                };
            }
            Model::Outline(tree) => {
                let entry = &tree.entries[cell.row];
                let closed = layout.closed.contains(&cell.row);
                match key {
                    "left" if !closed && entry.children != 0 => self.toggle_data(model, cell.row),
                    "left" => cell.row = entry.parent().unwrap_or(cell.row),
                    "right" if closed => self.toggle_data(model, cell.row),
                    "right" if entry.children != 0 => cell.row += 1,
                    _ => {}
                }
            }
        }
        cell
    }

    pub fn paint_data(
        &mut self,
        bounds: Bounds<Pixels>,
        page: &Page<'_>,
        view: DataView<'_>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let DataView {
            model,
            chinese,
            corner,
            related,
        } = view;
        let t = page.theme;
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let size = (page.fonts.code * 0.92).clamp(12., 22.);
        let step = (size * 2.12).ceil();
        if width < 40. || height < step + 1. {
            return;
        }
        let x = f32::from(bounds.left());
        let y = f32::from(bounds.top());
        let cursor = page.selections.last().map_or(0, |s| s.range().start);
        let selected = model.locate(cursor);
        let first = self.data.is_none();
        let layout = self.data.get_or_insert_with(Default::default);
        let epoch = page.parsed;
        let changed = first || layout.epoch != epoch;
        if changed {
            layout.epoch = epoch;
            layout.folds.clear();
            layout.closed.clear();
        }
        if layout.width != width
            || layout.step != step
            || height - step != f32::from(self.bounds.size.height)
        {
            self.follow = true;
        }
        if changed || layout.width != width || layout.step != step {
            layout.width = width;
            layout.step = step;
            if let Model::Grid(grid) = model {
                layout.columns(grid, page.text, size);
            }
        }
        self.caret = None;
        self.blocks = Default::default();
        self.shaped = 0;
        self.measured = 0;
        self.bounds = rect(x, y + step, width, height - step);
        self.top_padding = 0.;
        self.max_x =
            f64::from((layout.edges.last().copied().unwrap_or(0.) + GUTTER + 10. - width).max(0.));
        self.x = self.x.min(self.max_x);
        let count = layout.count(model);
        self.heights.reset(count, step, width as i32);
        if first {
            self.top = layout.line(model.locate(self.anchor).row);
            self.offset = 0.;
            self.follow = true;
        }
        if self.follow {
            if let Model::Outline(tree) = model
                && !layout.closed.is_empty()
                && layout.row(layout.line(selected.row)) != selected.row
            {
                let mut p = tree.entries[selected.row].parent();
                while let Some(ix) = p {
                    layout.closed.remove(&ix);
                    p = tree.entries[ix].parent();
                }
                layout.rebuild(tree);
                self.heights.reset(layout.count(model), step, width as i32);
            }
            let row = layout.line(selected.row);
            let dy = (row as f32 - self.top as f32) * step - self.offset;
            if selected.row >= layout.pinned && (dy < 0. || dy + step > height - step - 12.) {
                self.top = row.saturating_sub((height / step * 0.35) as usize);
                self.offset = 0.;
            }
            if let Some(cols) = layout.edges.get(selected.col..=selected.col + 1) {
                let available = (width - GUTTER - 10.).max(0.);
                self.x = f64::from((self.x as f32).max(cols[1] - available).min(cols[0]))
                    .clamp(0., self.max_x);
            }
            self.follow = false;
        }
        // Use the text viewport's drag, wheel and thumb geometry for both components.
        let count = layout.count(model);
        let limit = (count as f32 * step + 10. - (height - step)
            + if self.max_x > 0. { 12. } else { 0. })
        .max(0.);
        let scroll = (self.top as f32 * step + self.offset).clamp(0., limit);
        self.top = (scroll / step).floor() as usize;
        self.offset = scroll - self.top as f32 * step;
        self.anchor = model
            .range(Cell {
                row: layout.row(self.top),
                col: 0,
            })
            .map_or(0, |r| r.start);
        let end = (self.top + (height / step).ceil() as usize + 1).min(count);
        let mut painter = Painter {
            page,
            related,
            x,
            width,
            size,
            step,
            chinese,
            shaped: 0,
            selected,
            corner,
            scroll: self.x as f32,
        };
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            w.paint_quad(fill(bounds, rgb(t.paper)));
            // Paint the pinned header last, covering a partly scrolled row.
            for line in (self.top..end).map(Some).chain([None]) {
                let top = line.map_or(y, |i| y + step + (i - self.top) as f32 * step - self.offset);
                let row = line.map(|i| layout.row(i));
                let area = rect(x, top, width, step);
                if line.is_none() {
                    w.paint_quad(fill(area, rgb(t.raised)));
                }
                match model {
                    Model::Timeline(_) => return,
                    Model::Grid(grid) => painter.grid_row(grid, layout, top, row, w, cx),
                    Model::Outline(tree) => painter.tree_row(tree, layout, top, row, w, cx),
                }
                w.paint_quad(fill(rect(x, top + step - 1., width, 1.), rgb(t.line)));
            }
        });
        self.shaped = painter.shaped;
        self.paint_scrollbars(t, w);
    }
}

fn key_width(width: f32) -> f32 {
    (width * 0.40).min(520.)
}
fn indent(entry: &Entry, width: f32) -> f32 {
    (10. + 18. * f32::from(entry.depth.min(10))).min((key_width(width) - 70.).max(4.))
}

struct Painter<'a> {
    related: Related<'a>,
    page: &'a Page<'a>,
    x: f32,
    width: f32,
    size: f32,
    step: f32,
    chinese: bool,
    shaped: usize,
    selected: Cell,
    corner: Option<Cell>,
    scroll: f32,
}

impl Painter<'_> {
    fn grid_row(
        &mut self,
        table: &Table,
        layout: &Layout,
        top: f32,
        line: Option<usize>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let t = self.page.theme;
        let selected = self.selected;
        let scroll = self.scroll;
        let row = line.or_else(|| table.header.then_some(0));
        let left = self.x + GUTTER;
        let start = layout
            .edges
            .partition_point(|&e| e <= scroll)
            .saturating_sub(1);
        for col in start..table.columns() {
            let x = left + layout.edges[col] - scroll;
            if x >= self.x + self.width {
                break;
            }
            let width = layout.edges[col + 1] - layout.edges[col];
            let active = row == Some(selected.row) && selected.col == col;
            let in_selection = self.corner.is_some_and(|c| {
                row.is_some_and(|r| {
                    (c.row.min(selected.row)..=c.row.max(selected.row)).contains(&r)
                        && (c.col.min(selected.col)..=c.col.max(selected.col)).contains(&col)
                })
            });
            if active || in_selection {
                w.paint_quad(fill(rect(x, top, width, self.step), rgb(t.active)));
            }
            if active {
                w.paint_quad(fill(rect(x, top, 2., self.step), rgb(t.link)));
                if self.page.highlight.is_some() {
                    w.paint_quad(fill(rect(x, top, width, 1.), rgb(t.link)));
                    w.paint_quad(fill(rect(x, top + self.step - 2., width, 1.), rgb(t.link)));
                    w.paint_quad(fill(rect(x + width - 2., top, 1., self.step), rgb(t.link)));
                }
            }
            let area = rect(x + 11., top, width - 19., self.step);
            if self.page.highlight.is_some()
                && let Some(row) = row
                && let Some(field) = table.range(Cell { row, col })
                && self.match_label(area, field, true, line.is_none(), w, cx)
            {
                w.paint_quad(fill(rect(x + width - 1., top, 1., self.step), rgb(t.line)));
                continue;
            }
            let value = if let Some(row) = row {
                if let Some(r) = table.range(Cell { row, col }) {
                    self.short(r, true)
                } else {
                    w.paint_quad(fill(rect(x, top, width, self.step), rgb(t.panel)));
                    String::new()
                }
            } else {
                violet_document::data::column_label(col)
            };
            let color = if active {
                t.link
            } else if line.is_none() {
                t.text
            } else if value.len() < 32 && value.parse::<f64>().is_ok() {
                t.number
            } else if matches!(value.as_str(), "true" | "false") {
                t.type_name
            } else {
                t.prose
            };
            self.label(
                rect(x + 11., top, width - 19., self.step),
                value,
                color,
                line.is_none(),
                w,
                cx,
            );
            w.paint_quad(fill(rect(x + width - 1., top, 1., self.step), rgb(t.line)));
        }
        let active = row == Some(selected.row);
        w.paint_quad(fill(
            rect(self.x, top, GUTTER, self.step),
            rgb(if active { t.active } else { t.panel }),
        ));
        let index = line.map_or_else(|| "#".into(), |n| (n + 1).to_string());
        self.label(
            rect(self.x + 7., top, GUTTER - 9., self.step),
            index,
            if active { t.link } else { t.faint },
            true,
            w,
            cx,
        );
        w.paint_quad(fill(rect(left - 1., top, 1., self.step), rgb(t.line)));
    }

    fn tree_row(
        &mut self,
        tree: &Tree,
        layout: &Layout,
        top: f32,
        line: Option<usize>,
        w: &mut Window,
        cx: &mut App,
    ) {
        let t = self.page.theme;
        let key_width = key_width(self.width);
        let tag = if self.width >= 440. { 88. } else { 0. };
        let value_box = rect(
            self.x + key_width + 10.,
            top,
            self.width - key_width - tag - 16.,
            self.step,
        );
        let tag_box = rect(self.x + self.width - tag + 5., top, tag - 12., self.step);
        let Some(ix) = line else {
            let labels = if self.chinese {
                ["键 / 索引", "值", "类型"]
            } else {
                ["Key / index", "Value", "Type"]
            };
            self.label(
                rect(self.x + 14., top, key_width - 20., self.step),
                labels[0].into(),
                t.muted,
                true,
                w,
                cx,
            );
            self.label(value_box, labels[1].into(), t.muted, true, w, cx);
            self.label(tag_box, labels[2].into(), t.muted, true, w, cx);
            return;
        };
        let n = &tree.entries[ix];
        if ix == self.selected.row {
            w.paint_quad(fill(
                rect(self.x, top, self.width, self.step),
                rgb(t.active),
            ));
            w.paint_quad(fill(rect(self.x, top, 3., self.step), rgb(t.accent)));
        }
        let inset = indent(n, self.width);
        let closed = layout.closed.contains(&ix);
        if n.children > 0 {
            self.label(
                rect(self.x + inset, top, 17., self.step),
                if closed { "▸" } else { "▾" }.into(),
                t.link,
                false,
                w,
                cx,
            );
        }
        let key = if let Some(key) = n.key() {
            let label = self.short(key, false);
            // Remove only the outer quotes of simple keys. Escaped spelling stays visible.
            if label.starts_with('"')
                && label.ends_with('"')
                && label.len() > 2
                && !label.contains('\\')
            {
                label[1..label.len() - 1].to_owned()
            } else {
                label
            }
        } else if n.parent().is_none() && n.ordinal() == 0 && n.next as usize == tree.entries.len()
        {
            "$".into()
        } else {
            format!("[{}]", n.ordinal())
        };
        let area = rect(
            self.x + inset + 20.,
            top,
            key_width - inset - 27.,
            self.step,
        );
        if !n
            .key()
            .is_some_and(|r| self.match_label(area, r, false, false, w, cx))
        {
            self.label(
                area,
                key,
                if n.kind.group() { t.link } else { t.text },
                false,
                w,
                cx,
            );
        }
        let (name, color) = match n.kind {
            Kind::Map => (["对象", "Object"], t.muted),
            Kind::List => (["数组", "Array"], t.muted),
            Kind::String => (["文本", "String"], t.literal),
            Kind::Number => (["数字", "Number"], t.number),
            Kind::Boolean => (["布尔", "Boolean"], t.type_name),
            Kind::Null => (["空值", "Null"], t.faint),
            Kind::Date => (["日期时间", "Date/time"], t.function),
            Kind::Source => (["源码", "Source"], t.muted),
        };
        let value = match n.kind {
            Kind::Map => format!("{{ {} }}", n.children),
            Kind::List => format!("[ {} ]", n.children),
            _ => self.short(n.range(), false),
        };
        if n.kind.group() || !self.match_label(value_box, n.range(), false, false, w, cx) {
            self.label(value_box, value, color, false, w, cx);
        }
        self.label(
            tag_box,
            name[usize::from(!self.chinese)].into(),
            t.faint,
            true,
            w,
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet_document::data::Template;

    #[test]
    fn collapsed_subtrees_keep_their_nested_state_and_source_positions() {
        let text = Rope::from_str(r#"{"a":[{"x":1,"y":2},3],"b":[true,false],"c":null}"#);
        let doc = Document::for_template(
            Template::builtin("json").unwrap(),
            &text,
            None,
            true,
            || false,
        );
        let model = &doc.snapshot().unwrap().model;
        let Model::Outline(tree) = model else {
            panic!()
        };
        let mut l = Layout::default();
        assert_eq!(tree.entries.len(), 10);
        for (row, expected) in [
            (2, vec![0, 1, 2, 5, 6, 7, 8, 9]),
            (6, vec![0, 1, 2, 5, 6, 9]),
            (1, vec![0, 1, 6, 9]),
            (0, vec![0]),
            (0, vec![0, 1, 6, 9]),
            (1, vec![0, 1, 2, 5, 6, 9]),
            (2, vec![0, 1, 2, 3, 4, 5, 6, 9]),
            (6, (0..10).collect()),
        ] {
            if !l.closed.remove(&row) {
                l.closed.insert(row);
            }
            l.rebuild(tree);
            assert!(l.folds.len() <= l.closed.len());
            assert_eq!(l.count(model), expected.len());
            for (line, &index) in expected.iter().enumerate() {
                assert_eq!(l.row(line), index);
                assert_eq!(l.line(index), line);
            }
            for index in 0..tree.entries.len() {
                assert_eq!(l.line(index), expected.partition_point(|&i| i <= index) - 1);
            }
        }
    }
}
