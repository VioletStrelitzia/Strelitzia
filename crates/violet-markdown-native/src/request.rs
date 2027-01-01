//! The pull iterator serves complete, bounded fragments. This consumer API
//! additionally enforces request budgets and chooses the visible region for
//! large snapshots. A caller commits only successful, current tickets.
use super::*;
use violet_markdown::{Consumer, Fallback, LARGE_THRESHOLD, ParseRequest, ParseStats};

struct Stream<'a, C> {
    out: &'a mut C,
    remaining: usize,
    stop: &'a dyn Fn() -> bool,
    stats: ParseStats,
}
impl<C: Consumer> Stream<'_, C> {
    fn send(&mut self, e: Event<'_>, r: Range<usize>) -> Result<(), Fallback> {
        let charge = size_of::<Spanned<'_>>()
            + match &e {
                Event::Start(
                    Tag::Link {
                        dest_url, title, ..
                    }
                    | Tag::Image {
                        dest_url, title, ..
                    },
                ) => dest_url.len() + title.len(),
                Event::Start(Tag::Table(align)) => align.len() * size_of::<Alignment>(),
                Event::InlineMath(v)
                | Event::DisplayMath(v)
                | Event::Code(v)
                | Event::Text(v)
                | Event::Html(v)
                | Event::InlineHtml(v)
                    if matches!(v, Cow::Owned(_)) =>
                {
                    v.len()
                }
                _ => 0,
            };
        self.remaining = self.remaining.checked_sub(charge).ok_or(Fallback::Budget)?;
        if (self.stop)() || !self.out.event(e, r) {
            return Err(Fallback::Cancelled);
        }
        Ok(())
    }
    fn emit(
        &mut self,
        text: &Rope,
        offset: usize,
        defs: Option<Arc<Definitions>>,
    ) -> Result<(), Fallback> {
        for (e, r) in region_events(text, self.stop, defs) {
            self.send(e, offset + r.start..offset + r.end)?
        }
        if (self.stop)() {
            return Err(Fallback::Cancelled);
        }
        self.stats.parsed_bytes += text.len_bytes();
        Ok(())
    }
    fn run(&mut self, request: &ParseRequest<'_>) -> Result<(), Fallback> {
        let text = &request.snapshot.text;
        if (self.stop)() {
            return Err(Fallback::Cancelled);
        }
        let limit = request.scratch_limit;
        let bytes = text.len_bytes();
        // A small input needs no global checkpoint allocation. The bound
        // reserves space for dense delimiter runs and the line vector.
        if bytes <= LARGE_THRESHOLD && bytes.saturating_mul(160).saturating_add(4096) <= limit {
            return self.emit(text, 0, None);
        }
        if limit < violet_markdown::SCRATCH_BUDGET {
            return Err(Fallback::Budget);
        }
        let atlas =
            atlas::Atlas::build(text, usize::MAX, self.stop, |_| {}).ok_or(Fallback::Cancelled)?;
        let view = if bytes <= LARGE_THRESHOLD {
            0..text.len_lines()
        } else {
            request.visible.clone()
        };
        for region in atlas.select(view) {
            let span = text.line_to_byte(region.lines.start)..text.line_to_byte(region.lines.end);
            if !region.source_only {
                let rope = Rope::from(text.byte_slice(span.clone()));
                self.emit(&rope, span.start, Some(atlas.references()))?;
                self.stats.rebuilt_pages += region.lines.len().div_ceil(128);
                continue;
            }
            self.stats.fallback_reason = Fallback::WindowLimit;
            let mut pos = span.start;
            for leaf in text.byte_slice(span).chunks() {
                let end = pos + leaf.len();
                self.send(Event::Text(Cow::Borrowed(leaf)), pos..end)?;
                pos = end
            }
        }
        Ok(())
    }
}

pub fn scan_checked(
    request: &ParseRequest<'_>,
    out: &mut impl Consumer,
) -> Result<ParseStats, ParseStats> {
    let mut s = Stream {
        out,
        remaining: request.derived_limit,
        stop: request.cancel,
        stats: ParseStats::default(),
    };
    match s.run(request) {
        Ok(()) => Ok(s.stats),
        Err(reason) => {
            s.stats.fallback_reason = reason;
            if reason == Fallback::Cancelled {
                s.stats.cancelled_work = s.stats.parsed_bytes
            }
            Err(s.stats)
        }
    }
}
pub fn scan(request: &ParseRequest<'_>, out: &mut impl Consumer) -> bool {
    scan_checked(request, out).is_ok()
}
