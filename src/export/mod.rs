//! Image encoding and saving.
//!
//! Supported export formats: JPEG, PNG, WebP (lossless only), BMP, TIFF, QOI.
//! Metadata can be preserved for JPEG and PNG output (EXIF only); every other
//! format is written without metadata.

pub mod exif_embed;

use crate::errors::{AppError, Result};
use image::codecs::bmp::BmpEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::qoi::QoiEncoder;
use image::codecs::tiff::TiffEncoder;
use image::codecs::webp::WebPEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbImage, RgbaImage};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Jpeg,
    #[default]
    Png,
    WebP,
    Bmp,
    Tiff,
    Qoi,
}

impl ExportFormat {
    pub const ALL: [ExportFormat; 6] = [
        ExportFormat::Jpeg,
        ExportFormat::Png,
        ExportFormat::WebP,
        ExportFormat::Bmp,
        ExportFormat::Tiff,
        ExportFormat::Qoi,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ExportFormat::Jpeg => "JPEG",
            ExportFormat::Png => "PNG",
            ExportFormat::WebP => "WebP",
            ExportFormat::Bmp => "BMP",
            ExportFormat::Tiff => "TIFF",
            ExportFormat::Qoi => "QOI",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Jpeg => "jpg",
            ExportFormat::Png => "png",
            ExportFormat::WebP => "webp",
            ExportFormat::Bmp => "bmp",
            ExportFormat::Tiff => "tiff",
            ExportFormat::Qoi => "qoi",
        }
    }

    pub fn from_extension(ext: &str) -> Option<ExportFormat> {
        match ext.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" | "jpe" | "jfif" => Some(ExportFormat::Jpeg),
            "png" => Some(ExportFormat::Png),
            "webp" => Some(ExportFormat::WebP),
            "bmp" => Some(ExportFormat::Bmp),
            "tif" | "tiff" => Some(ExportFormat::Tiff),
            "qoi" => Some(ExportFormat::Qoi),
            _ => None,
        }
    }

    pub fn supports_alpha(self) -> bool {
        !matches!(self, ExportFormat::Jpeg)
    }

    /// Whether this tool can embed the source EXIF block in the output.
    pub fn supports_metadata(self) -> bool {
        matches!(self, ExportFormat::Jpeg | ExportFormat::Png)
    }

    pub fn has_quality(self) -> bool {
        matches!(self, ExportFormat::Jpeg)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PngCompression {
    Fast,
    #[default]
    Default,
    Best,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportOptions {
    pub format: ExportFormat,
    /// JPEG quality 1..=100.
    pub jpeg_quality: u8,
    pub png_compression: PngCompression,
    /// Remove metadata (privacy). When `false`, EXIF is preserved where supported.
    pub strip_metadata: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Png,
            jpeg_quality: 90,
            png_compression: PngCompression::Default,
            strip_metadata: false,
        }
    }
}

/// Conditions the user should be told about before exporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportWarning {
    /// The source is animated; only one frame is exported.
    AnimatedToStatic,
    /// Transparency would be lost (flattened onto white).
    TransparencyLost,
    /// The user asked to keep metadata but this format cannot carry it.
    MetadataNotSupported,
    /// The source has no EXIF to preserve (informational).
    NoMetadataInSource,
}

pub fn warnings(
    opts: &ExportOptions,
    image_has_alpha: bool,
    source_animated: bool,
    source_has_exif: bool,
) -> Vec<ExportWarning> {
    let mut w = Vec::new();
    if source_animated {
        w.push(ExportWarning::AnimatedToStatic);
    }
    if image_has_alpha && !opts.format.supports_alpha() {
        w.push(ExportWarning::TransparencyLost);
    }
    if !opts.strip_metadata && source_has_exif && !opts.format.supports_metadata() {
        w.push(ExportWarning::MetadataNotSupported);
    }
    w
}

/// `true` when at least one pixel is not fully opaque.
pub fn has_transparency(img: &RgbaImage) -> bool {
    img.as_raw().chunks_exact(4).any(|p| p[3] != 255)
}

/// Composites onto a white background (used for JPEG).
pub fn flatten_on_white(img: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(img.width(), img.height());
    for (src, dst) in img.pixels().zip(out.pixels_mut()) {
        let a = src[3] as u32;
        let blend = |c: u8| -> u8 { ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8 };
        dst.0 = [blend(src[0]), blend(src[1]), blend(src[2])];
    }
    out
}

fn drop_alpha(img: &RgbaImage) -> RgbImage {
    let mut out = RgbImage::new(img.width(), img.height());
    for (src, dst) in img.pixels().zip(out.pixels_mut()) {
        dst.0 = [src[0], src[1], src[2]];
    }
    out
}

/// Encodes `img` into memory. `source_exif` is the raw TIFF-structured EXIF block of the
/// original file, embedded when `!opts.strip_metadata` and the format supports it.
pub fn encode(
    img: &RgbaImage,
    opts: &ExportOptions,
    source_exif: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err(AppError::Invalid("image has no pixels".into()));
    }
    let transparent = has_transparency(img);
    let mut buf = Cursor::new(Vec::<u8>::new());

    match opts.format {
        ExportFormat::Jpeg => {
            let rgb = if transparent {
                flatten_on_white(img)
            } else {
                drop_alpha(img)
            };
            JpegEncoder::new_with_quality(&mut buf, opts.jpeg_quality.clamp(1, 100)).write_image(
                rgb.as_raw(),
                w,
                h,
                ExtendedColorType::Rgb8,
            )?;
        }
        ExportFormat::Png => {
            let level = match opts.png_compression {
                PngCompression::Fast => CompressionType::Fast,
                PngCompression::Default => CompressionType::Default,
                PngCompression::Best => CompressionType::Best,
            };
            let enc = PngEncoder::new_with_quality(&mut buf, level, FilterType::Adaptive);
            if transparent {
                enc.write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            } else {
                enc.write_image(drop_alpha(img).as_raw(), w, h, ExtendedColorType::Rgb8)?;
            }
        }
        ExportFormat::WebP => {
            // The pure-Rust encoder only supports lossless WebP.
            WebPEncoder::new_lossless(&mut buf).write_image(
                img.as_raw(),
                w,
                h,
                ExtendedColorType::Rgba8,
            )?;
        }
        ExportFormat::Bmp => {
            let enc = BmpEncoder::new(&mut buf);
            if transparent {
                enc.write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            } else {
                enc.write_image(drop_alpha(img).as_raw(), w, h, ExtendedColorType::Rgb8)?;
            }
        }
        ExportFormat::Tiff => {
            let enc = TiffEncoder::new(&mut buf);
            if transparent {
                enc.write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            } else {
                enc.write_image(drop_alpha(img).as_raw(), w, h, ExtendedColorType::Rgb8)?;
            }
        }
        ExportFormat::Qoi => {
            let enc = QoiEncoder::new(&mut buf);
            if transparent {
                enc.write_image(img.as_raw(), w, h, ExtendedColorType::Rgba8)?;
            } else {
                enc.write_image(drop_alpha(img).as_raw(), w, h, ExtendedColorType::Rgb8)?;
            }
        }
    }

    let mut bytes = buf.into_inner();
    if !opts.strip_metadata {
        if let Some(exif) = source_exif {
            // Pixels are already upright (EXIF orientation was applied on load), so the
            // embedded copy must say "normal" or viewers would rotate the image twice.
            let mut exif = exif.to_vec();
            exif_embed::reset_orientation(&mut exif);
            match opts.format {
                ExportFormat::Jpeg => {
                    if let Some(with) = exif_embed::insert_into_jpeg(&bytes, &exif) {
                        bytes = with;
                    }
                }
                ExportFormat::Png => {
                    if let Some(with) = exif_embed::insert_into_png(&bytes, &exif) {
                        bytes = with;
                    }
                }
                _ => {}
            }
        }
    }
    Ok(bytes)
}

/// Writes `bytes` to `path` atomically (temporary file in the same folder, then rename).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| AppError::Invalid("path has no file name".into()))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".opvz-tmp");
    let tmp = dir.join(tmp_name);
    std::fs::write(&tmp, bytes)?;
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Encodes and writes in one step. Returns the number of bytes written.
pub fn save(
    path: &Path,
    img: &RgbaImage,
    opts: &ExportOptions,
    source_exif: Option<&[u8]>,
) -> Result<usize> {
    let bytes = encode(img, opts, source_exif)?;
    write_atomic(path, &bytes)?;
    Ok(bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn sample(alpha: u8) -> RgbaImage {
        RgbaImage::from_fn(32, 24, |x, y| {
            Rgba([(x * 8) as u8, (y * 10) as u8, 128, alpha])
        })
    }

    #[test]
    fn every_format_roundtrips_dimensions() {
        let img = sample(255);
        for fmt in ExportFormat::ALL {
            let opts = ExportOptions {
                format: fmt,
                ..Default::default()
            };
            let bytes = encode(&img, &opts, None).unwrap_or_else(|e| panic!("{fmt:?}: {e}"));
            let back =
                image::load_from_memory(&bytes).unwrap_or_else(|e| panic!("{fmt:?} decode: {e}"));
            assert_eq!((back.width(), back.height()), (32, 24), "{fmt:?}");
        }
    }

    #[test]
    fn lossless_formats_preserve_pixels_and_alpha() {
        let img = sample(100);
        for fmt in [
            ExportFormat::Png,
            ExportFormat::WebP,
            ExportFormat::Tiff,
            ExportFormat::Qoi,
            ExportFormat::Bmp,
        ] {
            let opts = ExportOptions {
                format: fmt,
                ..Default::default()
            };
            let bytes = encode(&img, &opts, None).unwrap();
            let back = image::load_from_memory(&bytes).unwrap().to_rgba8();
            assert_eq!(back.as_raw(), img.as_raw(), "{fmt:?} must be lossless");
        }
    }

    #[test]
    fn jpeg_quality_changes_size() {
        let img = RgbaImage::from_fn(128, 128, |x, y| {
            Rgba([((x * 3) ^ (y * 5)) as u8, (x * y) as u8, (x + y) as u8, 255])
        });
        let low = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                jpeg_quality: 20,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        let high = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                jpeg_quality: 95,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        assert!(high.len() > low.len());
    }

    #[test]
    fn png_compression_levels_all_decode() {
        let img = sample(255);
        for c in [
            PngCompression::Fast,
            PngCompression::Default,
            PngCompression::Best,
        ] {
            let bytes = encode(
                &img,
                &ExportOptions {
                    png_compression: c,
                    ..Default::default()
                },
                None,
            )
            .unwrap();
            assert_eq!(
                image::load_from_memory(&bytes).unwrap().to_rgba8().as_raw(),
                img.as_raw()
            );
        }
    }

    #[test]
    fn jpeg_flattens_transparency_on_white() {
        let img = RgbaImage::from_pixel(16, 16, Rgba([0, 0, 0, 0]));
        let bytes = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                jpeg_quality: 100,
                ..Default::default()
            },
            None,
        )
        .unwrap();
        let back = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert!(back.get_pixel(8, 8)[0] > 245);
    }

    #[test]
    fn warnings_are_reported() {
        let jpeg = ExportOptions {
            format: ExportFormat::Jpeg,
            ..Default::default()
        };
        let w = warnings(&jpeg, true, true, false);
        assert!(w.contains(&ExportWarning::AnimatedToStatic));
        assert!(w.contains(&ExportWarning::TransparencyLost));
        let bmp = ExportOptions {
            format: ExportFormat::Bmp,
            ..Default::default()
        };
        assert!(warnings(&bmp, false, false, true).contains(&ExportWarning::MetadataNotSupported));
        let stripped = ExportOptions {
            format: ExportFormat::Bmp,
            strip_metadata: true,
            ..Default::default()
        };
        assert!(warnings(&stripped, false, false, true).is_empty());
    }

    #[test]
    fn atomic_write_replaces_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.bin");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp files left behind"
        );
    }

    #[test]
    fn format_helpers() {
        assert_eq!(
            ExportFormat::from_extension("JPEG"),
            Some(ExportFormat::Jpeg)
        );
        assert_eq!(ExportFormat::from_extension("gif"), None);
        assert!(!ExportFormat::Jpeg.supports_alpha());
    }
}
