//! End-to-end tests over the public API: decode -> edit -> export -> decode again.

use image::{Rgba, RgbaImage};
use open_photosvz::editor::adjust::Adjustments;
use open_photosvz::editor::crop::CropNorm;
use open_photosvz::editor::{EditState, ResizeFilter, ResizeSpec, render};
use open_photosvz::export::{ExportFormat, ExportOptions, PngCompression, encode, save};
use open_photosvz::gallery::scan_folder;
use open_photosvz::localization::Localizer;
use open_photosvz::metadata;
use open_photosvz::viewer::decode::{
    DecodeLimits, is_supported_path, load_first_frame, load_image,
};
use open_photosvz::viewer::transform::Dihedral;

fn gradient(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| {
        Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, 90, 255])
    })
}

fn opts(format: ExportFormat) -> ExportOptions {
    ExportOptions {
        format,
        jpeg_quality: 90,
        png_compression: PngCompression::Default,
        strip_metadata: true,
    }
}

#[test]
fn every_export_format_round_trips_through_the_decoder() {
    let dir = tempfile::tempdir().unwrap();
    let src = gradient(48, 32);
    for fmt in ExportFormat::ALL {
        let path = dir.path().join(format!("img.{}", fmt.extension()));
        let bytes = save(&path, &src, &opts(fmt), None).unwrap();
        assert!(bytes > 0, "{fmt:?} wrote nothing");
        assert!(is_supported_path(&path));
        let loaded = load_image(&path, &DecodeLimits::default(), 4096).unwrap();
        assert_eq!((loaded.width, loaded.height), (48, 32), "{fmt:?}");
        if matches!(
            fmt,
            ExportFormat::Png
                | ExportFormat::Bmp
                | ExportFormat::Tiff
                | ExportFormat::Qoi
                | ExportFormat::WebP
        ) {
            assert_eq!(
                loaded.first().as_raw(),
                src.as_raw(),
                "{fmt:?} must be lossless"
            );
        }
    }
}

#[test]
fn crop_resize_rotate_adjust_are_applied_in_order() {
    let src = gradient(100, 50);
    let state = EditState {
        transform: Dihedral::ROT_CW,
        crop: Some(CropNorm {
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 0.5,
        }),
        resize: Some(ResizeSpec {
            width: 20,
            height: 25,
            filter: ResizeFilter::Lanczos3,
        }),
        adjustments: Adjustments {
            brightness: 20.0,
            ..Adjustments::default()
        },
    };
    // 100x50 rotated -> 50x100, cropped to the top half -> 50x50, resized -> 20x25.
    let out = render(&src, &state, true);
    assert_eq!(out.dimensions(), (20, 25));
    let unresized = render(&src, &state, false);
    assert_eq!(unresized.dimensions(), (50, 50));
}

#[test]
fn brightness_and_contrast_change_pixels_and_identity_does_not() {
    let src = gradient(16, 16);
    let identity = render(&src, &EditState::default(), true);
    assert_eq!(identity.as_raw(), src.as_raw());

    let mut brighter = EditState::default();
    brighter.adjustments.brightness = 40.0;
    let b = render(&src, &brighter, true);
    assert!(b.get_pixel(8, 8)[0] > src.get_pixel(8, 8)[0]);

    let mut contrast = EditState::default();
    contrast.adjustments.contrast = 60.0;
    let c = render(&src, &contrast, true);
    assert_ne!(c.as_raw(), src.as_raw());
}

#[test]
fn edits_never_modify_the_original_file() {
    let dir = tempfile::tempdir().unwrap();
    let original = dir.path().join("photo.png");
    let src = gradient(30, 30);
    save(&original, &src, &opts(ExportFormat::Png), None).unwrap();
    let before = std::fs::read(&original).unwrap();

    let loaded = load_first_frame(&original, &DecodeLimits::default()).unwrap();
    let mut state = EditState::default();
    state.adjustments.invert = true;
    let edited = render(loaded.first(), &state, true);
    let copy = dir.path().join("photo-edited.jpg");
    save(&copy, &edited, &opts(ExportFormat::Jpeg), None).unwrap();

    assert_eq!(std::fs::read(&original).unwrap(), before);
    assert!(copy.exists());
}

#[test]
fn corrupt_and_empty_files_return_errors_instead_of_crashing() {
    let dir = tempfile::tempdir().unwrap();
    let limits = DecodeLimits::default();

    let empty = dir.path().join("empty.png");
    std::fs::write(&empty, b"").unwrap();
    assert!(load_image(&empty, &limits, 4096).is_err());

    let junk = dir.path().join("junk.jpg");
    std::fs::write(&junk, b"\xff\xd8\xff\xe0 this is not really a jpeg").unwrap();
    assert!(load_image(&junk, &limits, 4096).is_err());

    // A valid PNG cut in half.
    let good = dir.path().join("good.png");
    save(&good, &gradient(64, 64), &opts(ExportFormat::Png), None).unwrap();
    let mut bytes = std::fs::read(&good).unwrap();
    bytes.truncate(bytes.len() / 2);
    let trunc = dir.path().join("trunc.png");
    std::fs::write(&trunc, bytes).unwrap();
    assert!(load_image(&trunc, &limits, 4096).is_err());

    assert!(load_image(&dir.path().join("missing.png"), &limits, 4096).is_err());
}

#[test]
fn decode_limits_reject_oversized_images() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.png");
    save(&path, &gradient(200, 200), &opts(ExportFormat::Png), None).unwrap();
    let limits = DecodeLimits {
        max_dimension: 100,
        ..DecodeLimits::default()
    };
    assert!(load_image(&path, &limits, 4096).is_err());
    let limits = DecodeLimits {
        max_pixels: 1000,
        ..DecodeLimits::default()
    };
    assert!(load_image(&path, &limits, 4096).is_err());
    let limits = DecodeLimits {
        max_file_bytes: 10,
        ..DecodeLimits::default()
    };
    assert!(load_image(&path, &limits, 4096).is_err());
}

#[test]
fn metadata_reports_values_and_marks_missing_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("m.png");
    save(&path, &gradient(40, 20), &opts(ExportFormat::Png), None).unwrap();
    let loaded = load_first_frame(&path, &DecodeLimits::default()).unwrap();
    let md = metadata::build(&loaded);
    assert_eq!(md.get("width"), Some("40 px"));
    assert_eq!(md.get("height"), Some("20 px"));
    assert_eq!(md.get("camera_make"), None);
    let loc = Localizer::new("en");
    assert!(md.to_text(&loc).contains("Not Available"));
    assert!(md.to_json().contains("\"width\""));
}

#[test]
fn jpeg_export_without_stripping_keeps_orientation_reset_exif() {
    // Minimal big-endian EXIF block with Orientation = 6.
    let exif: Vec<u8> = vec![
        b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0,
    ];
    let mut o = opts(ExportFormat::Jpeg);
    o.strip_metadata = false;
    let bytes = encode(&gradient(16, 16), &o, Some(&exif)).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == b"Exif"),
        "EXIF segment missing"
    );
    o.strip_metadata = true;
    let stripped = encode(&gradient(16, 16), &o, Some(&exif)).unwrap();
    assert!(!stripped.windows(4).any(|w| w == b"Exif"));
}

#[test]
fn folder_scan_filters_and_sorts_naturally() {
    let dir = tempfile::tempdir().unwrap();
    let img = gradient(4, 4);
    for name in ["img10.png", "img2.png", "img1.png"] {
        save(&dir.path().join(name), &img, &opts(ExportFormat::Png), None).unwrap();
    }
    std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
    let names: Vec<String> = scan_folder(dir.path())
        .unwrap()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["img1.png", "img2.png", "img10.png"]);
}

#[test]
fn all_shipped_languages_load() {
    for code in ["en", "ms", "zh-CN", "hi"] {
        let loc = Localizer::new(code);
        assert!(loc.has_native("app.name"), "{code}");
        assert!(loc.has_native("toolbar.open_image"), "{code}");
    }
    assert_eq!(Localizer::new("ms").t("common.cancel"), "Batal");
}
