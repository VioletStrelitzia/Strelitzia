//! Poppler's single-page P6 stream. Read directly into the final BGRA frame
//! in bounded strips. The page never goes through a PNG encoder or a file.
use std::io::{self, BufRead, BufReader, Read};

pub(super) struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Accept only pdftoppm's three-line header, not arbitrary Netpbm files.
/// In particular, whitespace or '#' at the start of pixel data is a color.
pub(super) fn decode(input: impl Read, expected: Option<[u32; 2]>) -> io::Result<Frame> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid PDF raster");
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
            .filter(|n| (1..=2048).contains(n))
    };
    let width = dimension().ok_or_else(invalid)?;
    let height = dimension().ok_or_else(invalid)?;
    if fields.next() != Some("255")
        || fields.next().is_some()
        || expected.is_some_and(|dims| dims != [width, height])
    {
        return Err(invalid());
    }
    let mut pixels = vec![0; width as usize * height as usize * 4];
    // Keep the working set small and write interleaved B,G,R,A just once.
    const STRIP: usize = 4096;
    let mut rgb = [0; 3 * STRIP];
    for dst in pixels.chunks_mut(4 * STRIP) {
        let src = &mut rgb[..3 * (dst.len() / 4)];
        stream.read_exact(src)?;
        for (out, &[r, g, b]) in dst
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<3>().0)
        {
            *out = [b, g, r, 255];
        }
    }
    if stream.read(&mut [0])? != 0 {
        return Err(invalid());
    }
    Ok(Frame {
        width,
        height,
        pixels,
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
        let frame = decode(raw.as_slice(), Some([41, 101])).unwrap();
        assert_eq!((frame.width, frame.height), (41, 101));
        assert_eq!(frame.pixels.len(), 4141 * 4);
        for (i, px) in frame.pixels.chunks_exact(4).enumerate() {
            assert_eq!(px, [i as u8, 35, 10, 255]);
        }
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
            assert!(decode(raw, None).is_err());
        }
        assert!(decode(&b"P6\n1 1\n255\nabc"[..], Some([2, 1])).is_err());
    }
}
