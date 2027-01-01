//! Synthetic pages by default. --stdin accepts one bounded P6 raster and
//! publishes only counts and durations, never pixels or document names.
use std::{
    hint::black_box,
    io::{self, Read},
    time::Instant,
};
use violet_reader::pixels::{self, MAX_EDGE, PagePixels, PageTraits};

fn measure(name: &str, input: &[u8]) -> io::Result<()> {
    let reference = pixels::decode(input, None, false)?;
    let width = reference.width;
    let height = reference.height;
    let gray = reference.traits == PageTraits::OpaqueGray;
    let raw = reference.pixels.into_bgra();
    let expected = if gray { raw.len() / 4 } else { raw.len() };
    let mut retained = 0;
    let mut blocks = [0; 5];
    let mut first = [0; 4];
    let mut read = [0; 4];
    let mut show = [0; 4];
    let mut cool = [0; 4];
    for i in 0..5 {
        let upload = || -> io::Result<u128> {
            let now = Instant::now();
            let frame = pixels::decode(black_box(input), None, false)?;
            let elapsed = now.elapsed().as_nanos();
            assert!(frame.pixels.into_bgra() == raw);
            Ok(elapsed)
        };
        let a = if i % 2 == 0 { Some(upload()?) } else { None };
        let now = Instant::now();
        let frame = pixels::decode(black_box(input), None, true)?;
        let decode_ns = now.elapsed().as_nanos();
        retained = frame.pixels.bytes();
        if let PagePixels::Packed(p) = &frame.pixels {
            let s = p.structure();
            blocks = [s.paper, s.sparse, s.gray, s.color, s.alpha];
        }
        let now = Instant::now();
        let restored = frame.pixels.into_bgra();
        let show_ns = now.elapsed().as_nanos();
        assert!(restored == raw);
        let now = Instant::now();
        let cold = if gray {
            Some(PagePixels::compact_gray(pixels::gray_channel(&raw)))
        } else {
            pixels::compact(&raw, PageTraits::ColorOrAlpha)
        };
        let cool_ns = now.elapsed().as_nanos();
        if let Some(cold) = cold {
            assert!(cold.into_bgra() == raw);
        }
        let paint = if let Some(v) = a { v } else { upload()? };
        if i > 0 {
            first[i - 1] = paint;
            read[i - 1] = decode_ns;
            show[i - 1] = show_ns;
            cool[i - 1] = cool_ns;
        }
    }
    assert!(retained <= expected);
    println!(
        r#"{{"fixture":"{name}","width":{width},"height":{height},"prior":{expected},"cold":{retained},"blocks":{blocks:?},"upload_ready_ns":{first:?},"prefetch_ns":{read:?},"expand_ns":{show:?},"repack_ns":{cool:?},"verified":true}}"#
    );
    Ok(())
}
fn main() -> io::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--stdin") {
        let mut p = Vec::new();
        io::stdin()
            .lock()
            .take(3 * u64::from(MAX_EDGE).pow(2) + 65)
            .read_to_end(&mut p)?;
        return measure("pipe", &p);
    }
    const W: usize = 875;
    const H: usize = 1200;
    for kind in ["text", "tinted", "gray", "photo", "blank"] {
        let mut ppm = format!("P6\n{W} {H}\n255\n").into_bytes();
        for i in 0..W * H {
            let (x, y) = (i % W, i / W);
            let v = (x * 7331 + y * 11 + i / 5) as u8;
            let ink = (80..790).contains(&x)
                && (65..1040).contains(&y)
                && y % 32 < 16
                && x % 16 < 13
                && (v % 7 < 2 || y % 32 == 0);
            let p = match kind {
                "photo" => [v, v.wrapping_mul(5), x as u8],
                "gray" => [v; 3],
                "tinted" if (320..475).contains(&x) && (810..865).contains(&y) => [255, v, 16],
                "blank" => [255; 3],
                _ if ink => [v; 3],
                _ => [255; 3],
            };
            ppm.extend_from_slice(&p);
        }
        measure(kind, &ppm)?;
    }
    Ok(())
}
