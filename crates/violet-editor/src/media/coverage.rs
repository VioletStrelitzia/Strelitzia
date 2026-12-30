//! Inline TeX is a color image, so GPUI's monochrome glyph shader does
//! not adjust its edge coverage. Apply the same transfer once, after the
//! antialias samples resolve. No glyph-specific baselines or bitmap shifts.
//!
//! Grayscale transfer adapted from GPUI's shaders.wgsl and Microsoft
//! Terminal's dwrite.hlsl (Microsoft Corporation, MIT license).
use std::sync::LazyLock;

#[cfg(windows)]
static DISPLAY: std::sync::OnceLock<(f32, f32)> = std::sync::OnceLock::new();

#[cfg(windows)]
pub fn set_text_transfer(gamma: f32, contrast: f32) {
    if gamma.is_finite() && contrast.is_finite() {
        let _ = DISPLAY.set((gamma, contrast));
    }
}

struct Transfer {
    coeffs: [f32; 4],
    contrast: f32,
}
impl Transfer {
    fn new(gamma: f32, contrast: f32) -> Self {
        Self {
            coeffs: gpui::get_gamma_correction_ratios(gamma.clamp(1., 2.2)),
            contrast: contrast.max(0.),
        }
    }
    fn platform() -> Self {
        #[cfg(windows)]
        if let Some(&(gamma, contrast)) = DISPLAY.get() {
            return Self::new(gamma, contrast);
        }
        let read = |key: &str, default: f32| {
            std::env::var(key)
                .ok()
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|x| x.is_finite())
                .unwrap_or(default)
        };
        Self::new(
            read("GPUI_FONTS_GAMMA", 1.8),
            read("GPUI_FONTS_GRAYSCALE_ENHANCED_CONTRAST", 1.0),
        )
    }
    fn alpha(&self, [r, g, b, a]: [u8; 4]) -> u8 {
        if a == 0 || a == 255 {
            return a;
        }
        let light = (0.30 * f32::from(r) + 0.59 * f32::from(g) + 0.11 * f32::from(b)) / 255.;
        let strength = self.contrast * (3. - 4. * light).clamp(0., 1.);
        let x = f32::from(a) / 255.;
        let adjusted = x * (strength + 1.) / (x * strength + 1.);
        let [u, v, w, t] = self.coeffs;
        let ratio = (u * light + v) * adjusted + (w * light + t);
        ((adjusted + adjusted * (1. - adjusted) * ratio) * 255.).round() as u8
    }
}

pub(super) fn apply(pixels: &mut image::RgbaImage) {
    static TRANSFER: LazyLock<Option<Transfer>> = LazyLock::new(|| {
        (std::env::var_os("VIOLET_FORMULA_COVERAGE").is_none_or(|v| v != "0"))
            .then(Transfer::platform)
    });
    if let Some(t) = &*TRANSFER {
        for pixel in pixels.pixels_mut() {
            pixel[3] = t.alpha(pixel.0)
        }
    }
}

#[test]
fn coverage_never_moves_solid_or_transparent_pixels() {
    for color in [[250, 249, 245], [21, 20, 19], [64, 120, 250]] {
        let alpha = |t: &Transfer, a| t.alpha([color[0], color[1], color[2], a]);
        for (gamma, contrast) in [(1., 0.), (1.8, 1.), (2.2, 0.5)] {
            let t = Transfer::new(gamma, contrast);
            assert_eq!(alpha(&t, 0), 0);
            assert_eq!(alpha(&t, 255), 255);
            for a in 0..255 {
                assert!(alpha(&t, a) <= alpha(&t, a + 1));
                if gamma == 1.0 {
                    assert_eq!(alpha(&t, a), a)
                }
            }
        }
    }
}
