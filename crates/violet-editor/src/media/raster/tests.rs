use super::*;
use image::{ImageBuffer, ImageFormat, Luma, LumaA, Rgb, Rgba};
use std::sync::Arc;

fn encode(img: &DynamicImage, kind: ImageFormat) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    img.write_to(&mut file, kind).unwrap();
    file.into_inner()
}

fn assert_preview(data: &[u8]) {
    let original = image::load_from_memory(data).unwrap();
    let original = if original.width().max(original.height()) > 2048 {
        original.thumbnail(2048, 2048)
    } else {
        original
    };
    let expected = original.to_rgba8();
    let actual = decode(Path::new("unused"), Some(data)).unwrap();
    assert_eq!((actual.w as u32, actual.h as u32), expected.dimensions());
    if let Some(bytes) = Bitmap::gray_samples(&actual.image) {
        assert_eq!(bytes.len(), expected.len() / 4);
        for (&sample, pixel) in bytes.iter().zip(expected.pixels()) {
            assert_eq!(pixel.0, [sample, sample, sample, 255]);
        }
    } else {
        let bytes = actual.image.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), expected.len());
        for (sample, pixel) in bytes.as_chunks::<4>().0.iter().zip(expected.pixels()) {
            let [r, g, b, a] = pixel.0;
            assert_eq!(*sample, [b, g, r, a]);
        }
    }
    assert_eq!(
        actual.raster_bytes(),
        if Bitmap::gray_images() && original.color() == ColorType::L8 {
            expected.len() / 4
        } else {
            expected.len()
        }
    );
}

#[test]
fn gray_and_color_previews_match_the_full_decoder() {
    for (w, h) in [(1, 1), (3, 11), (65, 17), (191, 19), (2051, 2)] {
        let value = |x: u32, y: u32| (x * 31 + y * 19) as u8;
        let gray = ImageBuffer::from_fn(w, h, |x, y| Luma([value(x, y)]));
        let la = ImageBuffer::from_fn(w, h, |x, y| LumaA([value(x, y), value(y, x)]));
        let rgb = ImageBuffer::from_fn(w, h, |x, y| Rgb([value(x, y), value(y, x), !value(x, y)]));
        let rgba = ImageBuffer::from_fn(w, h, |x, y| Rgba([value(x, y), 123, 94, value(y, x)]));
        let deep = ImageBuffer::from_fn(w, h, |x, y| Luma([u16::from(value(x, y)) * 251]));
        for frame in [
            &DynamicImage::ImageLuma8(gray),
            &DynamicImage::ImageLumaA8(la),
            &DynamicImage::ImageRgb8(rgb),
            &DynamicImage::ImageRgba8(rgba),
            &DynamicImage::ImageLuma16(deep),
        ] {
            assert_preview(&encode(frame, ImageFormat::Png));
            if matches!(frame.color(), ColorType::L8 | ColorType::Rgb8) {
                assert_preview(&encode(frame, ImageFormat::Jpeg));
            }
            if frame.color() == ColorType::Rgba8 {
                for kind in [ImageFormat::WebP, ImageFormat::Gif] {
                    assert_preview(&encode(frame, kind));
                }
            }
        }
    }
}

#[test]
fn gray_widening_keeps_the_unread_suffix_intact() {
    fn check<const N: usize>(f: impl Fn([u8; N]) -> [u8; 4] + Copy) {
        for pixels in (0..=513).chain([1023, 1024, 4095, 4096, 4097, 65537]) {
            let mut vec = vec![0; 4 * pixels];
            let start = (4 - N) * pixels;
            for (i, sample) in vec[start..].iter_mut().enumerate() {
                *sample = (i * 137) as u8;
            }
            let expected = vec[start..]
                .as_chunks::<N>()
                .0
                .iter()
                .copied()
                .map(f)
                .collect::<Vec<_>>();
            widen(&mut vec, f);
            assert_eq!(vec, expected.as_flattened());
        }
    }
    check(|[x]| [x, x, x, 255]);
    check(|[x, a]| [x, x, x, a]);
    check(|[r, g, b]| [b, g, r, 255]);
}

#[test]
fn gray_preview_rejects_large_headers_before_allocating_the_body() {
    // PGM dimensions are valid, with no body. Reject on declared size, not EOF.
    let denied = decode(Path::new("unused"), Some(b"P5\n4096 4096\n255\n"))
        .err()
        .unwrap();
    assert!(
        denied.to_string().contains("preview dimensions"),
        "{denied}"
    );
    assert!(decode(Path::new("unused"), Some(b"P5\n64 99\n255\nno")).is_err());
}

/// Classic little-endian TIFF containing a single, self-contained gray JPEG strip.
fn gray_strip(width: u32, height: u32, jpeg: &[u8]) -> Vec<u8> {
    let mut file = b"II*\0\x08\0\0\0".to_vec();
    let offset = 8 + 2 + 9 * 12 + 4;
    let tags = [
        (256u16, 4u16, width),
        (257, 4, height),
        (258, 3, 8),
        (259, 3, 7),
        (262, 3, 1),
        (273, 4, offset),
        (277, 3, 1),
        (278, 4, height),
        (279, 4, jpeg.len() as u32),
    ];
    file.extend_from_slice(&(tags.len() as u16).to_le_bytes());
    for (id, ty, value) in tags {
        file.extend_from_slice(&id.to_le_bytes());
        file.extend_from_slice(&ty.to_le_bytes());
        file.extend_from_slice(&1u32.to_le_bytes());
        file.extend_from_slice(&value.to_le_bytes());
    }
    file.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(file.len() as u32, offset);
    file.extend_from_slice(jpeg);
    file
}

#[test]
fn gray_jpeg_in_a_tiff_strip_and_rgb_jpeg_in_svg_keep_their_pixels() {
    let gray = DynamicImage::ImageLuma8(ImageBuffer::from_fn(33, 19, |x, y| {
        Luma([(x * 7 + y * 17) as u8])
    }));
    let jpeg = encode(&gray, ImageFormat::Jpeg);
    let tiff = gray_strip(33, 19, &jpeg);
    let expected = image::load_from_memory(&jpeg).unwrap().into_luma8();
    assert_eq!(
        image::load_from_memory(&tiff).unwrap().into_luma8(),
        expected
    );
    assert_preview(&tiff);

    // Resolve one generated, in-memory image. Production SVG never resolves external URLs.
    use resvg::{tiny_skia, usvg};
    let color = DynamicImage::ImageRgb8(ImageBuffer::from_fn(33, 19, |x, y| {
        Rgb([x as u8, (x * y) as u8, (y * 7) as u8])
    }));
    let jpeg = Arc::new(encode(&color, ImageFormat::Jpeg));
    let expected = image::load_from_memory(&jpeg).unwrap().into_rgba8();
    let mut options = super::super::svg_options();
    options.image_href_resolver.resolve_string = Box::new(move |name, _| {
        (name == "synthetic").then(|| usvg::ImageKind::JPEG(Arc::clone(&jpeg)))
    });
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="33" height="19"><image width="33" height="19" href="synthetic" image-rendering="pixelated"/></svg>"#;
    let tree = usvg::Tree::from_str(svg, &options).unwrap();
    let mut pix = tiny_skia::Pixmap::new(33, 19).unwrap();
    resvg::render(&tree, Default::default(), &mut pix.as_mut());
    let errors = pix
        .data()
        .iter()
        .zip(expected.as_raw())
        .filter(|(x, y)| x != y)
        .count();
    assert_eq!(
        errors, 0,
        "JPEG from SVG disagrees with the ordinary JPEG reader"
    );
}

#[test]
fn gray_jpeg_headers_preserve_exif_orientation_and_chunked_metadata() {
    let picture =
        DynamicImage::ImageLuma8(ImageBuffer::from_fn(15, 13, |x, y| Luma([(x * y) as u8])));
    let jpeg = encode(&picture, ImageFormat::Jpeg);
    // TIFF directory with one SHORT, tag 0x0112 (orientation 6).
    let exif = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
    let mut marked = jpeg[..2].to_vec();
    for (app, prefix, payload) in [
        (0xe1, b"Exif\0\0".as_slice(), exif.as_slice()),
        (0xe1, b"http://ns.adobe.com/xap/1.0/\0", b"<synthetic/>"),
        (0xe2, b"ICC_PROFILE\0\x02\x02", b"part-two"),
        (0xe2, b"ICC_PROFILE\0\x01\x02", b"part-one"),
        (0xed, b"Photoshop 3.0\0", b"caption"),
    ] {
        marked.extend_from_slice(&[0xff, app]);
        marked.extend_from_slice(&((prefix.len() + payload.len() + 2) as u16).to_be_bytes());
        marked.extend_from_slice(prefix);
        marked.extend_from_slice(payload);
    }
    marked.extend_from_slice(&jpeg[2..]);
    let mut decoder = image::codecs::jpeg::JpegDecoder::new(Cursor::new(&marked)).unwrap();
    assert_eq!(
        decoder.orientation().unwrap(),
        image::metadata::Orientation::Rotate90
    );
    assert_eq!(decoder.exif_metadata().unwrap().unwrap(), exif);
    assert_eq!(decoder.xmp_metadata().unwrap().unwrap(), b"<synthetic/>");
    assert_eq!(decoder.iptc_metadata().unwrap().unwrap(), b"caption");
    assert_eq!(decoder.icc_profile().unwrap().unwrap(), b"part-onepart-two");
    assert_eq!(
        image::load_from_memory(&marked).unwrap().into_luma8(),
        image::load_from_memory(&jpeg).unwrap().into_luma8()
    );
}

#[cfg(all(violet_gray_images, target_os = "linux"))]
#[test]
fn gray_shared_upload_has_one_owner_until_flush_or_cancellation() -> Result<()> {
    use gpui::{
        AtlasBackend, AtlasKey, AtlasState, AtlasTextureKind, HeadlessAtlasBackend, RenderImage,
        RenderImageParams,
    };
    let mut state = AtlasState::<HeadlessAtlasBackend>::default();
    let mut queued = Vec::new();
    let image = Arc::new(RenderImage::opaque_gray8(63, 101, vec![7; 63 * 101])?);
    let key = AtlasKey::GrayImage(RenderImageParams {
        image_id: image.id,
        frame_index: 0,
    });
    for _ in 0..3 {
        let first = state.shared_image_tile(&image, |atlas, kind| {
            assert_eq!(kind, AtlasTextureKind::Monochrome);
            queued.push(Arc::clone(&image));
            atlas.insert(kind, true, image.size(0), image.gray8_bytes().unwrap())
        })?;
        let cached = state.shared_image_tile(&image, |_, _| panic!("duplicate frame"))?;
        assert_eq!(first.texture_id, cached.texture_id);
        assert_eq!(queued.len(), 1);
        assert_eq!(Arc::strong_count(&image), 2);
        assert!(Arc::ptr_eq(&queued[0], &image));
        state.remove(&key);
        queued.clear();
        assert_eq!(Arc::strong_count(&image), 1);
        assert_eq!(state.texture_bytes(first.texture_id), 0);
    }
    Ok(())
}

#[test]
fn gray_and_color_asset_keys_ignore_only_presentation_changes() {
    use super::super::{Asset, Media, MediaCache};
    let make = |m: &Media, dir: &str, dark, size| Asset::new(m, Path::new(dir), dark, size);
    let mut cache = MediaCache::default();
    for m in [
        Media::Image("img.png".into()),
        Media::BookImage { key: 1, index: 2 },
    ] {
        let a = make(&m, "first/file", true, 19.);
        let b = make(&m, "first/file", false, 24.);
        assert_eq!(a, b);
        assert_ne!(a, make(&m, "second/file", true, 19.));
        cache.get(&a);
        cache.get(&b);
    }
    assert_eq!(cache.pending.len(), 2);
    for other in [
        Media::BookImage { key: 2, index: 2 },
        Media::BookImage { key: 1, index: 3 },
    ] {
        assert_ne!(cache.pending[1], make(&other, "first/file", true, 19.));
    }
    for m in [
        Media::Diagram("graph LR".into()),
        Media::Formula("x".into(), false),
    ] {
        let base = make(&m, "note", true, 19.);
        assert_ne!(base, make(&m, "note", false, 19.));
        assert_eq!(
            base == make(&m, "note", true, 21.),
            matches!(m, Media::Diagram(_))
        );
    }
}
