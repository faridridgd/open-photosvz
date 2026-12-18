//! Image properties: file information, image information, EXIF and GPS.
//!
//! Everything here is read-only, offline and defensive: malformed or truncated
//! metadata never panics, it simply shows up as "Not Available".

pub mod headers;
pub mod icc;

use crate::localization::Localizer;
use crate::utils::format::{gcd, human_bytes, human_duration_ms};
use crate::viewer::decode::LoadedImage;
use exif::{Exif, In, Tag, Value};
use image::ImageFormat;
use sha2::{Digest, Sha256};
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::SystemTime;

/// EXIF is not parsed for files larger than this (it would require reading all of the file).
const MAX_EXIF_FILE_BYTES: u64 = 256 << 20;

#[derive(Clone, Debug)]
pub struct Property {
    /// Stable identifier; the label is the localization key `prop.<id>`.
    pub id: &'static str,
    pub value: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Section {
    /// Localization key `section.<id>`.
    pub id: &'static str,
    pub props: Vec<Property>,
}

#[derive(Clone, Debug, Default)]
pub struct Metadata {
    pub sections: Vec<Section>,
    pub has_exif: bool,
    /// Decimal degrees, when GPS data exists.
    pub gps: Option<(f64, f64)>,
}

impl Metadata {
    pub fn get(&self, id: &str) -> Option<&str> {
        self.sections
            .iter()
            .flat_map(|s| s.props.iter())
            .find(|p| p.id == id)
            .and_then(|p| p.value.as_deref())
    }

    pub fn set(&mut self, id: &str, value: String) {
        for s in &mut self.sections {
            for p in &mut s.props {
                if p.id == id {
                    p.value = Some(value);
                    return;
                }
            }
        }
    }

    /// JSON export (stable English identifiers, `null` for unavailable values).
    pub fn to_json(&self) -> String {
        let mut root = serde_json::Map::new();
        for s in &self.sections {
            let mut m = serde_json::Map::new();
            for p in &s.props {
                m.insert(
                    p.id.to_string(),
                    match &p.value {
                        Some(v) => serde_json::Value::String(v.clone()),
                        None => serde_json::Value::Null,
                    },
                );
            }
            root.insert(s.id.to_string(), serde_json::Value::Object(m));
        }
        if let Some((lat, lon)) = self.gps {
            root.insert(
                "gps_decimal".into(),
                serde_json::json!({ "latitude": lat, "longitude": lon }),
            );
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(root))
            .unwrap_or_else(|_| "{}".into())
    }

    /// Plain text export using the interface language.
    pub fn to_text(&self, loc: &Localizer) -> String {
        let na = loc.t("common.not_available");
        let mut out = String::new();
        for s in &self.sections {
            out.push_str(&format!("[{}]\n", loc.t(&format!("section.{}", s.id))));
            for p in &s.props {
                out.push_str(&format!(
                    "{}: {}\n",
                    loc.t(&format!("prop.{}", p.id)),
                    p.value.as_deref().unwrap_or(na)
                ));
            }
            out.push('\n');
        }
        out
    }

    /// One `label: value` line for a single property (for "copy value").
    pub fn value_or<'a>(&'a self, id: &str, fallback: &'a str) -> &'a str {
        self.get(id).unwrap_or(fallback)
    }
}

fn fmt_time(t: std::io::Result<SystemTime>) -> Option<String> {
    let t = t.ok()?;
    // Shown in the user's local time zone (falls back to UTC if the zone is unknown).
    let ts = jiff::Timestamp::try_from(t).ok()?;
    let zoned = ts.to_zoned_datetime(jiff::tz::TimeZone::system());
    Some(zoned.strftime("%Y-%m-%d %H:%M:%S").to_string())
}

fn format_name(f: Option<ImageFormat>) -> Option<&'static str> {
    Some(match f? {
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Png => "PNG",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Gif => "GIF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Ico => "ICO",
        ImageFormat::Pnm => "PNM",
        ImageFormat::Tga => "TGA",
        ImageFormat::Qoi => "QOI",
        _ => return None,
    })
}

/// Reads and parses EXIF. Never panics; returns `None` when absent or malformed.
pub fn read_exif(path: &Path) -> Option<Exif> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_EXIF_FILE_BYTES {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        exif::Reader::new().read_from_container(&mut reader)
    }))
    .ok()?
    .ok()
}

/// Raw TIFF-structured EXIF block of the original file (for preserving metadata on export).
pub fn read_raw_exif(path: &Path) -> Option<Vec<u8>> {
    read_exif(path).map(|e| e.buf().to_vec())
}

fn tidy(s: &str) -> Option<String> {
    let t = s.trim().trim_matches('\0').trim();
    if t.is_empty() || t == "\"\"" {
        None
    } else if t.chars().count() > 400 {
        Some(t.chars().take(400).collect::<String>() + "…")
    } else {
        Some(t.to_string())
    }
}

fn field_string(ex: &Exif, tag: Tag) -> Option<String> {
    let f = ex.get_field(tag, In::PRIMARY)?;
    match &f.value {
        Value::Ascii(parts) => {
            let joined: Vec<String> = parts
                .iter()
                .filter_map(|b| tidy(&String::from_utf8_lossy(b)))
                .collect();
            tidy(&joined.join(", "))
        }
        Value::Undefined(..) if tag == Tag::UserComment => None,
        _ => tidy(&f.display_value().with_unit(ex).to_string()),
    }
}

fn exif_datetime(ex: &Exif) -> Option<String> {
    let s = field_string(ex, Tag::DateTimeOriginal).or_else(|| field_string(ex, Tag::DateTime))?;
    // "2023:05:01 12:00:00" -> "2023-05-01 12:00:00"
    let b = s.as_bytes();
    if b.len() >= 19 && b[4] == b':' && b[7] == b':' {
        Some(format!(
            "{}-{}-{}{}",
            &s[0..4],
            &s[5..7],
            &s[8..10],
            &s[10..]
        ))
    } else {
        Some(s)
    }
}

fn rationals(ex: &Exif, tag: Tag) -> Option<Vec<f64>> {
    match &ex.get_field(tag, In::PRIMARY)?.value {
        Value::Rational(v) => {
            let out: Vec<f64> = v
                .iter()
                .map(|r| {
                    if r.denom == 0 {
                        f64::NAN
                    } else {
                        r.num as f64 / r.denom as f64
                    }
                })
                .collect();
            if out.iter().all(|x| x.is_finite()) {
                Some(out)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn gps_coordinate(ex: &Exif, tag: Tag, ref_tag: Tag) -> Option<f64> {
    let v = rationals(ex, tag)?;
    if v.len() < 3 {
        return None;
    }
    let mut deg = v[0] + v[1] / 60.0 + v[2] / 3600.0;
    let r = field_string(ex, ref_tag)?;
    if r.starts_with('S') || r.starts_with('W') {
        deg = -deg;
    }
    Some(deg)
}

pub struct GpsInfo {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub altitude: Option<f64>,
    pub timestamp: Option<String>,
}

pub fn read_gps(ex: &Exif) -> GpsInfo {
    let latitude =
        gps_coordinate(ex, Tag::GPSLatitude, Tag::GPSLatitudeRef).filter(|v| v.abs() <= 90.0);
    let longitude =
        gps_coordinate(ex, Tag::GPSLongitude, Tag::GPSLongitudeRef).filter(|v| v.abs() <= 180.0);
    let altitude = rationals(ex, Tag::GPSAltitude).and_then(|v| v.first().copied()).map(|a| {
        let below = matches!(ex.get_field(Tag::GPSAltitudeRef, In::PRIMARY).map(|f| &f.value), Some(Value::Byte(b)) if b.first() == Some(&1));
        if below { -a } else { a }
    });
    let timestamp = rationals(ex, Tag::GPSTimeStamp)
        .filter(|v| v.len() >= 3)
        .map(|v| {
            let t = format!(
                "{:02}:{:02}:{:02} UTC",
                v[0] as u32, v[1] as u32, v[2] as u32
            );
            match field_string(ex, Tag::GPSDateStamp) {
                Some(d) => format!("{} {}", d.replace(':', "-"), t),
                None => t,
            }
        });
    GpsInfo {
        latitude,
        longitude,
        altitude,
        timestamp,
    }
}

fn exif_orientation_text(n: u32) -> &'static str {
    match n {
        1 => "Normal",
        2 => "Mirrored horizontally",
        3 => "Rotated 180°",
        4 => "Mirrored vertically",
        5 => "Mirrored, rotated 90° CW",
        6 => "Rotated 90° CW",
        7 => "Mirrored, rotated 270° CW",
        8 => "Rotated 270° CW",
        _ => "Unknown",
    }
}

fn prop(id: &'static str, value: Option<String>) -> Property {
    Property { id, value }
}

/// Builds the complete property list for a decoded image.
pub fn build(img: &LoadedImage) -> Metadata {
    let path = img.path.as_path();
    let fs_meta = std::fs::metadata(path).ok();
    let head = headers::read_head(path, 1 << 20);
    let format = img.probe.format;
    let exif = read_exif(path);

    // ---- general ----
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_string());
    let general = Section {
        id: "general",
        props: vec![
            prop(
                "file_name",
                path.file_name().map(|n| n.to_string_lossy().into_owned()),
            ),
            prop(
                "file_extension",
                ext.as_ref().map(|e| format!(".{}", e.to_ascii_lowercase())),
            ),
            prop(
                "file_type",
                img.probe
                    .format_label
                    .or_else(|| format_name(format))
                    .map(|n| {
                        // Descriptive labels such as "Nikon NEF (embedded JPEG preview)" stand alone.
                        if n.contains('(') {
                            n.to_string()
                        } else {
                            format!("{n} image")
                        }
                    }),
            ),
            prop("file_path", Some(path.display().to_string())),
            prop(
                "file_size",
                fs_meta
                    .as_ref()
                    .map(|m| format!("{} ({} bytes)", human_bytes(m.len()), m.len())),
            ),
            prop(
                "date_created",
                fs_meta.as_ref().and_then(|m| fmt_time(m.created())),
            ),
            prop(
                "date_modified",
                fs_meta.as_ref().and_then(|m| fmt_time(m.modified())),
            ),
            prop(
                "date_accessed",
                fs_meta.as_ref().and_then(|m| fmt_time(m.accessed())),
            ),
            prop(
                "read_only",
                fs_meta.as_ref().map(|m| {
                    if m.permissions().readonly() {
                        "yes"
                    } else {
                        "no"
                    }
                    .to_string()
                }),
            ),
            prop("sha256", None),
        ],
    };

    // ---- image ----
    let (w, h) = (img.width, img.height);
    let g = gcd(w, h).max(1);
    let orientation_word = match w.cmp(&h) {
        std::cmp::Ordering::Greater => "landscape",
        std::cmp::Ordering::Less => "portrait",
        std::cmp::Ordering::Equal => "square",
    };
    let orientation = if img.probe.orientation_applied > 1 {
        format!("{orientation_word} (EXIF rotation applied)")
    } else {
        orientation_word.to_string()
    };
    let exif_dpi = exif.as_ref().and_then(|ex| {
        let x = rationals(ex, Tag::XResolution)?.first().copied()?;
        let y = rationals(ex, Tag::YResolution)?
            .first()
            .copied()
            .unwrap_or(x);
        let unit = ex
            .get_field(Tag::ResolutionUnit, In::PRIMARY)
            .and_then(|f| f.value.get_uint(0))
            .unwrap_or(2);
        let k = if unit == 3 { 2.54 } else { 1.0 };
        if x > 0.0 && y > 0.0 {
            Some((x * k, y * k))
        } else {
            None
        }
    });
    let dpi = headers::header_dpi(&head, format).or(exif_dpi);
    let compression = headers::compression(&head, format).or_else(|| {
        let c = exif
            .as_ref()?
            .get_field(Tag::Compression, In::PRIMARY)?
            .value
            .get_uint(0)?;
        Some(match c {
            1 => "None".to_string(),
            5 => "LZW".into(),
            7 => "JPEG".into(),
            8 | 32946 => "Deflate".into(),
            32773 => "PackBits".into(),
            n => format!("Type {n}"),
        })
    });
    let colour_space = if let Some(len) = img.probe.icc_profile_len.filter(|l| *l > 0) {
        let _ = len;
        img.probe.icc_summary.clone()
    } else {
        exif.as_ref()
            .and_then(|ex| ex.get_field(Tag::ColorSpace, In::PRIMARY))
            .and_then(|f| f.value.get_uint(0))
            .map(|v| match v {
                1 => "sRGB".to_string(),
                65535 => "Uncalibrated".into(),
                n => format!("Value {n}"),
            })
    };
    let animated = img.is_animated();
    let image = Section {
        id: "image",
        props: vec![
            prop("width", Some(format!("{w} px"))),
            prop("height", Some(format!("{h} px"))),
            prop(
                "megapixels",
                Some(format!("{:.2} MP", (w as f64 * h as f64) / 1_000_000.0)),
            ),
            prop(
                "aspect_ratio",
                Some(format!(
                    "{}:{} ({:.3})",
                    w / g,
                    h / g,
                    w as f64 / h.max(1) as f64
                )),
            ),
            prop("orientation", Some(orientation)),
            prop(
                "format",
                img.probe
                    .format_label
                    .or_else(|| format_name(format))
                    .map(String::from),
            ),
            prop("color_type", Some(img.probe.color_type.clone())),
            prop(
                "bit_depth",
                (img.probe.bits_per_channel > 0)
                    .then(|| format!("{} bits per channel", img.probe.bits_per_channel)),
            ),
            prop(
                "alpha",
                Some(if img.probe.has_alpha { "yes" } else { "no" }.to_string()),
            ),
            prop("color_space", colour_space),
            prop(
                "icc_profile",
                Some(match img.probe.icc_profile_len {
                    Some(n) if n > 0 => format!("yes ({})", human_bytes(n as u64)),
                    _ => "no".into(),
                }),
            ),
            prop("dpi_x", dpi.map(|d| format!("{:.0} DPI", d.0))),
            prop("dpi_y", dpi.map(|d| format!("{:.0} DPI", d.1))),
            prop("compression", compression),
            prop("frame_count", Some(img.frames.len().to_string())),
            prop(
                "duration",
                animated.then(|| human_duration_ms(img.total_duration_ms())),
            ),
        ],
    };

    // ---- exif ----
    let mut gps_decimal = None;
    let (exif_section, gps_section) = match &exif {
        Some(ex) => {
            let orient = ex
                .get_field(Tag::Orientation, In::PRIMARY)
                .and_then(|f| f.value.get_uint(0));
            let shutter = field_string(ex, Tag::ShutterSpeedValue)
                .or_else(|| field_string(ex, Tag::ExposureTime));
            let e = Section {
                id: "exif",
                props: vec![
                    prop("camera_make", field_string(ex, Tag::Make)),
                    prop("camera_model", field_string(ex, Tag::Model)),
                    prop("lens_make", field_string(ex, Tag::LensMake)),
                    prop("lens_model", field_string(ex, Tag::LensModel)),
                    prop("date_taken", exif_datetime(ex)),
                    prop("exposure_time", field_string(ex, Tag::ExposureTime)),
                    prop("shutter_speed", shutter),
                    prop("aperture", field_string(ex, Tag::FNumber)),
                    prop("iso", field_string(ex, Tag::PhotographicSensitivity)),
                    prop("focal_length", field_string(ex, Tag::FocalLength)),
                    prop("flash", field_string(ex, Tag::Flash)),
                    prop("exposure_bias", field_string(ex, Tag::ExposureBiasValue)),
                    prop("white_balance", field_string(ex, Tag::WhiteBalance)),
                    prop("metering_mode", field_string(ex, Tag::MeteringMode)),
                    prop("exposure_program", field_string(ex, Tag::ExposureProgram)),
                    prop(
                        "exif_orientation",
                        orient.map(|n| format!("{n} - {}", exif_orientation_text(n))),
                    ),
                    prop("software", field_string(ex, Tag::Software)),
                    prop("copyright", field_string(ex, Tag::Copyright)),
                    prop("artist", field_string(ex, Tag::Artist)),
                ],
            };
            let gps = read_gps(ex);
            if let (Some(la), Some(lo)) = (gps.latitude, gps.longitude) {
                gps_decimal = Some((la, lo));
            }
            let gs = Section {
                id: "gps",
                props: vec![
                    prop(
                        "gps_latitude",
                        gps.latitude.map(|v| {
                            format!("{:.6}° {}", v.abs(), if v >= 0.0 { "N" } else { "S" })
                        }),
                    ),
                    prop(
                        "gps_longitude",
                        gps.longitude.map(|v| {
                            format!("{:.6}° {}", v.abs(), if v >= 0.0 { "E" } else { "W" })
                        }),
                    ),
                    prop("gps_altitude", gps.altitude.map(|v| format!("{v:.1} m"))),
                    prop("gps_timestamp", gps.timestamp),
                ],
            };
            (e, gs)
        }
        None => {
            let ids_e = [
                "camera_make",
                "camera_model",
                "lens_make",
                "lens_model",
                "date_taken",
                "exposure_time",
                "shutter_speed",
                "aperture",
                "iso",
                "focal_length",
                "flash",
                "exposure_bias",
                "white_balance",
                "metering_mode",
                "exposure_program",
                "exif_orientation",
                "software",
                "copyright",
                "artist",
            ];
            let ids_g = [
                "gps_latitude",
                "gps_longitude",
                "gps_altitude",
                "gps_timestamp",
            ];
            (
                Section {
                    id: "exif",
                    props: ids_e.iter().map(|id| prop(id, None)).collect(),
                },
                Section {
                    id: "gps",
                    props: ids_g.iter().map(|id| prop(id, None)).collect(),
                },
            )
        }
    };

    Metadata {
        sections: vec![general, image, exif_section, gps_section],
        has_exif: exif.is_some(),
        gps: gps_decimal,
    }
}

/// Streaming SHA-256 of a file, lower-case hex.
pub fn sha256_file(path: &Path) -> crate::errors::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::viewer::decode::{DecodeLimits, load_image};

    fn sample(dir: &Path) -> std::path::PathBuf {
        let p = dir.join("m.png");
        image::RgbaImage::from_pixel(30, 20, image::Rgba([1, 2, 3, 255]))
            .save(&p)
            .unwrap();
        p
    }

    #[test]
    fn sha256_matches_known_vector() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("abc.txt");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn builds_all_sections_for_plain_png() {
        let dir = tempfile::tempdir().unwrap();
        let p = sample(dir.path());
        let img = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        let m = build(&img);
        assert_eq!(m.sections.len(), 4);
        assert_eq!(m.get("width"), Some("30 px"));
        assert_eq!(m.get("height"), Some("20 px"));
        assert_eq!(m.get("aspect_ratio"), Some("3:2 (1.500)"));
        assert_eq!(m.get("file_name"), Some("m.png"));
        assert_eq!(m.get("camera_make"), None, "no EXIF -> not available");
        assert!(!m.has_exif);
        assert_eq!(m.get("frame_count"), Some("1"));
        assert_eq!(m.get("duration"), None);
    }

    #[test]
    fn reads_exif_fields_and_gps_from_jpeg() {
        // Hand-built TIFF: Make="Acme", GPS IFD with lat 3°30'0"N and lon 101°42'0"E.
        let mut t: Vec<u8> = Vec::new();
        let w16 = |t: &mut Vec<u8>, v: u16| t.extend_from_slice(&v.to_be_bytes());
        let w32 = |t: &mut Vec<u8>, v: u32| t.extend_from_slice(&v.to_be_bytes());
        t.extend_from_slice(b"MM");
        w16(&mut t, 42);
        w32(&mut t, 8);
        // IFD0: 2 entries (Make, GPSInfo) -> 2 + 24 + 4 = 30 bytes, ends at 38
        w16(&mut t, 2);
        w16(&mut t, 0x010F);
        w16(&mut t, 2);
        w32(&mut t, 5);
        w32(&mut t, 38);
        w16(&mut t, 0x8825);
        w16(&mut t, 4);
        w32(&mut t, 1);
        w32(&mut t, 44);
        w32(&mut t, 0);
        t.extend_from_slice(b"Acme\0"); // 38..43
        t.push(0); // pad -> 44
        // GPS IFD at 44: 4 entries = 2 + 48 + 4 = 54 -> ends at 98
        w16(&mut t, 4);
        w16(&mut t, 1);
        w16(&mut t, 2);
        w32(&mut t, 2);
        t.extend_from_slice(b"N\0\0\0");
        w16(&mut t, 2);
        w16(&mut t, 5);
        w32(&mut t, 3);
        w32(&mut t, 98);
        w16(&mut t, 3);
        w16(&mut t, 2);
        w32(&mut t, 2);
        t.extend_from_slice(b"E\0\0\0");
        w16(&mut t, 4);
        w16(&mut t, 5);
        w32(&mut t, 3);
        w32(&mut t, 122);
        w32(&mut t, 0);
        assert_eq!(t.len(), 98);
        for (n, d) in [(3u32, 1u32), (30, 1), (0, 1)] {
            w32(&mut t, n);
            w32(&mut t, d);
        }
        for (n, d) in [(101u32, 1u32), (42, 1), (0, 1)] {
            w32(&mut t, n);
            w32(&mut t, d);
        }

        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9])))
            .unwrap();
        let with = crate::export::exif_embed::insert_into_jpeg(&jpeg, &t).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("e.jpg");
        std::fs::write(&p, with).unwrap();

        let img = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        let m = build(&img);
        assert!(m.has_exif);
        assert_eq!(m.get("camera_make"), Some("Acme"));
        let (lat, lon) = m.gps.expect("gps parsed");
        assert!((lat - 3.5).abs() < 1e-9 && (lon - 101.7).abs() < 1e-9);
        assert_eq!(m.get("gps_latitude"), Some("3.500000° N"));
        assert_eq!(m.get("gps_longitude"), Some("101.700000° E"));
        assert_eq!(m.get("camera_model"), None);
    }

    #[test]
    fn corrupted_exif_does_not_panic() {
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image::RgbImage::from_pixel(8, 8, image::Rgb([9, 9, 9])))
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        for seed in 0..30u8 {
            let garbage: Vec<u8> = (0..200u32)
                .map(|i| (i as u8).wrapping_mul(seed.wrapping_add(7)) ^ seed)
                .collect();
            let mut tiff = b"II*\0\x08\0\0\0".to_vec();
            tiff.extend_from_slice(&garbage);
            if let Some(with) = crate::export::exif_embed::insert_into_jpeg(&jpeg, &tiff) {
                let p = dir.path().join(format!("c{seed}.jpg"));
                std::fs::write(&p, with).unwrap();
                if let Ok(img) = load_image(&p, &DecodeLimits::default(), 8192) {
                    let _ = build(&img);
                }
            }
        }
    }

    #[test]
    fn json_and_text_exports() {
        let dir = tempfile::tempdir().unwrap();
        let p = sample(dir.path());
        let img = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        let m = build(&img);
        let v: serde_json::Value = serde_json::from_str(&m.to_json()).unwrap();
        assert_eq!(v["image"]["width"], "30 px");
        assert!(v["exif"]["camera_make"].is_null());
        let loc = Localizer::new("en");
        let txt = m.to_text(&loc);
        assert!(txt.contains("Not Available"));
    }

    #[test]
    fn every_property_and_section_has_a_translation_key() {
        let dir = tempfile::tempdir().unwrap();
        let p = sample(dir.path());
        let img = load_image(&p, &DecodeLimits::default(), 8192).unwrap();
        let m = build(&img);
        let loc = Localizer::new("en");
        for s in &m.sections {
            assert!(
                loc.has_native(&format!("section.{}", s.id)),
                "missing section.{}",
                s.id
            );
            for p in &s.props {
                assert!(
                    loc.has_native(&format!("prop.{}", p.id)),
                    "missing prop.{}",
                    p.id
                );
            }
        }
    }
}
