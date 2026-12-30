//! Compiled in GPUI's window module for the tuned Linux build.
use super::{App, FxHashSet, Priority, RenderGlyphParams, SUBPIXEL_VARIANTS_X, Window, point};
use std::{
    sync::{Arc, LazyLock, Weak},
    time::{Duration, Instant},
};

static ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var_os("VIOLET_GLYPH_OFFSETS").is_none_or(|v| v != "0"));

#[derive(Default)]
pub(super) struct Requests {
    last: Option<Instant>,
    active: Weak<()>,
    recent: FxHashSet<RenderGlyphParams>,
}

impl Requests {
    pub(super) fn reset(&mut self) {
        self.last = None;
        self.recent.clear();
    }
}

impl Window {
    /// Schedule only missing horizontal phases of glyphs in the edited
    /// line. Never send source text or the layout to a worker. All warmup
    /// happens after the foreground has drawn its own glyphs.
    #[doc(hidden)]
    pub fn prepare_glyph_variants(
        &mut self,
        line: &crate::LineLayout,
        text: &str,
        caret: usize,
        cx: &App,
    ) {
        let requests = &self.glyph_cache.requests;
        if !*ENABLED
            || requests.active.strong_count() != 0
            || requests
                .last
                .is_some_and(|last| last.elapsed() < Duration::from_millis(450))
        {
            return;
        }
        let scale_factor = self.scale_factor();
        let font_size = line.font_size;
        if f32::from(font_size) * scale_factor > 44. || caret >= text.len() {
            return;
        }
        self.glyph_cache.requests.last = Some(Instant::now());

        // Cap scanning separately from worker time, including when the line
        // contains hundreds of identical glyphs or has bidirectional runs.
        let mut seen = FxHashSet::default();
        let mut keys = Vec::new();
        let mut remaining = 768;
        'runs: for run in line.runs.iter().take(256) {
            let font_id = run.font_id;
            let mut mode = None;
            for glyph in run.glyphs.iter() {
                if remaining == 0 {
                    break 'runs;
                }
                remaining -= 1;
                if glyph.index < caret
                    || glyph.is_emoji
                    || text.as_bytes().get(glyph.index).is_none_or(u8::is_ascii)
                    || !seen.insert((font_id, glyph.id))
                {
                    continue;
                }

                let subpixel_rendering = *mode
                    .get_or_insert_with(|| self.should_use_subpixel_rendering(font_id, font_size));
                let initial = keys.len();
                for x in 0..SUBPIXEL_VARIANTS_X {
                    let key = RenderGlyphParams {
                        font_id,
                        glyph_id: glyph.id,
                        font_size,
                        subpixel_variant: point(x, 0),
                        scale_factor,
                        is_emoji: false,
                        subpixel_rendering,
                        dilation: 0,
                    };
                    if !self.glyph_cache.entries.contains_key(&key) {
                        keys.push(key);
                    }
                }
                // If none of the phases are in the foreground glyph cache,
                // the text may be clipped. Leave it to on-demand drawing.
                if keys.len() - initial == usize::from(SUBPIXEL_VARIANTS_X) {
                    keys.truncate(initial);
                }
                if keys.len() >= 93 {
                    break 'runs;
                }
            }
        }
        // Some fonts use only a subset of the horizontal phases even
        // after many edits. An absent atlas entry is not proof that more
        // work is useful. Send a new batch only for a material change.
        const MIN_NEW: usize = 6;
        let request = &mut self.glyph_cache.requests;
        if keys
            .iter()
            .filter(|key| !request.recent.contains(*key))
            .take(MIN_NEW)
            .count()
            == MIN_NEW
        {
            request.recent.clear();
            request.recent.extend(keys.iter().cloned());
            let running = Arc::new(());
            request.active = Arc::downgrade(&running);
            let system = cx.text_system().clone();
            cx.background_executor()
                .spawn_with_priority(Priority::Low, async move {
                    let _running = running;
                    system.prepare_glyph_variants(keys);
                })
                .detach();
        }
    }
}
