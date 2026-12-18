//! AVIF decoding (AV1 still images) through the pure-Rust `rav1d` decoder.
//!
//! Supported: 8/10/12-bit colour and grayscale, alpha channel (straight or premultiplied).
//! Not supported yet: image rotation/mirroring boxes (`irot`/`imir`), HDR tone mapping,
//! image sequences (only the primary image is shown).

use super::read_file;
use crate::errors::{AppError, Result};
use crate::viewer::decode::{DecodeLimits, Frame, ImageDecoderBackend, ImageProbe};
use image::{ImageFormat, Rgba, RgbaImage};
use std::path::Path;
use std::sync::Arc;

pub struct AvifBackend;

/// `ftyp` box with an AVIF major or compatible brand.
pub fn is_avif(head: &[u8]) -> bool {
    if head.len() < 12 || &head[4..8] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    let end = size.clamp(12, head.len());
    if &head[8..12] == b"avif" || &head[8..12] == b"avis" {
        return true;
    }
    // compatible brands start after major brand (4) + minor version (4)
    head[16.min(end)..end]
        .chunks_exact(4)
        .any(|b| b == b"avif" || b == b"avis")
}

/// Largest `ispe` (image spatial extent) property found in the file, read from the
/// container *before* any pixel is decoded so oversized images are rejected cheaply.
pub fn declared_size(data: &[u8]) -> Option<(u32, u32)> {
    let mut best: Option<(u32, u32)> = None;
    let mut i = 4usize;
    while i + 16 <= data.len() {
        if &data[i..i + 4] == b"ispe" {
            let w = u32::from_be_bytes(data[i + 8..i + 12].try_into().ok()?);
            let h = u32::from_be_bytes(data[i + 12..i + 16].try_into().ok()?);
            if best.is_none_or(|(bw, bh)| (w as u64) * (h as u64) > (bw as u64) * (bh as u64)) {
                best = Some((w, h));
            }
            i += 16;
        } else {
            i += 1;
        }
    }
    best
}

fn to_u8(v: u16) -> u8 {
    (v >> 8) as u8
}

fn convert(img: avif_decode::Image) -> Result<(RgbaImage, &'static str, u16, u8, bool)> {
    use avif_decode::Image as I;
    macro_rules! build {
        ($im:expr, $px:ident => $rgba:expr) => {{
            let im = $im;
            let (w, h) = (im.width() as u32, im.height() as u32);
            let mut out = RgbaImage::new(w, h);
            for (dst, $px) in out.pixels_mut().zip(im.pixels()) {
                *dst = $rgba;
            }
            out
        }};
    }
    Ok(match img {
        I::Rgb8(im) => (
            build!(im, p => Rgba([p.r, p.g, p.b, 255])),
            "RGB8",
            8,
            3,
            false,
        ),
        I::Rgba8(im) => (
            build!(im, p => Rgba([p.r, p.g, p.b, p.a])),
            "RGBA8",
            8,
            4,
            true,
        ),
        I::Rgb16(im) => (
            build!(im, p => Rgba([to_u8(p.r), to_u8(p.g), to_u8(p.b), 255])),
            "RGB16",
            16,
            3,
            false,
        ),
        I::Rgba16(im) => (
            build!(im, p => Rgba([to_u8(p.r), to_u8(p.g), to_u8(p.b), to_u8(p.a)])),
            "RGBA16",
            16,
            4,
            true,
        ),
        I::Gray8(im) => (
            build!(im, p => Rgba([p.value(), p.value(), p.value(), 255])),
            "Gray8",
            8,
            1,
            false,
        ),
        I::Gray16(im) => (
            build!(im, p => { let v = to_u8(p.value()); Rgba([v, v, v, 255]) }),
            "Gray16",
            16,
            1,
            false,
        ),
    })
}

impl ImageDecoderBackend for AvifBackend {
    fn name(&self) -> &'static str {
        "AVIF (rav1d)"
    }

    fn can_decode(&self, _path: &Path, format: Option<ImageFormat>, head: &[u8]) -> bool {
        format == Some(ImageFormat::Avif) || is_avif(head)
    }

    fn decode(
        &self,
        path: &Path,
        _format: Option<ImageFormat>,
        limits: &DecodeLimits,
        _first_frame_only: bool,
    ) -> Result<(ImageProbe, Vec<Frame>)> {
        let data = read_file(path)?;
        if let Some((w, h)) = declared_size(&data) {
            limits.check_dimensions(w, h)?;
            // YUV planes + RGB(A) output at up to 16 bit per channel.
            if (w as u64) * (h as u64) * 16 > limits.max_alloc {
                return Err(AppError::TooLarge(
                    "AVIF image needs too much memory".into(),
                ));
            }
        }
        let decoded = avif_decode::Decoder::from_avif(&data)
            .and_then(|d| d.to_image())
            .map_err(|e| AppError::Invalid(format!("AVIF: {e}")))?;
        drop(data);
        let (img, color_type, bits, channels, has_alpha) = convert(decoded)?;
        limits.check_dimensions(img.width(), img.height())?;
        let probe = ImageProbe {
            format: Some(ImageFormat::Avif),
            format_label: Some("AVIF"),
            stored_width: img.width(),
            stored_height: img.height(),
            color_type: color_type.to_string(),
            bits_per_channel: bits,
            channels,
            has_alpha,
            orientation_applied: 1,
            ..Default::default()
        };
        Ok((
            probe,
            vec![Frame {
                image: Arc::new(img),
                delay_ms: 0,
            }],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_detection() {
        let mut h = Vec::new();
        h.extend_from_slice(&24u32.to_be_bytes());
        h.extend_from_slice(b"ftypavif");
        h.extend_from_slice(&[0, 0, 0, 0]);
        h.extend_from_slice(b"mif1avif");
        assert!(is_avif(&h));
        let mut heic = Vec::new();
        heic.extend_from_slice(&24u32.to_be_bytes());
        heic.extend_from_slice(b"ftypheic");
        heic.extend_from_slice(&[0, 0, 0, 0]);
        heic.extend_from_slice(b"mif1heic");
        assert!(!is_avif(&heic));
        assert!(!is_avif(b"not an avif file"));
    }

    #[test]
    fn ispe_scan_reads_declared_size() {
        let mut d = vec![0u8; 8];
        d.extend_from_slice(&20u32.to_be_bytes());
        d.extend_from_slice(b"ispe");
        d.extend_from_slice(&[0, 0, 0, 0]);
        d.extend_from_slice(&640u32.to_be_bytes());
        d.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(declared_size(&d), Some((640, 480)));
        assert_eq!(declared_size(b"short"), None);
    }
}
