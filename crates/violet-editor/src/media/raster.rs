//! Read previews into the final device buffer. The decoder still owns format,
//! color-space and frame handling. No image-specific casts or unsafe writes.
use super::Bitmap;
use anyhow::{Result, ensure};
use image::{ColorType, DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::{BufRead, BufReader, Cursor, Seek};
use std::path::Path;

trait Source: BufRead + Seek {}
impl<T: BufRead + Seek> Source for T {}

pub(super) fn decode(path: &Path, data: Option<&[u8]>) -> Result<Bitmap> {
    let source: Box<dyn Source + '_> = match data {
        Some(bytes) => Box::new(Cursor::new(bytes)),
        None => Box::new(BufReader::new(std::fs::File::open(path)?)),
    };
    let mut reader = ImageReader::new(source).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(64 << 20);
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    let count = u64::from(w) * u64::from(h);
    ensure!(
        (1..=12 << 20).contains(&count),
        "Invalid preview dimensions"
    );
    let large = w > 2048 || h > 2048;
    let color = decoder.color_type();
    let gray = color == ColorType::L8 && Bitmap::gray_images();
    let n = decoder.total_bytes();
    // Account for the output, as ImageReader::decode does. A widened output
    // must also fit before the codec starts allocating its private scratch.
    let direct = !large && matches!(color, ColorType::Rgb8 | ColorType::L8 | ColorType::La8);
    let storage = if direct && !gray { count * 4 } else { n };
    limits.reserve(storage)?;
    decoder.set_limits(limits)?;
    if direct {
        ensure!(
            n == count * u64::from(color.bytes_per_pixel()),
            "Invalid sample count"
        );
        let mut data = vec![0; storage as usize];
        let first = data.len() - n as usize;
        decoder.read_image(&mut data[first..])?;
        match color {
            ColorType::L8 if gray => return Bitmap::from_gray8(w, h, data),
            ColorType::L8 => widen(&mut data, |[v]| [v, v, v, 255]),
            ColorType::La8 => widen(&mut data, |[v, a]| [v, v, v, a]),
            ColorType::Rgb8 => widen(&mut data, |[r, g, b]| [b, g, r, 255]),
            _ => unreachable!(),
        }
        return Bitmap::from_bgra8(w, h, data);
    }

    // Keep the original resampling and precision rules for thumbnails,
    // high-bit-depth and float inputs. RGBA8 swaps channels in place.
    let mut img = DynamicImage::from_decoder(decoder)?;
    if large {
        img = img.thumbnail(2048, 2048);
    }
    if Bitmap::gray_images()
        && let DynamicImage::ImageLuma8(buf) = img
    {
        return Bitmap::from_gray8(buf.width(), buf.height(), buf.into_raw());
    }
    Bitmap::from_rgba(img.into_rgba8(), 1.)
}

/// N-byte source pixels occupy the suffix of a four-byte destination. The gap
/// before the unread suffix is (4-N) * remaining. Process disjoint slices for
/// vectorization while there is space. Only the last few pixels may overlap.
fn widen<const N: usize>(data: &mut [u8], convert: impl Fn([u8; N]) -> [u8; 4]) {
    const { assert!(N > 0 && N < 4) };
    let mut remaining = data.len() / 4;
    let mut offset = 0;
    while remaining >= 32 {
        let src = data.len() - remaining * N;
        let (space, input) = data.split_at_mut(src);
        let output = space[offset..].as_chunks_mut::<4>().0;
        for (d, &s) in output.iter_mut().zip(input.as_chunks::<N>().0) {
            *d = convert(s);
        }
        remaining -= output.len();
        offset += output.len() * 4;
    }
    while remaining != 0 {
        let src = data.len() - remaining * N;
        let pixel = convert(data[src..src + N].try_into().unwrap());
        data[offset..offset + 4].copy_from_slice(&pixel);
        remaining -= 1;
        offset += 4;
    }
}

#[cfg(test)]
mod tests;
