//! JPEG XL decoding through the pure-Rust `jxl-oxide` decoder.
//!
//! The first frame is shown (animated JPEG XL is not played back). CMYK images are
//! rejected. Output is converted to sRGB, EXIF-style orientation is applied by the decoder.

use super::read_file;
use crate::errors::{AppError, Result};
use crate::viewer::decode::{DecodeLimits, Frame, ImageDecoderBackend, ImageProbe};
use image::{ImageFormat, Rgba, RgbaImage};
use jxl_oxide::{AllocTracker, EnumColourEncoding, JxlImage, PixelFormat, RenderingIntent};
use std::path::Path;
use std::sync::Arc;

pub struct JxlBackend;

const CONTAINER_SIG: [u8; 12] = [
    0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];

/// Bare codestream (`FF 0A`) or ISO-BMFF container signature.
pub fn is_jxl(head: &[u8]) -> bool {
    head.starts_with(&[0xFF, 0x0A]) || head.starts_with(&CONTAINER_SIG)
}

impl ImageDecoderBackend for JxlBackend {
    fn name(&self) -> &'static str {
        "JPEG XL (jxl-oxide)"
    }

    fn can_decode(&self, _path: &Path, _format: Option<ImageFormat>, head: &[u8]) -> bool {
        is_jxl(head)
    }

    fn decode(
        &self,
        path: &Path,
        _format: Option<ImageFormat>,
        limits: &DecodeLimits,
        _first_frame_only: bool,
    ) -> Result<(ImageProbe, Vec<Frame>)> {
        let data = read_file(path)?;
        let tracker = AllocTracker::with_limit(limits.max_alloc as usize);
        let mut image = JxlImage::builder()
            .alloc_tracker(tracker)
            .read(std::io::Cursor::new(&data))
            .map_err(|e| AppError::Invalid(format!("JPEG XL: {e}")))?;
        drop(data);
        limits.check_dimensions(image.width(), image.height())?;

        let format = image.pixel_format();
        if matches!(format, PixelFormat::Cmyk | PixelFormat::Cmyka) {
            return Err(AppError::Unsupported("jxl (CMYK)".into()));
        }
        // Everything is shown as sRGB (grayscale images are converted to RGB by the decoder).
        let mut request = EnumColourEncoding::srgb(RenderingIntent::Relative);
        if matches!(format, PixelFormat::Gray | PixelFormat::Graya) {
            request = EnumColourEncoding::gray_srgb(RenderingIntent::Relative);
        }
        image.request_color_encoding(request);

        let has_alpha = matches!(format, PixelFormat::Rgba | PixelFormat::Graya);
        let bits = image.image_header().metadata.bit_depth.bits_per_sample() as u16;
        let render = image
            .render_frame(0)
            .map_err(|e| AppError::Invalid(format!("JPEG XL: {e}")))?;
        let mut stream = render.stream();
        let (w, h, ch) = (
            stream.width() as usize,
            stream.height() as usize,
            stream.channels() as usize,
        );
        limits.check_dimensions(w as u32, h as u32)?;
        if !(1..=4).contains(&ch) {
            return Err(AppError::Unsupported("jxl (channel layout)".into()));
        }
        if (w as u64) * (h as u64) * ch as u64 > limits.max_alloc {
            return Err(AppError::TooLarge(
                "JPEG XL image needs too much memory".into(),
            ));
        }
        let mut buf = vec![0u8; w * h * ch];
        stream.write_to_buffer(&mut buf);

        let mut out = RgbaImage::new(w as u32, h as u32);
        for (dst, src) in out.pixels_mut().zip(buf.chunks_exact(ch)) {
            *dst = match ch {
                1 => Rgba([src[0], src[0], src[0], 255]),
                2 => Rgba([src[0], src[0], src[0], src[1]]),
                3 => Rgba([src[0], src[1], src[2], 255]),
                _ => Rgba([src[0], src[1], src[2], src[3]]),
            };
        }
        let probe = ImageProbe {
            format: None,
            format_label: Some("JPEG XL"),
            stored_width: out.width(),
            stored_height: out.height(),
            color_type: match format {
                PixelFormat::Gray => "Gray",
                PixelFormat::Graya => "GrayAlpha",
                PixelFormat::Rgb => "RGB",
                _ => "RGBA",
            }
            .to_string(),
            bits_per_channel: bits,
            channels: ch as u8,
            has_alpha,
            orientation_applied: 1,
            ..Default::default()
        };
        Ok((
            probe,
            vec![Frame {
                image: Arc::new(out),
                delay_ms: 0,
            }],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_detection() {
        assert!(is_jxl(&[0xFF, 0x0A, 1, 2]));
        assert!(is_jxl(&CONTAINER_SIG));
        assert!(!is_jxl(&[0xFF, 0xD8, 0xFF]));
        assert!(!is_jxl(b""));
    }
}
