//! AVIF, JPEG XL and NEF through the public loading API.

use image::{ImageEncoder, Rgba, RgbaImage};
use open_photosvz::viewer::decode::{DecodeLimits, is_planned_path, is_supported_path, load_image};
use std::path::Path;
use zune_core::bit_depth::BitDepth;
use zune_core::colorspace::ColorSpace;
use zune_core::options::EncoderOptions;
use zune_jpegxl::JxlSimpleEncoder;

fn pattern(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([
            (x * 255 / w) as u8,
            (y * 255 / h) as u8,
            ((x + y) % 256) as u8,
            255,
        ])
    })
}

fn write_jxl(path: &Path, img: &RgbaImage, with_alpha: bool) {
    let (w, h) = (img.width() as usize, img.height() as usize);
    let (cs, px): (ColorSpace, Vec<u8>) = if with_alpha {
        (ColorSpace::RGBA, img.as_raw().clone())
    } else {
        (
            ColorSpace::RGB,
            img.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect(),
        )
    };
    let opts = EncoderOptions::new(w, h, cs, BitDepth::Eight);
    let mut out = Vec::new();
    JxlSimpleEncoder::new(&px, opts).encode(&mut out).unwrap();
    std::fs::write(path, out).unwrap();
}

#[test]
fn jpeg_xl_rgb_is_decoded_losslessly() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.jxl");
    let src = pattern(37, 23);
    write_jxl(&p, &src, false);
    assert!(is_supported_path(&p));
    let img = load_image(&p, &DecodeLimits::default(), 4096).unwrap();
    assert_eq!((img.width, img.height), (37, 23));
    assert_eq!(img.probe.format_label, Some("JPEG XL"));
    assert!(!img.probe.has_alpha);
    assert_eq!(img.first().as_raw(), src.as_raw());
}

#[test]
fn jpeg_xl_alpha_is_preserved() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("alpha.jxl");
    let mut src = pattern(16, 16);
    for (i, px) in src.pixels_mut().enumerate() {
        px[3] = (i * 255 / 255) as u8;
    }
    write_jxl(&p, &src, true);
    let img = load_image(&p, &DecodeLimits::default(), 4096).unwrap();
    assert!(img.probe.has_alpha);
    assert_eq!(img.first().as_raw(), src.as_raw());
}

#[test]
fn jpeg_xl_respects_limits_and_survives_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("big.jxl");
    write_jxl(&p, &pattern(64, 64), false);
    let tight = DecodeLimits {
        max_dimension: 32,
        ..DecodeLimits::default()
    };
    assert!(load_image(&p, &tight, 4096).is_err());

    let mut bytes = std::fs::read(&p).unwrap();
    bytes.truncate(bytes.len() / 2);
    let cut = dir.path().join("cut.jxl");
    std::fs::write(&cut, &bytes).unwrap();
    assert!(load_image(&cut, &DecodeLimits::default(), 4096).is_err());

    let junk = dir.path().join("junk.jxl");
    std::fs::write(&junk, [0xFF, 0x0A, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]).unwrap();
    assert!(load_image(&junk, &DecodeLimits::default(), 4096).is_err());
}

fn write_avif(path: &Path, img: &RgbaImage) {
    let f = std::fs::File::create(path).unwrap();
    image::codecs::avif::AvifEncoder::new_with_speed_quality(f, 10, 90)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
}

#[test]
fn avif_round_trip_is_close_and_keeps_alpha() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.avif");
    let mut src = pattern(64, 48);
    for (i, px) in src.pixels_mut().enumerate() {
        px[3] = if i % 64 < 32 { 255 } else { 128 };
    }
    write_avif(&p, &src);
    assert!(is_supported_path(&p));
    assert!(!is_planned_path(&p));
    let img = load_image(&p, &DecodeLimits::default(), 4096).unwrap();
    assert_eq!((img.width, img.height), (64, 48));
    assert_eq!(img.probe.format_label, Some("AVIF"));
    assert!(img.probe.has_alpha);
    // lossy: compare colour of opaque pixels loosely
    let out = img.first();
    let mut err = 0u64;
    let mut n = 0u64;
    for (a, b) in src.pixels().zip(out.pixels()) {
        if a[3] == 255 {
            for c in 0..3 {
                err += (a[c] as i32 - b[c] as i32).unsigned_abs() as u64;
                n += 1;
            }
        }
    }
    assert!(
        (err as f64 / n as f64) < 12.0,
        "mean error {}",
        err as f64 / n as f64
    );
    let alpha_lo = out.pixels().filter(|p| p[3] < 200).count();
    assert!(alpha_lo > 500, "alpha channel lost");
}

#[test]
fn avif_corrupt_and_oversized_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("b.avif");
    write_avif(&p, &pattern(40, 40));
    let tight = DecodeLimits {
        max_dimension: 16,
        ..DecodeLimits::default()
    };
    assert!(load_image(&p, &tight, 4096).is_err());

    let mut bytes = std::fs::read(&p).unwrap();
    bytes.truncate(bytes.len() * 2 / 3);
    let cut = dir.path().join("cut.avif");
    std::fs::write(&cut, bytes).unwrap();
    assert!(load_image(&cut, &DecodeLimits::default(), 4096).is_err());

    let junk = dir.path().join("junk.avif");
    std::fs::write(&junk, b"\0\0\0\x18ftypavif\0\0\0\0mif1avif garbage").unwrap();
    assert!(load_image(&junk, &DecodeLimits::default(), 4096).is_err());
}

#[test]
fn nef_without_preview_or_with_garbage_errors_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.nef");
    std::fs::write(&p, b"II*\0\x08\0\0\0\0\0\0\0\0\0").unwrap();
    assert!(is_supported_path(&p));
    assert!(load_image(&p, &DecodeLimits::default(), 4096).is_err());
    std::fs::write(&p, b"definitely not a tiff").unwrap();
    assert!(load_image(&p, &DecodeLimits::default(), 4096).is_err());
}
