//! Share immutable TeX coordinates between different device scales and
//! point sizes within one window. Never hold the lock while typesetting.
use super::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
use violet_core::ClockCache;

const POOL: usize = 128 << 10;
type Plans = ClockCache<Arc<str>, Arc<DisplayList>>;

pub struct FormulaLayouts {
    // Display/text style and palette both affect layout or ink. Font size
    // and pixel density affect only the final transform.
    styles: Mutex<[Plans; 4]>,
    bytes: AtomicUsize,
}
impl Default for FormulaLayouts {
    fn default() -> Self {
        Self {
            styles: Mutex::new(std::array::from_fn(|_| Plans::new(POOL, 64))),
            bytes: AtomicUsize::new(0),
        }
    }
}

fn estimate(input: &str, list: &DisplayList) -> usize {
    input.len()
        + size_of::<DisplayList>()
        + list.items.capacity() * size_of::<DisplayItem>()
        + list
            .items
            .iter()
            .map(|item| match item {
                DisplayItem::GlyphPath { font, .. } => font.capacity(),
                DisplayItem::Path { commands, .. } => {
                    commands.capacity() * size_of::<ratex_types::path_command::PathCommand>()
                }
                _ => 0,
            })
            .sum::<usize>()
}

impl FormulaLayouts {
    pub fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Relaxed)
    }
    /// Process-wide glyph and emoji pixel payloads, excluding map headers.
    pub fn glyph_bytes() -> usize {
        raster::cache_bytes()
    }
    fn plan(&self, input: &str, style: FormulaStyle) -> Result<Arc<DisplayList>, String> {
        let index = usize::from(style.display) * 2 + usize::from(style.dark);
        if let Ok(mut all) = self.styles.lock()
            && let Some(plan) = all[index].get(input)
        {
            return Ok(plan.clone());
        }
        let list = Arc::new(style.plan(input)?);
        let bytes = estimate(input, &list);
        // A single dense matrix must not evict all frequently used symbols.
        if bytes <= POOL / 4
            && let Ok(mut all) = self.styles.lock()
        {
            all[index].insert(Arc::from(input), list.clone(), bytes, drop);
            self.bytes
                .store(all.iter().map(ClockCache::bytes).sum(), Ordering::Relaxed);
        }
        Ok(list)
    }
    pub fn rasterize(
        &self,
        input: &str,
        style: FormulaStyle,
        limit: u64,
    ) -> Result<RasterFormula, String> {
        let options = style.options(input)?;
        style.draw(self.plan(input, style)?.as_ref(), &options, limit)
    }
}

#[test]
fn same_tex_plan_across_sizes_preserves_device_alignment_and_respects_the_palette() {
    let cache = FormulaLayouts::default();
    let mut style = FormulaStyle {
        font_size: 19.,
        dark: true,
        display: false,
        inline: None,
    };
    let expr = r"P（x，y）+\sqrt{x^2+y^2}";
    let original = cache.plan(expr, style).unwrap();
    for scale in [1., 2., 1.5, 1.25, 1.] {
        style.font_size = 17. * scale;
        style.inline = Some(InlineMetrics::from_text(13.68 * scale, scale));
        let same = cache.plan(expr, style).unwrap();
        assert!(Arc::ptr_eq(&original, &same));
        let from_cache = cache.rasterize(expr, style, MAX).unwrap();
        let fresh = style.rasterize(expr, MAX).unwrap();
        assert_eq!(fresh.metrics, from_cache.metrics);
        assert_eq!(fresh.raster_baseline, from_cache.raster_baseline);
        assert!(fresh.rgba == from_cache.rgba);
    }
    style.font_size = f32::NAN;
    assert!(cache.rasterize(expr, style, MAX).is_err());
    style.font_size = 19.;
    for index in 0..4 {
        style.display = index >= 2;
        style.dark = index % 2 == 1;
        let tag = cache.plan(expr, style).unwrap();
        assert_eq!(Arc::ptr_eq(&original, &tag), index == 1);
        for i in 1..78 {
            cache.plan(&format!("x_{{{i}}}"), style).unwrap();
        }
    }
    assert!(cache.bytes() > 0 && cache.bytes() <= POOL * 4);
}
#[cfg(test)]
const MAX: u64 = raster::MAX_PIXELS;
