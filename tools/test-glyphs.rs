//! Compare real Swash rasterization and the background path using the tuned
//! Linux renderer. The reference renderer never receives a warmup request.
use gpui::{PlatformTextSystem, RenderGlyphParams, font, point, px};
use gpui_renderer_wgpu::CosmicTextSystem;
use std::{borrow::Cow, fs, hint::black_box, thread};

fn renderer() -> CosmicTextSystem {
    let backend = CosmicTextSystem::new_without_system_fonts("Violet Sans SC");
    let fonts = ["VioletSansSC-Regular.otf", "VioletUISC-Regular.otf"]
        .map(|f| Cow::Owned(fs::read(format!("assets/fonts/{f}")).unwrap()));
    backend.add_fonts(fonts.into()).unwrap();
    backend
}

fn pixels(system: &CosmicTextSystem, key: &RenderGlyphParams) -> (i32, i32, i32, i32, Vec<u8>) {
    let r = system.glyph_raster_bounds(key).unwrap();
    let data = if r.size.width.0 == 0 || r.size.height.0 == 0 {
        vec![]
    } else {
        let (size, bytes) = system.rasterize_glyph(key, r).unwrap();
        assert_eq!(size, r.size);
        bytes
    };
    (
        r.origin.x.0,
        r.origin.y.0,
        r.size.width.0,
        r.size.height.0,
        data,
    )
}

fn main() {
    let reference = renderer();
    let active = renderer();
    let mut count = 0;
    let mut all = Vec::new();
    for family in ["Violet Sans SC", "Violet UI SC"] {
        let id = active.font_id(&font(family)).unwrap();
        assert_eq!(reference.font_id(&font(family)).unwrap(), id);
        let mut covered = 0;
        for letter in
            "目的使用高斯滤波减少噪声。参数控制平滑程度：中文测试工作区。P(x,y)σ编辑源码 Aa01"
                .chars()
        {
            let Some(glyph_id) = active.glyph_for_char(id, letter) else {
                continue;
            };
            assert_eq!(reference.glyph_for_char(id, letter), Some(glyph_id));
            covered += 1;
            let mut keys = Vec::new();
            for scale_factor in [1., 1.25, 1.5, 2.] {
                for x in 0..4 {
                    for subpixel_rendering in [false, true] {
                        keys.push(RenderGlyphParams {
                            font_id: id,
                            glyph_id,
                            font_size: px(16.),
                            subpixel_variant: point(x, 0),
                            scale_factor,
                            is_emoji: false,
                            subpixel_rendering,
                            dilation: 0,
                        });
                    }
                }
            }
            active.prepare_glyph_variants(keys.clone());
            for key in keys.iter().rev() {
                assert_eq!(pixels(&reference, key), pixels(&active, key));
                count += 1;
            }
            all.extend(keys);
        }
        assert!(covered > 0);
    }
    println!(
        "Verified {count} images and bounds across two faces, four scales and four horizontal phases"
    );
    // Contention can discard a batch or leave a partially prepared cache.
    // A miss must reproduce the same bytes and origin as an ordinary draw.
    let total = all.len();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            for keys in all.chunks(200) {
                active.prepare_glyph_variants(keys.to_vec());
            }
        });
        for key in all.iter().rev() {
            let expected = pixels(&reference, key);
            let value = pixels(&active, key);
            assert_eq!(expected, value);
            black_box(value);
        }
        worker.join().unwrap();
    });
    println!("Verified {total} foreground images while scheduling oversized batches");
}
