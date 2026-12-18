//! Safe, extensible image decoding.
//!
//! Safety measures:
//! * file-size, dimension, pixel-count and allocation limits are checked *before* pixels are decoded,
//! * decoders run with `image::Limits`,
//! * animated images are capped in frame count and total memory,
//! * decoder panics (malformed files) are caught and reported as errors.
//!
//! Extensibility: every format goes through [`ImageDecoderBackend`]. Future formats
//! (HEIC/HEIF, SVG, full RAW development) can be added by implementing the trait and
//! registering it in [`backends`] - no UI code needs to change.

use crate::errors::{AppError, Result};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, RgbaImage};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// File extensions the viewer can open.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "gif", "webp", "tif", "tiff", "ico", "pnm",
    "pbm", "pgm", "ppm", "pam", "tga", "qoi", "avif", "jxl", "nef",
];

/// Formats planned for the future; documented, but *not* decodable yet.
pub const PLANNED_EXTENSIONS: &[&str] = &[
    "heic", "heif", "svg", "svgz", "cr2", "cr3", "arw", "dng", "orf", "rw2",
];

pub fn is_supported_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn is_planned_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| PLANNED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct DecodeLimits {
    pub max_file_bytes: u64,
    pub max_dimension: u32,
    pub max_pixels: u64,
    pub max_alloc: u64,
    pub max_frames: usize,
    pub max_animation_bytes: u64,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1 << 30,     // 1 GiB
            max_dimension: 32_768,       // per side
            max_pixels: 256 * 1_000_000, // 256 MP (1 GB as RGBA8)
            max_alloc: 2 << 30,          // 2 GiB decoder allocations
            max_frames: 4_000,
            max_animation_bytes: 768 << 20, // 768 MiB of decoded frames
        }
    }
}

impl DecodeLimits {
    fn image_limits(&self) -> image::Limits {
        let mut l = image::Limits::default();
        l.max_image_width = Some(self.max_dimension);
        l.max_image_height = Some(self.max_dimension);
        l.max_alloc = Some(self.max_alloc);
        l
    }

    pub fn check_dimensions(&self, w: u32, h: u32) -> Result<()> {
        if w == 0 || h == 0 {
            return Err(AppError::Invalid("image has zero size".into()));
        }
        if w > self.max_dimension
            || h > self.max_dimension
            || (w as u64) * (h as u64) > self.max_pixels
        {
            return Err(AppError::DimensionsTooLarge {
                width: w,
                height: h,
            });
        }
        Ok(())
    }
}

/// Facts learned cheaply from the decoder header.
#[derive(Clone, Debug, Default)]
pub struct ImageProbe {
    pub format: Option<ImageFormat>,
    /// Human-readable format name for formats the `image` crate does not know (JPEG XL, NEF ...).
    pub format_label: Option<&'static str>,
    /// Dimensions as stored in the file (before EXIF orientation is applied).
    pub stored_width: u32,
    pub stored_height: u32,
    pub color_type: String,
    pub bits_per_channel: u16,
    pub channels: u8,
    pub has_alpha: bool,
    pub icc_profile_len: Option<usize>,
    /// Colour space and description read from the ICC header, e.g. `RGB - sRGB IEC61966-2.1`.
    pub icc_summary: Option<String>,
    /// EXIF orientation 1..=8 that was applied to the pixels (1 = none).
    pub orientation_applied: u8,
}

#[derive(Clone)]
pub struct Frame {
    pub image: Arc<RgbaImage>,
    pub delay_ms: u32,
}

pub struct LoadedImage {
    pub path: PathBuf,
    pub file_size: u64,
    pub probe: ImageProbe,
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Frame>,
    /// Down-scaled copies of frame 0 (`levels[0]` is the full image); empty for animations.
    pub levels: Vec<Arc<RgbaImage>>,
}

impl LoadedImage {
    pub fn is_animated(&self) -> bool {
        self.frames.len() > 1
    }

    pub fn total_duration_ms(&self) -> u64 {
        self.frames.iter().map(|f| f.delay_ms as u64).sum()
    }

    pub fn first(&self) -> &Arc<RgbaImage> {
        &self.frames[0].image
    }

    /// Approximate memory held by decoded pixels.
    pub fn approx_bytes(&self) -> u64 {
        let frames: u64 = self
            .frames
            .iter()
            .map(|f| f.image.as_raw().len() as u64)
            .sum();
        let levels: u64 = self
            .levels
            .iter()
            .skip(1)
            .map(|l| l.as_raw().len() as u64)
            .sum();
        frames + levels
    }
}

fn orientation_number(o: Orientation) -> u8 {
    match o {
        Orientation::NoTransforms => 1,
        Orientation::FlipHorizontal => 2,
        Orientation::Rotate180 => 3,
        Orientation::FlipVertical => 4,
        Orientation::Rotate90FlipH => 5,
        Orientation::Rotate90 => 6,
        Orientation::Rotate270FlipH => 7,
        Orientation::Rotate270 => 8,
    }
}

/// Pluggable decoder for one family of formats.
pub trait ImageDecoderBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn can_decode(&self, path: &Path, format: Option<ImageFormat>, head: &[u8]) -> bool;
    /// Decodes every frame (a still image has exactly one).
    fn decode(
        &self,
        path: &Path,
        format: Option<ImageFormat>,
        limits: &DecodeLimits,
        first_frame_only: bool,
    ) -> Result<(ImageProbe, Vec<Frame>)>;
}

struct RasterBackend;

fn open_reader(path: &Path) -> Result<BufReader<File>> {
    Ok(BufReader::new(File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound(path.to_path_buf())
        } else {
            AppError::Io(e)
        }
    })?))
}

fn color_has_alpha(ct: image::ExtendedColorType) -> bool {
    use image::ExtendedColorType as C;
    matches!(
        ct,
        C::A8
            | C::La1
            | C::Rgba1
            | C::La2
            | C::Rgba2
            | C::La4
            | C::Rgba4
            | C::La8
            | C::Rgba8
            | C::La16
            | C::Rgba16
            | C::Bgra8
            | C::Rgba32F
    )
}

fn probe_from_decoder<D: ImageDecoder>(
    dec: &mut D,
    format: Option<ImageFormat>,
    orientation: Orientation,
) -> ImageProbe {
    let (w, h) = dec.dimensions();
    let ct = dec.original_color_type();
    let channels = ct.channel_count().max(1);
    let icc = dec.icc_profile().ok().flatten();
    ImageProbe {
        format,
        format_label: None,
        stored_width: w,
        stored_height: h,
        color_type: format!("{ct:?}"),
        bits_per_channel: ct.bits_per_pixel() / channels as u16,
        channels,
        has_alpha: color_has_alpha(ct),
        icc_profile_len: icc.as_ref().map(|p| p.len()),
        icc_summary: icc.as_deref().and_then(crate::metadata::icc::summarize),
        orientation_applied: orientation_number(orientation),
    }
}

pub(crate) fn to_rgba(mut img: DynamicImage, orientation: Orientation) -> RgbaImage {
    img.apply_orientation(orientation);
    img.into_rgba8()
}

fn collect_frames<'a, D: AnimationDecoder<'a>>(
    dec: D,
    limits: &DecodeLimits,
    first_only: bool,
) -> Result<Vec<Frame>> {
    let mut frames = Vec::new();
    let mut bytes = 0u64;
    for frame in dec.into_frames() {
        let frame = frame?;
        let (num, den) = frame.delay().numer_denom_ms();
        let delay_ms = num.checked_div(den).unwrap_or(100);
        let buf = frame.into_buffer();
        bytes += buf.as_raw().len() as u64;
        if bytes > limits.max_animation_bytes {
            return Err(AppError::TooLarge("animation needs too much memory".into()));
        }
        frames.push(Frame {
            image: Arc::new(buf),
            delay_ms,
        });
        if first_only || frames.len() >= limits.max_frames {
            break;
        }
    }
    if frames.is_empty() {
        return Err(AppError::Invalid("animation contains no frames".into()));
    }
    Ok(frames)
}

impl ImageDecoderBackend for RasterBackend {
    fn name(&self) -> &'static str {
        "raster (image crate)"
    }

    fn can_decode(&self, _path: &Path, format: Option<ImageFormat>, _head: &[u8]) -> bool {
        matches!(
            format,
            Some(
                ImageFormat::Jpeg
                    | ImageFormat::Png
                    | ImageFormat::Bmp
                    | ImageFormat::Gif
                    | ImageFormat::WebP
                    | ImageFormat::Tiff
                    | ImageFormat::Ico
                    | ImageFormat::Pnm
                    | ImageFormat::Tga
                    | ImageFormat::Qoi
            )
        )
    }

    fn decode(
        &self,
        path: &Path,
        format: Option<ImageFormat>,
        limits: &DecodeLimits,
        first_frame_only: bool,
    ) -> Result<(ImageProbe, Vec<Frame>)> {
        let reader = open_reader(path)?;
        let il = limits.image_limits();
        match format {
            Some(ImageFormat::Gif) => {
                let mut dec = image::codecs::gif::GifDecoder::new(reader)?;
                limits.check_dimensions(dec.dimensions().0, dec.dimensions().1)?;
                dec.set_limits(il)?;
                let mut probe = probe_from_decoder(&mut dec, format, Orientation::NoTransforms);
                probe.has_alpha = true;
                let frames = collect_frames(dec, limits, first_frame_only)?;
                Ok((probe, frames))
            }
            Some(ImageFormat::WebP) => {
                let mut dec = image::codecs::webp::WebPDecoder::new(reader)?;
                limits.check_dimensions(dec.dimensions().0, dec.dimensions().1)?;
                dec.set_limits(il)?;
                let orientation = dec.orientation().unwrap_or(Orientation::NoTransforms);
                let probe = probe_from_decoder(&mut dec, format, orientation);
                if dec.has_animation() {
                    let frames = collect_frames(dec, limits, first_frame_only)?;
                    Ok((probe, frames))
                } else {
                    let img = DynamicImage::from_decoder(dec)?;
                    Ok((
                        probe,
                        vec![Frame {
                            image: Arc::new(to_rgba(img, orientation)),
                            delay_ms: 0,
                        }],
                    ))
                }
            }
            _ => {
                let mut r = image::ImageReader::new(reader);
                if let Some(f) = format {
                    r.set_format(f);
                }
                let mut dec = r.into_decoder()?;
                limits.check_dimensions(dec.dimensions().0, dec.dimensions().1)?;
                dec.set_limits(il)?;
                let orientation = dec.orientation().unwrap_or(Orientation::NoTransforms);
                let probe = probe_from_decoder(&mut dec, format, orientation);
                let img = DynamicImage::from_decoder(dec)?;
                Ok((
                    probe,
                    vec![Frame {
                        image: Arc::new(to_rgba(img, orientation)),
                        delay_ms: 0,
                    }],
                ))
            }
        }
    }
}

/// Decodes an in-memory, already-encoded still image (used for previews embedded in RAW files).
/// `fallback_orientation` is used when the encoded image carries no orientation of its own.
pub(crate) fn decode_encoded_still(
    bytes: &[u8],
    format: Option<ImageFormat>,
    limits: &DecodeLimits,
    fallback_orientation: Orientation,
) -> Result<(ImageProbe, RgbaImage)> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes));
    match format {
        Some(f) => r.set_format(f),
        None => r = r.with_guessed_format()?,
    }
    let mut dec = r.into_decoder()?;
    limits.check_dimensions(dec.dimensions().0, dec.dimensions().1)?;
    dec.set_limits(limits.image_limits())?;
    let own = dec.orientation().unwrap_or(Orientation::NoTransforms);
    let orientation = if own == Orientation::NoTransforms {
        fallback_orientation
    } else {
        own
    };
    let probe = probe_from_decoder(&mut dec, format, orientation);
    let img = DynamicImage::from_decoder(dec)?;
    Ok((probe, to_rgba(img, orientation)))
}

/// Registered decoder backends, tried in order.
pub fn backends() -> &'static [&'static dyn ImageDecoderBackend] {
    use super::codecs::{avif::AvifBackend, jxl::JxlBackend, nef::NefBackend};
    static NEF: NefBackend = NefBackend;
    static AVIF: AvifBackend = AvifBackend;
    static JXL: JxlBackend = JxlBackend;
    static RASTER: RasterBackend = RasterBackend;
    // NEF first: a NEF is a TIFF and would otherwise be taken by the raster backend.
    static LIST: [&dyn ImageDecoderBackend; 4] = [&NEF, &AVIF, &JXL, &RASTER];
    &LIST
}

fn sniff(path: &Path) -> Result<(Option<ImageFormat>, Vec<u8>)> {
    let mut f = File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound(path.to_path_buf())
        } else {
            AppError::Io(e)
        }
    })?;
    let mut head = vec![0u8; 64];
    let n = f.read(&mut head)?;
    head.truncate(n);
    let by_content = image::guess_format(&head).ok();
    // TGA, ICO-less and PNM variants have no reliable magic: use the extension as a fallback.
    let format = by_content.or_else(|| ImageFormat::from_path(path).ok());
    Ok((format, head))
}

/// Decodes `path` fully (all animation frames) and builds mip levels for stills.
/// `max_texture_side` is the largest texture the GPU accepts; levels are produced so
/// that at least one fits.
pub fn load_image(
    path: &Path,
    limits: &DecodeLimits,
    max_texture_side: u32,
) -> Result<LoadedImage> {
    guarded(|| load_image_inner(path, limits, max_texture_side, false))
}

/// Decodes only the first frame (cheap path for thumbnails).
pub fn load_first_frame(path: &Path, limits: &DecodeLimits) -> Result<LoadedImage> {
    guarded(|| load_image_inner(path, limits, u32::MAX, true))
}

fn guarded<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(_) => Err(AppError::DecoderPanic),
    }
}

fn load_image_inner(
    path: &Path,
    limits: &DecodeLimits,
    max_texture_side: u32,
    first_only: bool,
) -> Result<LoadedImage> {
    let meta = std::fs::metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound(path.to_path_buf())
        } else {
            AppError::Io(e)
        }
    })?;
    if meta.len() > limits.max_file_bytes {
        return Err(AppError::FileTooLarge {
            size: meta.len(),
            limit: limits.max_file_bytes,
        });
    }
    if meta.len() == 0 {
        return Err(AppError::Invalid("file is empty".into()));
    }
    let (format, head) = sniff(path)?;
    let backend = backends()
        .iter()
        .find(|b| b.can_decode(path, format, &head))
        .ok_or_else(|| {
            AppError::Unsupported(
                path.extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("?")
                    .to_string(),
            )
        })?;
    let (probe, frames) = backend.decode(path, format, limits, first_only)?;
    let (w, h) = frames[0].image.dimensions();
    limits.check_dimensions(w, h)?;
    let levels = if frames.len() == 1 {
        build_levels(&frames[0].image, max_texture_side)
    } else {
        Vec::new()
    };
    Ok(LoadedImage {
        path: path.to_path_buf(),
        file_size: meta.len(),
        probe,
        width: w,
        height: h,
        frames,
        levels,
    })
}

/// Builds `[full, 1/2, 1/4, ...]` while the long side stays above 512 px (only when
/// the image is large enough to benefit, or too large for the GPU).
pub fn build_levels(full: &Arc<RgbaImage>, max_texture_side: u32) -> Vec<Arc<RgbaImage>> {
    let mut levels = vec![full.clone()];
    let long = full.width().max(full.height());
    if long <= 1536 && long <= max_texture_side {
        return levels;
    }
    let mut cur = full.clone();
    while cur.width().max(cur.height()) > 512 {
        let nw = (cur.width() / 2).max(1);
        let nh = (cur.height() / 2).max(1);
        let next = Arc::new(image::imageops::resize(
            &*cur,
            nw,
            nh,
            image::imageops::FilterType::Triangle,
        ));
        levels.push(next.clone());
        cur = next;
    }
    levels
}

/// Chooses the level with at least ~1 texel per screen pixel for the given on-screen scale.
pub fn pick_level(
    levels: &[Arc<RgbaImage>],
    full_width: u32,
    scale: f32,
    max_texture_side: u32,
) -> usize {
    let mut best = 0usize;
    if scale > 0.0 {
        // Level k is 2^k times smaller; keep texels >= screen pixels.
        let k = (1.0 / scale).log2().floor().max(0.0) as usize;
        best = k.min(levels.len().saturating_sub(1));
    }
    // Never exceed GPU texture size.
    while best + 1 < levels.len()
        && levels[best].width().max(levels[best].height()) > max_texture_side
    {
        best += 1;
    }
    let _ = full_width;
    best
}

/// A small thumbnail whose long side is `max_side`.
pub fn load_thumbnail(path: &Path, limits: &DecodeLimits, max_side: u32) -> Result<RgbaImage> {
    let loaded = load_first_frame(path, limits)?;
    let img = loaded.first();
    let (w, h) = img.dimensions();
    let scale = (max_side as f32 / w.max(h) as f32).min(1.0);
    let nw = ((w as f32 * scale).round() as u32).max(1);
    let nh = ((h as f32 * scale).round() as u32).max(1);
    if (nw, nh) == (w, h) {
        return Ok((**img).clone());
    }
    Ok(image::imageops::thumbnail(&**img, nw, nh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn write_png(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let p = dir.join(name);
        RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x % 256) as u8, (y % 256) as u8, 7, 255])
        })
        .save(&p)
        .unwrap();
        p
    }

    #[test]
    fn decodes_all_static_formats() {
        let dir = tempfile::tempdir().unwrap();
        let img = RgbaImage::from_fn(20, 10, |x, y| {
            Rgba([(x * 10) as u8, (y * 20) as u8, 50, 255])
        });
        for ext in [
            "png", "jpg", "bmp", "tif", "qoi", "webp", "tga", "gif", "ico",
        ] {
            let p = dir.path().join(format!("t.{ext}"));
            let r = if ext == "jpg" {
                image::DynamicImage::ImageRgba8(img.clone())
                    .to_rgb8()
                    .save(&p)
            } else if ext == "ico" {
                let small = RgbaImage::from_pixel(16, 16, Rgba([1, 2, 3, 255]));
                small.save(&p)
            } else {
                img.save(&p)
            };
            r.unwrap_or_else(|e| panic!("encode {ext}: {e}"));
            let loaded = load_image(&p, &DecodeLimits::default(), 8192)
                .unwrap_or_else(|e| panic!("decode {ext}: {e}"));
            assert!(loaded.width > 0 && loaded.height > 0, "{ext}");
            assert_eq!(loaded.frames.len(), 1, "{ext}");
        }
    }

    #[test]
    fn decodes_pnm() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t.ppm");
        std::fs::write(&p, b"P6\n2 1\n255\n\xff\x00\x00\x00\xff\x00").unwrap();
        let l = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        assert_eq!((l.width, l.height), (2, 1));
        assert_eq!(l.first().get_pixel(0, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn animated_gif_has_frames_and_delays() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.gif");
        {
            let f = File::create(&p).unwrap();
            let mut enc = image::codecs::gif::GifEncoder::new(f);
            for i in 0..3u8 {
                let buf = RgbaImage::from_pixel(8, 8, Rgba([i * 80, 0, 0, 255]));
                let frame =
                    image::Frame::from_parts(buf, 0, 0, image::Delay::from_numer_denom_ms(120, 1));
                enc.encode_frame(frame).unwrap();
            }
        }
        let l = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        assert!(l.is_animated());
        assert_eq!(l.frames.len(), 3);
        assert_eq!(l.frames[0].delay_ms, 120);
        assert_eq!(l.total_duration_ms(), 360);
        let first = load_first_frame(&p, &DecodeLimits::default()).unwrap();
        assert_eq!(first.frames.len(), 1);
    }

    #[test]
    fn exif_orientation_is_applied() {
        // Build a JPEG with Orientation=6 (rotate 90 CW): a 4x2 image must come out 2x4.
        let img = image::RgbImage::from_pixel(4, 2, image::Rgb([200, 100, 50]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&img)
            .unwrap();
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
        let with = crate::export::exif_embed::insert_into_jpeg(&jpeg, &tiff).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("o.jpg");
        std::fs::write(&p, with).unwrap();
        let l = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        assert_eq!((l.width, l.height), (2, 4));
        assert_eq!(l.probe.orientation_applied, 6);
        assert_eq!((l.probe.stored_width, l.probe.stored_height), (4, 2));
    }

    #[test]
    fn invalid_and_corrupted_files_error_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty.png");
        std::fs::write(&empty, b"").unwrap();
        assert!(load_image(&empty, &DecodeLimits::default(), 8192).is_err());

        let junk = dir.path().join("junk.png");
        std::fs::write(
            &junk,
            b"this is definitely not a png file at all, just text",
        )
        .unwrap();
        assert!(load_image(&junk, &DecodeLimits::default(), 8192).is_err());

        let good = write_png(dir.path(), "good.png", 64, 64);
        let bytes = std::fs::read(&good).unwrap();
        let trunc = dir.path().join("trunc.png");
        std::fs::write(&trunc, &bytes[..bytes.len() / 2]).unwrap();
        assert!(load_image(&trunc, &DecodeLimits::default(), 8192).is_err());

        // Random bit flips must never panic/abort the process.
        for i in 0..20usize {
            let mut b = bytes.clone();
            let n = b.len();
            b[(i * 37) % n] ^= 0xFF;
            b[(i * 91 + 13) % n] ^= 0x55;
            let p = dir.path().join(format!("flip{i}.png"));
            std::fs::write(&p, b).unwrap();
            let _ = load_image(&p, &DecodeLimits::default(), 8192);
        }

        assert!(matches!(
            load_image(
                &dir.path().join("missing.png"),
                &DecodeLimits::default(),
                8192
            ),
            Err(AppError::NotFound(_))
        ));
    }

    #[test]
    fn limits_reject_oversized_images_before_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_png(dir.path(), "big.png", 300, 200);
        let tight = DecodeLimits {
            max_dimension: 256,
            ..Default::default()
        };
        assert!(matches!(
            load_image(&p, &tight, 8192),
            Err(AppError::DimensionsTooLarge { .. })
        ));
        let tiny_file = DecodeLimits {
            max_file_bytes: 10,
            ..Default::default()
        };
        assert!(matches!(
            load_image(&p, &tiny_file, 8192),
            Err(AppError::FileTooLarge { .. })
        ));
        let few_pixels = DecodeLimits {
            max_pixels: 1000,
            ..Default::default()
        };
        assert!(load_image(&p, &few_pixels, 8192).is_err());
    }

    #[test]
    fn decompression_bomb_header_is_rejected() {
        // A PNG header claiming 60000x60000 pixels must be refused without allocating.
        let dir = tempfile::tempdir().unwrap();
        let good = write_png(dir.path(), "g.png", 8, 8);
        let mut b = std::fs::read(&good).unwrap();
        b[16..20].copy_from_slice(&60000u32.to_be_bytes());
        b[20..24].copy_from_slice(&60000u32.to_be_bytes());
        let p = dir.path().join("bomb.png");
        std::fs::write(&p, b).unwrap();
        assert!(load_image(&p, &DecodeLimits::default(), 8192).is_err());
    }

    #[test]
    fn mip_levels_and_level_picking() {
        let big = Arc::new(RgbaImage::from_pixel(4000, 3000, Rgba([9, 9, 9, 255])));
        let levels = build_levels(&big, 8192);
        assert!(levels.len() >= 3);
        assert_eq!(levels[1].width(), 2000);
        assert_eq!(pick_level(&levels, 4000, 1.0, 8192), 0);
        assert_eq!(pick_level(&levels, 4000, 0.3, 8192), 1);
        assert!(pick_level(&levels, 4000, 0.05, 8192) >= 3);
        // GPU limit forces a smaller level even at 100%.
        assert!(pick_level(&levels, 4000, 1.0, 2048) >= 1);
        let small = Arc::new(RgbaImage::new(100, 100));
        assert_eq!(build_levels(&small, 8192).len(), 1);
    }

    #[test]
    fn thumbnails_are_bounded() {
        let dir = tempfile::tempdir().unwrap();
        let p = write_png(dir.path(), "t.png", 400, 200);
        let t = load_thumbnail(&p, &DecodeLimits::default(), 100).unwrap();
        assert_eq!(t.dimensions(), (100, 50));
    }

    #[test]
    fn extension_helpers() {
        assert!(is_supported_path(Path::new("a/B.JPG")));
        assert!(!is_supported_path(Path::new("a/b.heic")));
        assert!(is_planned_path(Path::new("a/b.heic")));
    }
}
