//! Read a single bounded Poppler P6 frame. Keep offscreen gray pages compact.
//! Chunk boundaries are arbitrary. A tint promotes only the affected packet
//! on large speculative pages. The first visible page stays upload-ready.
mod packets;
pub use packets::{PackedPage, PageStructure, compact};
use std::io::{self, BufRead, BufReader, Read};

pub const MAX_EDGE: u32 = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageTraits {
    OpaqueGray,
    ColorOrAlpha,
}

pub enum PagePixels {
    Gray8(Vec<u8>),
    Bgra8(Vec<u8>),
    Packed(PackedPage),
}

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: PagePixels,
    pub traits: PageTraits,
}

impl PagePixels {
    pub fn compact_gray(bytes: Vec<u8>) -> Self {
        packets::compact_gray(bytes)
    }
    pub fn bytes(&self) -> usize {
        match self {
            Self::Gray8(bytes) | Self::Bgra8(bytes) => bytes.len(),
            Self::Packed(page) => page.bytes(),
        }
    }

    pub fn into_bgra(self) -> Vec<u8> {
        match self {
            Self::Gray8(bytes) => expand(&bytes),
            Self::Bgra8(bytes) => bytes,
            Self::Packed(page) => page.expand(),
        }
    }
}

pub fn classify(bgra: &[u8]) -> PageTraits {
    let (pixels, extra) = bgra.as_chunks::<4>();
    if !pixels.is_empty()
        && extra.is_empty()
        && pixels
            .iter()
            .all(|[b, g, r, a]| b == g && g == r && *a == 255)
    {
        PageTraits::OpaqueGray
    } else {
        PageTraits::ColorOrAlpha
    }
}

pub fn gray_channel(bgra: &[u8]) -> Vec<u8> {
    bgra.as_chunks::<4>().0.iter().map(|p| p[0]).collect()
}

pub fn expand(gray: &[u8]) -> Vec<u8> {
    let mut result = vec![0; gray.len() * 4];
    for (&c, out) in gray.iter().zip(result.as_chunks_mut::<4>().0) {
        *out = [c, c, c, 255];
    }
    result
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid Poppler raster")
}

/// Only accept pdftoppm's three-line header. Do not trim whitespace from pixel data.
pub fn decode(input: impl Read, expected: Option<[u32; 2]>, compact: bool) -> io::Result<Frame> {
    let mut stream = BufReader::with_capacity(256, input);
    let mut header = String::new();
    let mut head = stream.by_ref().take(64);
    for _ in 0..3 {
        if head.read_line(&mut header)? == 0 || !header.ends_with('\n') {
            return Err(invalid());
        }
    }
    let mut fields = header.split_ascii_whitespace();
    if fields.next() != Some("P6") {
        return Err(invalid());
    }
    let mut dimension = || {
        fields
            .next()?
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=MAX_EDGE).contains(n))
    };
    let width = dimension().ok_or_else(invalid)?;
    let height = dimension().ok_or_else(invalid)?;
    if fields.next() != Some("255")
        || fields.next().is_some()
        || expected.is_some_and(|dims| dims != [width, height])
    {
        return Err(invalid());
    }
    let count = (width * height) as usize;
    // For the first visible page, convert straight into the upload buffer.
    let mut pixels = if compact {
        PagePixels::Gray8(Vec::with_capacity(count))
    } else {
        PagePixels::Bgra8(vec![0; count * 4])
    };
    let mut achromatic = true;
    let mut mixed = None::<packets::Builder>;
    const STRIP: usize = 4096;
    let mut rgb = [0; STRIP * 3];
    for start in (0..count).step_by(STRIP) {
        let end = (start + STRIP).min(count);
        let buf = &mut rgb[..(end - start) * 3];
        stream.read_exact(buf)?;
        let src = buf.as_chunks::<3>().0;
        if let Some(builder) = mixed.as_mut() {
            builder.feed(src);
            continue;
        }
        if let PagePixels::Gray8(gray) = &mut pixels {
            if src.iter().all(|[r, g, b]| r == g && g == b) {
                gray.extend(src.iter().map(|p| p[0]));
                continue;
            }
            if count >= packets::MIN_PIXELS {
                let mut builder = packets::Builder::new(count);
                builder.gray_slice(gray);
                builder.feed(src);
                pixels = PagePixels::Gray8(Vec::new());
                mixed = Some(builder);
                achromatic = false;
                continue;
            }
            let mut rgba = vec![0; count * 4];
            for (&v, p) in gray.iter().zip(rgba.as_chunks_mut::<4>().0) {
                *p = [v, v, v, 255];
            }
            pixels = PagePixels::Bgra8(rgba);
            achromatic = false;
        }
        let PagePixels::Bgra8(dst) = &mut pixels else {
            unreachable!()
        };
        let mut diff = 0u8;
        for (out, &[r, g, b]) in dst[start * 4..end * 4]
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src)
        {
            diff |= (r ^ g) | (b ^ g);
            *out = [b, g, r, 255]
        }
        achromatic &= diff == 0;
    }
    if stream.read(&mut [0])? != 0 {
        return Err(invalid());
    }
    pixels = match (mixed, pixels) {
        (Some(pack), _) => PagePixels::Packed(pack.finish().0),
        (_, PagePixels::Gray8(v)) => PagePixels::compact_gray(v),
        (_, page) => page,
    };
    let traits = if achromatic {
        PageTraits::OpaqueGray
    } else {
        PageTraits::ColorOrAlpha
    };
    Ok(Frame {
        width,
        height,
        pixels,
        traits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opaque_bgra_preserves_binary_whitespace_and_partial_strips() {
        let mut raw = b"P6\n41 101\n255\n".to_vec();
        for i in 0..4141 {
            raw.extend_from_slice(&[10, 35, i as u8]);
        }
        let frame = decode(raw.as_slice(), Some([41, 101]), true).unwrap();
        assert_eq!(frame.traits, PageTraits::ColorOrAlpha);
        for (i, px) in frame
            .pixels
            .into_bgra()
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(*px, [i as u8, 35, 10, 255]);
        }
    }
    #[test]
    fn every_gray_level_round_trips_and_a_late_tint_survives() {
        let mut raw = b"P6\n64 128\n255\n".to_vec();
        for i in 0..8192 {
            raw.extend_from_slice(&[i as u8; 3])
        }
        for tint in [false, true] {
            if tint {
                *raw.last_mut().unwrap() = 254
            }
            let cached = decode(&raw[..], None, true).unwrap();
            let upload = decode(&raw[..], None, false).unwrap();
            assert_eq!(cached.pixels.bytes(), if tint { 32768 } else { 8192 });
            assert_eq!(cached.traits, upload.traits);
            let original = upload.pixels.into_bgra();
            assert_eq!(cached.traits, classify(&original));
            assert_eq!(cached.pixels.into_bgra(), original);
            if !tint {
                assert_eq!(expand(&gray_channel(&original)), original)
            }
        }
        assert_eq!(classify(&[80, 80, 80, 250]), PageTraits::ColorOrAlpha);
    }
    #[test]
    fn rejects_malformed_unbounded_or_incomplete_output() {
        for raw in [
            &b"P3\n1 1\n255\nabc"[..],
            b"P6\n0 1\n255\n",
            b"P6\n2049 1\n255\n",
            b"P6\n1 1\n65535\nabc",
            b"P6\n1 1\n255\nab",
            b"P6\n1 1\n255\nabcx",
            b"P6\n1 1\n255\xff\nabc",
            &[b'0'; 128],
        ] {
            assert!(decode(raw, None, true).is_err());
        }
        assert!(decode(&b"P6\n1 1\n255\nabc"[..], Some([2, 1]), false).is_err());
    }
}
