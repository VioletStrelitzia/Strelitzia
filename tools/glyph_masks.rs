//! A single bounded batch of CPU masks. The texture atlas is populated
//! only on real use, by the same path as a synchronous miss.
use super::{CosmicTextSystem, CosmicTextSystemState, FxHashMap, RenderGlyphParams, ScaleContext};
use std::{
    sync::{Arc, LazyLock, OnceLock},
    time::{Duration, Instant},
};
use swash::scale::image::Image;

const GLYPHS: usize = 96;
const MASK_BYTES: usize = 128 * 1024;
const SLICE: Duration = Duration::from_millis(6);

type Images = FxHashMap<RenderGlyphParams, Image>;
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("VIOLET_GLYPH_TRACE").is_some());

#[derive(Default)]
pub(super) struct Masks(OnceLock<Arc<parking_lot::Mutex<Images>>>);

impl Masks {
    pub(super) fn take(&self, key: &RenderGlyphParams) -> Option<Image> {
        // On a race, render normally. Even the first warmup cannot block drawing.
        let result = self.0.get()?.try_lock()?.remove(key);
        if result.is_some() && *TRACE {
            eprintln!("violet-glyph hit");
        }
        result
    }
}

pub(super) fn prepare(system: &CosmicTextSystem, keys: Vec<RenderGlyphParams>) {
    let started = Instant::now();
    // The loaded face table is append-only. The exact rendering key
    // includes face, size, scale, antialiasing and horizontal phase.
    let Some(state) = system.0.try_read_for(Duration::from_millis(1)) else {
        if *TRACE {
            eprintln!("violet-glyph busy");
        }
        return;
    };
    let slot = state.variants.0.get_or_init(Default::default).clone();
    let jobs: Vec<_> = keys
        .into_iter()
        .take(GLYPHS)
        .filter_map(|key| {
            let face = &state.loaded_fonts.get(key.font_id.0)?.font;
            Some((key, Arc::clone(face)))
        })
        .collect();
    drop(state);

    // Never hold the foreground font-system lock during rasterization.
    let mut scratch = ScaleContext::new();
    let mut budget = MASK_BYTES;
    let mut images = Images::default();
    for (key, font) in jobs {
        if started.elapsed() >= SLICE {
            break;
        }
        let Ok(Some(image)) = CosmicTextSystemState::draw_glyph(&mut scratch, &font, &key) else {
            continue;
        };
        if image.data.capacity() > budget {
            break;
        }
        budget -= image.data.capacity();
        images.insert(key, image);
    }
    // The renderer can be busy when the worker finishes. Hand over the
    // batch through a separate slot and drop old masks outside the lock.
    let count = images.len();
    if count > 0 {
        let old = std::mem::replace(&mut *slot.lock(), images);
        drop(old);
    }
    if *TRACE {
        eprintln!(
            "violet-glyph ready={} bytes={} us={}",
            count,
            MASK_BYTES - budget,
            started.elapsed().as_micros()
        );
    }
}
