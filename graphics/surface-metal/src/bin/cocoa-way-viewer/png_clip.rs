//! Decode private clipboard images off the UI thread. Never forward source chunks.
use cocoa_way_core::clipboard::{PNG_LIMIT, PNG_PIXELS, valid_png};
use png::{BitDepth, ColorType, DecodeOptions, Decoder, Encoder, Limits, Transformations};
use std::io::{Cursor, Write};

const FIXTURE_SIZE: (u32, u32) = (257, 113);
const RGBA_LIMIT: usize = PNG_PIXELS as usize * 4;

// png tolerates some malformed ancillary chunks and stops at the first IEND.
// Walk chunk boundaries, not byte patterns inside compressed data.
fn static_chunks(mut rest: &[u8], header: &png::Info<'_>) -> Option<()> {
    let mut palette = 0;
    let mut transparency = false;
    let mut image = false;
    while !rest.is_empty() {
        let len = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let (chunk, tail) = rest.split_at_checked(len.checked_add(12)?)?;
        rest = tail;
        let kind = &chunk[4..8];
        if !kind.iter().all(u8::is_ascii_alphabetic) || !kind[2].is_ascii_uppercase() {
            return None;
        }
        match kind {
            b"acTL" | b"fcTL" | b"fdAT" | b"IHDR" => return None,
            b"PLTE" => {
                if image
                    || transparency
                    || palette != 0
                    || !(3..=768).contains(&len)
                    || !len.is_multiple_of(3)
                {
                    return None;
                }
                palette = len / 3;
                match header.color_type {
                    ColorType::Grayscale | ColorType::GrayscaleAlpha => return None,
                    ColorType::Indexed if palette > 1 << header.bit_depth as u8 => return None,
                    _ => {}
                }
            }
            b"tRNS" => {
                let valid = match header.color_type {
                    ColorType::Indexed => (1..=palette).contains(&len),
                    ColorType::Grayscale | ColorType::Rgb => {
                        len == header.color_type.samples() * 2
                            && chunk[8..8 + len].as_chunks::<2>().0.iter().all(|v| {
                                u32::from(u16::from_be_bytes(*v)) < 1 << header.bit_depth as u8
                            })
                    }
                    _ => false,
                };
                if image || transparency || !valid {
                    return None;
                }
                transparency = true;
            }
            b"IDAT" => image = true,
            b"IEND" => return (image && len == 0 && rest.is_empty()).then_some(()),
            _ => {}
        }
    }
    None
}

fn decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if !valid_png(bytes) {
        return None;
    }
    let mut options = DecodeOptions::default();
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = Decoder::new_with_options(Cursor::new(bytes), options);
    decoder.set_limits(Limits { bytes: PNG_LIMIT });
    let header = decoder.read_header_info().ok()?;
    static_chunks(&bytes[33..], header)?;
    let (width, height) = header.size();
    // Keep indices until lookup: automatic expansion maps invalid indices to black.
    if header.color_type != ColorType::Indexed {
        decoder.set_transformations(Transformations::ALPHA | Transformations::STRIP_16);
    }
    let mut reader = decoder.read_info().ok()?;
    let pixels = (width as usize).checked_mul(height as usize)?;
    let size = pixels.checked_mul(4)?;
    if size > RGBA_LIMIT || reader.output_buffer_size()? > size {
        return None;
    }
    let mut rgba = vec![0; size];
    let frame = reader.next_frame(&mut rgba).ok()?;
    reader.finish().ok()?;

    // Expand backwards so unread samples and the RGBA raster share one allocation.
    match (frame.color_type, frame.bit_depth) {
        (ColorType::Rgba, BitDepth::Eight) => {}
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => {
            for i in (0..pixels).rev() {
                let gray = rgba[2 * i];
                let alpha = rgba[2 * i + 1];
                rgba[4 * i..4 * i + 4].copy_from_slice(&[gray, gray, gray, alpha]);
            }
        }
        (ColorType::Indexed, depth) => {
            let palette = reader.info().palette.as_deref()?;
            let alpha = reader.info().trns.as_deref().unwrap_or_default();
            let bits = depth as usize;
            for y in (0..height as usize).rev() {
                for x in (0..width as usize).rev() {
                    let bit = x * bits;
                    let packed = rgba[y * frame.line_size + bit / 8] as usize;
                    let index = (packed >> (8 - bits - bit % 8)) & ((1 << bits) - 1);
                    let dst = 4 * (y * width as usize + x);
                    rgba[dst..dst + 3].copy_from_slice(palette.get(3 * index..3 * index + 3)?);
                    rgba[dst + 3] = alpha.get(index).copied().unwrap_or(255);
                }
            }
        }
        _ => return None,
    }
    Some((width, height, rgba))
}

fn encode(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    // Stream to a fixed slice: even incompressible frames cannot grow the output.
    let mut bytes = vec![0; PNG_LIMIT];
    let mut remaining = bytes.as_mut_slice();
    let mut encoder = Encoder::new(&mut remaining, width, height);
    encoder.set_color(ColorType::Rgba);
    encoder.set_depth(BitDepth::Eight);
    let mut writer = encoder.write_header().ok()?;
    let mut stream = writer.stream_writer().ok()?;
    stream.write_all(rgba).ok()?;
    stream.finish().ok()?;
    writer.finish().ok()?;
    let len = PNG_LIMIT - remaining.len();
    bytes.truncate(len);
    bytes.shrink_to_fit();
    Some(bytes)
}

pub fn normalize(bytes: &[u8]) -> Option<Vec<u8>> {
    let (width, height, rgba) = decode(bytes)?;
    encode(width, height, &rgba)
}

fn fixture_pixels(mut s: u32) -> impl Iterator<Item = u8> {
    (0..FIXTURE_SIZE.0 * FIXTURE_SIZE.1).flat_map(move |i| {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        [
            (s >> 24) as u8,
            (s >> 16) as u8,
            (s >> 8) as u8,
            if i % 2 == 0 { 255 } else { 128 },
        ]
    })
}

pub fn fixture(seed: u32) -> Vec<u8> {
    let pixels: Vec<_> = fixture_pixels(seed).collect();
    encode(FIXTURE_SIZE.0, FIXTURE_SIZE.1, &pixels).expect("fixed QA raster fits PNG limit")
}

pub fn matches_fixture(bytes: &[u8], seed: u32) -> bool {
    decode(bytes).is_some_and(|(w, h, pixels)| {
        (w, h) == FIXTURE_SIZE && pixels.into_iter().eq(fixture_pixels(seed))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cocoa_way_core::clipboard::PNG_AXIS;

    #[test]
    fn both_private_fixtures_cross_64k_and_keep_straight_alpha() {
        for (seed, first, last) in [
            (12345, [5, 57, 28, 255, 4, 60, 122, 128], [93, 52, 186, 255]),
            (
                54321,
                [73, 206, 63, 255, 101, 213, 217, 128],
                [25, 254, 168, 255],
            ),
        ] {
            let input = fixture(seed);
            assert!((65_537..=PNG_LIMIT).contains(&input.len()));
            let clean = normalize(&input).unwrap();
            assert!(matches_fixture(&clean, seed));
            assert!(!matches_fixture(&clean, seed + 1));
            let (w, h, mut rgba) = decode(&clean).unwrap();
            assert_eq!((w, h), (257, 113));
            assert_eq!(rgba[..8], first);
            assert_eq!(rgba[rgba.len() - 4..], last);
            rgba[7] ^= 1;
            assert!(!matches_fixture(&encode(w, h, &rgba).unwrap(), seed));
        }
    }

    fn sample(color: ColorType, depth: BitDepth, data: &[u8], animated: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = Encoder::new(&mut bytes, 2, 1);
        encoder.set_color(color);
        encoder.set_depth(depth);
        if color == ColorType::Indexed {
            encoder.set_palette(vec![10, 20, 30, 40, 50, 60]);
            encoder.set_trns(vec![0, 128]);
        }
        if animated {
            encoder.set_animated(1, 0).unwrap();
        }
        encoder
            .add_text_chunk("Note".into(), "private".into())
            .unwrap();
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn expands_static_formats_and_drops_metadata() {
        let cases: &[(ColorType, BitDepth, &[u8], [u8; 8])] = &[
            (
                ColorType::Grayscale,
                BitDepth::Two,
                &[0x60],
                [85, 85, 85, 255, 170, 170, 170, 255],
            ),
            (
                ColorType::GrayscaleAlpha,
                BitDepth::Eight,
                &[5, 0, 7, 128],
                [5, 5, 5, 0, 7, 7, 7, 128],
            ),
            (
                ColorType::Rgb,
                BitDepth::Eight,
                &[1, 2, 3, 4, 5, 6],
                [1, 2, 3, 255, 4, 5, 6, 255],
            ),
            (
                ColorType::Indexed,
                BitDepth::One,
                &[0x40],
                [10, 20, 30, 0, 40, 50, 60, 128],
            ),
            (
                ColorType::Rgba,
                BitDepth::Sixteen,
                &[1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, 0, 7, 0, 8, 0],
                [1, 2, 3, 4, 5, 6, 7, 8],
            ),
        ];
        for &(color, depth, data, expected) in cases {
            let input = sample(color, depth, data, false);
            let clean = normalize(&input).unwrap();
            assert_eq!(&clean[24..26], &[8, 6]);
            assert_eq!(&clean[37..41], b"IDAT");
            assert_eq!(decode(&clean).unwrap().2, expected);
        }
    }

    #[test]
    fn rejects_animation_invalid_indices_corruption_and_truncation() {
        let rgb = |animated| sample(ColorType::Rgb, BitDepth::Eight, &[0; 6], animated);
        assert!(normalize(&rgb(true)).is_none());
        assert!(normalize(&sample(ColorType::Indexed, BitDepth::Two, &[0x20], false)).is_none());
        let input = rgb(false);
        for end in 0..input.len() {
            assert!(normalize(&input[..end]).is_none());
        }
        for offset in [0, 29, 41, input.len() - 13, input.len() - 1] {
            let mut bad = input.clone();
            bad[offset] ^= 1;
            assert!(normalize(&bad).is_none());
        }
        let mut trailing = input;
        trailing.push(0);
        assert!(normalize(&trailing).is_none());
        assert!(!matches_fixture(&trailing, 12345));
    }

    #[test]
    fn rejects_oversized_input_before_decode() {
        let mut bytes = sample(ColorType::Grayscale, BitDepth::Eight, &[0, 1], false);
        for (w, h) in [(PNG_AXIS + 1, 1), (PNG_AXIS, PNG_PIXELS / PNG_AXIS + 1)] {
            bytes[16..20].copy_from_slice(&w.to_be_bytes());
            bytes[20..24].copy_from_slice(&h.to_be_bytes());
            assert!(!valid_png(&bytes));
            assert!(normalize(&bytes).is_none());
        }
        bytes[16..24].copy_from_slice(&[0, 0, 0, 2, 0, 0, 0, 1]);
        bytes.resize(PNG_LIMIT + 1, 0);
        assert!(!valid_png(&bytes));
        assert!(normalize(&bytes).is_none());
    }
}
