//! A bounded, lossless representation for offscreen rasters. No compressed
//! data from the document enters this decoder: all packets are made here
//! from validated device pixels. Packets follow raster order across rows.
use super::{PagePixels, PageTraits};

const N: usize = 64;
const PAPER: u8 = 0;
const INK: u8 = 1;
const GRAY: u8 = 2;
const RGB: u8 = 3;
const BGRA: u8 = 4;
const SOLID: u8 = 5;
pub(super) const MIN_PIXELS: usize = 16 << 10;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageStructure {
    pub paper: u32,
    pub sparse: u32,
    pub gray: u32,
    pub color: u32,
    pub alpha: u32,
}

pub struct PackedPage {
    len: usize,
    data: Box<[u8]>,
    structure: PageStructure,
}

impl PackedPage {
    pub fn bytes(&self) -> usize {
        self.data.len()
    }
    pub fn structure(&self) -> PageStructure {
        self.structure
    }
    pub(super) fn is_gray(&self) -> bool {
        self.structure.color == 0 && self.structure.alpha == 0
    }
    pub(super) fn expand_gray(&self) -> Vec<u8> {
        assert!(self.is_gray());
        let mut dst = vec![255; self.len];
        let mut data = &self.data[..];
        for row in dst.chunks_mut(N) {
            let kind = data[0];
            data = &data[1..];
            match kind {
                PAPER => continue,
                SOLID => {
                    row.fill(data[0]);
                    data = &data[4..];
                }
                GRAY => {
                    row.copy_from_slice(&data[..row.len()]);
                    data = &data[row.len()..];
                }
                INK => {
                    let mut bits = u64::from_le_bytes(data[..8].try_into().unwrap());
                    data = &data[8..];
                    while bits != 0 {
                        row[bits.trailing_zeros() as usize] = data[0];
                        data = &data[1..];
                        bits &= bits - 1;
                    }
                }
                _ => unreachable!("only opaque gray packets"),
            }
        }
        debug_assert!(data.is_empty());
        dst
    }

    pub fn expand(&self) -> Vec<u8> {
        // A white destination already represents every omitted sample.
        let mut dst = vec![255; self.len * 4];
        let mut data = &self.data[..];
        for group in dst.as_chunks_mut::<4>().0.chunks_mut(N) {
            let n = group.len();
            let kind = data[0];
            data = &data[1..];
            match kind {
                PAPER => continue,
                INK => {
                    let mut bits = u64::from_le_bytes(data[..8].try_into().unwrap());
                    data = &data[8..];
                    while bits != 0 {
                        let index = bits.trailing_zeros() as usize;
                        let v = data[0];
                        group[index] = [v, v, v, 255];
                        data = &data[1..];
                        bits &= bits - 1;
                    }
                }
                GRAY => {
                    for (p, &v) in group.iter_mut().zip(&data[..n]) {
                        *p = [v, v, v, 255];
                    }
                    data = &data[n..];
                }
                RGB => {
                    for (p, &[r, g, b]) in group.iter_mut().zip(data[..n * 3].as_chunks::<3>().0) {
                        *p = [b, g, r, 255];
                    }
                    data = &data[n * 3..];
                }
                BGRA => {
                    group.as_flattened_mut().copy_from_slice(&data[..n * 4]);
                    data = &data[n * 4..];
                }
                SOLID => {
                    group.fill(data[..4].try_into().unwrap());
                    data = &data[4..];
                }
                _ => unreachable!("only internally generated packets"),
            }
        }
        debug_assert!(data.is_empty());
        dst
    }
}

#[inline]
fn ink_mask(v: &[u8; N]) -> u64 {
    // Each non-white lane sets its high bit. Clear bit seven before
    // addition so a carry can never escape into the adjacent lane.
    const LO: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    let mut mask = 0u64;
    for (i, &group) in v.as_chunks::<8>().0.iter().enumerate() {
        let ink = !u64::from_le_bytes(group);
        let flags = (((ink & LO) + LO) | ink) & !LO;
        let packed = (flags >> 7).wrapping_mul(0x0102_0408_1020_4080) >> 56;
        mask |= packed << (i * 8);
    }
    mask
}

#[derive(Clone, Copy)]
struct Gray {
    kind: u8,
    mask: u64,
    cost: usize,
}
impl Gray {
    #[inline]
    fn inspect(bytes: &[u8; N], n: usize) -> Self {
        if *bytes == [255; N] {
            return Self {
                kind: PAPER,
                mask: 0,
                cost: 1,
            };
        }
        let mask = ink_mask(bytes);
        let (kind, cost) = if mask.count_ones() as usize + 8 < n {
            (INK, 9 + mask.count_ones() as usize)
        } else if n > 4 && bytes[..n].iter().all(|v| *v == bytes[0]) {
            (SOLID, 5)
        } else {
            (GRAY, n + 1)
        };
        Self { kind, mask, cost }
    }
    #[inline]
    fn write(self, bytes: &[u8; N], out: &mut [u8], stats: &mut PageStructure) {
        out[0] = self.kind;
        match self.kind {
            PAPER => stats.paper += 1,
            INK => {
                stats.sparse += 1;
                out[1..9].copy_from_slice(&self.mask.to_le_bytes());
                let mut mask = self.mask;
                for v in &mut out[9..self.cost] {
                    *v = bytes[mask.trailing_zeros() as usize];
                    mask &= mask - 1;
                }
            }
            SOLID => {
                stats.gray += 1;
                out[1..5].copy_from_slice(&[bytes[0], bytes[0], bytes[0], 255]);
            }
            _ => {
                stats.gray += 1;
                out[1..self.cost].copy_from_slice(&bytes[..self.cost - 1]);
            }
        }
    }
}

pub(super) struct Builder {
    data: Vec<u8>,
    len: usize,
    stats: PageStructure,
}
impl Builder {
    pub fn new(pixels: usize) -> Self {
        Self {
            data: Vec::with_capacity(pixels / 4),
            len: 0,
            stats: PageStructure::default(),
        }
    }

    fn gray(&mut self, g: &[u8; N], n: usize) {
        let packet = Gray::inspect(g, n);
        let mut out = [0; N + 1];
        packet.write(g, &mut out, &mut self.stats);
        self.data.extend_from_slice(&out[..packet.cost]);
    }

    pub fn gray_slice(&mut self, gray: &[u8]) {
        debug_assert_eq!(self.len % N, 0);
        self.len += gray.len();
        let (full, tail) = gray.as_chunks::<N>();
        for chunk in full {
            self.gray(chunk, N);
        }
        if !tail.is_empty() {
            let mut buf = [255; N];
            buf[..tail.len()].copy_from_slice(tail);
            self.gray(&buf, tail.len());
        }
    }

    // C=3 is opaque Poppler RGB, C=4 is a native BGRA surface. Chunks
    // supplied before the last one always contain a multiple of N pixels.
    pub fn feed<const C: usize>(&mut self, src: &[[u8; C]]) {
        const {
            assert!(C == 3 || C == 4);
        }
        debug_assert_eq!(self.len % N, 0);
        self.len += src.len();
        for pixels in src.chunks(N) {
            let mut gray = [255; N];
            let mut tint = 0u8;
            let mut opacity = 255u8;
            for (dst, p) in gray.iter_mut().zip(pixels) {
                *dst = p[1];
                tint |= (p[0] ^ p[1]) | (p[2] ^ p[1]);
                if C == 4 {
                    opacity &= p[3];
                }
            }
            if tint == 0 && opacity == 255 {
                self.gray(&gray, pixels.len());
                continue;
            }
            if opacity == 255 {
                self.stats.color += 1;
            } else {
                self.stats.alpha += 1;
            }
            if pixels.len() > 4 && pixels.iter().all(|p| p == &pixels[0]) {
                let p = pixels[0];
                self.data.push(SOLID);
                if C == 3 {
                    self.data.extend_from_slice(&[p[2], p[1], p[0], 255]);
                } else {
                    self.data.extend_from_slice(&p);
                }
            } else if opacity != 255 {
                self.data.push(BGRA);
                self.data.extend_from_slice(pixels.as_flattened());
            } else {
                self.data.push(RGB);
                if C == 3 {
                    self.data.extend_from_slice(pixels.as_flattened());
                } else {
                    self.data.reserve(pixels.len() * 3);
                    for p in pixels {
                        self.data.extend_from_slice(&[p[2], p[1], p[0]]);
                    }
                }
            }
        }
    }
    pub fn finish(self) -> (PackedPage, PageTraits) {
        let traits = if self.stats.color == 0 && self.stats.alpha == 0 {
            PageTraits::OpaqueGray
        } else {
            PageTraits::ColorOrAlpha
        };
        (
            PackedPage {
                len: self.len,
                data: self.data.into_boxed_slice(),
                structure: self.stats,
            },
            traits,
        )
    }
}

/// Stop planning as soon as the remaining raw groups, each with one
/// extra tag byte, are guaranteed to fit. Usually only a narrow blank
/// margin is inspected twice. A noisy scan keeps its original allocation.
fn headroom(gray: &[u8]) -> Option<usize> {
    let limit = gray.len() - gray.len() / 8;
    let mut written = 0usize;
    let mut ahead = 0usize;
    for (i, part) in gray.chunks(N).enumerate() {
        let src = padded(part);
        written += Gray::inspect(&src, part.len()).cost;
        if written > limit {
            return None;
        }
        let through = i * N + part.len();
        ahead = ahead.max(written.saturating_sub(through));
        let rest = gray.len() - through;
        if written + rest + rest.div_ceil(N) <= limit {
            return Some(ahead);
        }
    }
    None
}

#[inline]
fn padded(source: &[u8]) -> [u8; N] {
    if let Some(full) = source.first_chunk() {
        return *full;
    }
    let mut chunk = [255; N];
    chunk[..source.len()].copy_from_slice(source);
    chunk
}

pub(super) fn compact_gray(mut gray: Vec<u8>) -> PagePixels {
    let len = gray.len();
    if !(MIN_PIXELS..=(super::MAX_EDGE * super::MAX_EDGE) as usize).contains(&len) {
        return PagePixels::Gray8(gray);
    }
    let Some(extra) = headroom(&gray) else {
        return PagePixels::Gray8(gray);
    };
    if extra > 0 {
        // An initial sequence of dense groups can lead the read cursor
        // by one byte per group. Move once by the exact maximum lead.
        gray.reserve_exact(extra);
        gray.resize(len + extra, 255);
        gray.copy_within(..len, extra);
    }
    let mut structure = PageStructure::default();
    let mut written = 0usize;
    for start in (0..len).step_by(N) {
        let end = len.min(start + N);
        let source = padded(&gray[extra + start..extra + end]);
        let packet = Gray::inspect(&source, end - start);
        let finish = written + packet.cost;
        debug_assert!(finish <= extra + end);
        packet.write(&source, &mut gray[written..finish], &mut structure);
        written = finish;
    }
    gray.truncate(written);
    PagePixels::Packed(PackedPage {
        len,
        data: gray.into_boxed_slice(),
        structure,
    })
}

/// Called by raster workers on native surfaces. On noisy or translucent
/// images keep the simpler representation unless the saving is substantial.
pub fn compact(bytes: &[u8], traits: PageTraits) -> Option<PagePixels> {
    let (pixels, tail) = bytes.as_chunks::<4>();
    if pixels.len() < MIN_PIXELS
        || pixels.len() > (super::MAX_EDGE * super::MAX_EDGE) as usize
        || !tail.is_empty()
    {
        return None;
    }
    let mut pack = Builder::new(pixels.len());
    pack.feed(pixels);
    let cost = if traits == PageTraits::OpaqueGray {
        pixels.len()
    } else {
        bytes.len()
    };
    if pack.data.len() > cost - cost / 8 {
        return None;
    }
    Some(PagePixels::Packed(pack.finish().0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dense_prefix_can_overtake_the_read_cursor_without_losing_a_sample() {
        for tail in 0..N {
            for prefix in [0, 1, 19, 122, 204, 254] {
                let mut gray = vec![255; MIN_PIXELS + tail];
                for (i, v) in gray[..prefix * N].iter_mut().enumerate() {
                    *v = (i % 222) as u8;
                }
                *gray.last_mut().unwrap() = 17;
                let raw = super::super::expand(&gray);
                let old = gray.len();
                let result = compact_gray(gray);
                if prefix < 204 {
                    assert!(result.bytes() <= old - old / 8);
                }
                assert!(result.into_bgra() == raw);
            }
        }
    }
    #[test]
    fn bit_order_is_little_endian_for_every_byte_and_lane() {
        for pos in 0..N {
            let mut g = [255; N];
            for value in 0..=255 {
                g[pos] = value;
                assert_eq!(ink_mask(&g), if value == 255 { 0 } else { 1 << pos });
            }
        }
        for mask in [0, 1, u64::MAX, 0xf0f0_f0f0_0f0f_0f0f, 0x8000_0000_0000_0001] {
            let src = std::array::from_fn(|i| {
                if mask & (1u64 << i) == 0 {
                    255
                } else {
                    i as u8
                }
            });
            assert_eq!(ink_mask(&src), mask);
        }
    }

    #[test]
    fn native_color_alpha_and_odd_ends_round_trip() {
        for end in 0..N {
            let input: Vec<_> = (0..MIN_PIXELS + end)
                .map(|i| {
                    let v = i as u8;
                    match (i / N) % 11 {
                        0 => [v, 0, 255, v],
                        1 => [125, 125, 125, 250],
                        2 => [21, 63, 247, 255],
                        3 => [v, v, v, 255],
                        4 => [v, 17, 117, 255],
                        5 => [7, 7, 7, 255],
                        6 if i % N == 24 => [19, 19, 19, 255],
                        _ => [255; 4],
                    }
                })
                .collect();
            let mut b = Builder::new(input.len());
            for group in input.chunks(4096) {
                b.feed(group);
            }
            let (page, traits) = b.finish();
            assert_eq!(traits, PageTraits::ColorOrAlpha);
            let s = page.structure();
            assert!(s.paper > 0 && s.sparse > 0 && s.gray > 0 && s.color > 0 && s.alpha > 0);
            assert!(page.expand() == input.as_flattened());
            let shared = compact(input.as_flattened(), traits).unwrap();
            assert!(shared.into_bgra() == input.as_flattened());
        }
        let noisy = vec![[23, 45, 67, 211], [23, 45, 67, 212]].repeat(MIN_PIXELS);
        assert!(compact(noisy.as_flattened(), PageTraits::ColorOrAlpha).is_none());
    }

    #[test]
    fn late_tint_promotes_one_packet_instead_of_the_whole_page() {
        let (w, h) = (401, 257);
        for last in [None, Some(0), Some(4095), Some(4096), Some(w * h - 1)] {
            let mut raw = format!("P6\n{w} {h}\n255\n").into_bytes();
            let mut bgra = vec![];
            for i in 0..w * h {
                let sample = if i % 37 == 0 { i as u8 } else { 255 };
                let red = sample ^ u8::from(Some(i) == last);
                raw.extend_from_slice(&[red, sample, sample]);
                bgra.extend_from_slice(&[sample, sample, red, 255]);
            }
            let page = super::super::decode(&raw[..], None, true).unwrap();
            let PagePixels::Packed(p) = page.pixels else {
                panic!("expected sparse page")
            };
            assert_eq!(p.structure().color, u32::from(last.is_some()));
            assert!(p.bytes() < w * h / 3);
            assert!(p.expand() == bgra);
            assert!(
                super::super::decode(&raw[..], None, false)
                    .unwrap()
                    .pixels
                    .into_bgra()
                    == bgra
            );
        }
        let dense = (0..MIN_PIXELS).map(|i| i as u8).collect::<Vec<_>>();
        assert!(matches!(compact_gray(dense), PagePixels::Gray8(_)));
    }
}
