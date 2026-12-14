//! Minimal, dependency-free helpers to carry an EXIF block into freshly encoded
//! JPEG and PNG files, and to reset its orientation tag.

/// Sets the IFD0 Orientation tag (0x0112) to 1 ("normal") in a raw TIFF-structured
/// EXIF buffer. Returns `true` when a tag was found and rewritten.
pub fn reset_orientation(tiff: &mut [u8]) -> bool {
    if tiff.len() < 8 {
        return false;
    }
    let le = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return false,
    };
    let rd16 = |b: &[u8], o: usize| -> Option<u16> {
        let s = b.get(o..o + 2)?;
        Some(if le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let rd32 = |b: &[u8], o: usize| -> Option<u32> {
        let s = b.get(o..o + 4)?;
        Some(if le {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };
    if rd16(tiff, 2) != Some(42) {
        return false;
    }
    let Some(ifd) = rd32(tiff, 4).map(|v| v as usize) else {
        return false;
    };
    let Some(count) = rd16(tiff, ifd) else {
        return false;
    };
    for i in 0..count as usize {
        let e = ifd + 2 + i * 12;
        match rd16(tiff, e) {
            Some(0x0112) => {
                // type SHORT, count 1: value is stored left-justified in the 4-byte field.
                let one: [u8; 2] = if le {
                    1u16.to_le_bytes()
                } else {
                    1u16.to_be_bytes()
                };
                if let Some(dst) = tiff.get_mut(e + 8..e + 10) {
                    dst.copy_from_slice(&one);
                    return true;
                }
                return false;
            }
            Some(_) => {}
            None => return false,
        }
    }
    false
}

/// Inserts an EXIF APP1 segment into an encoded JPEG (after SOI/JFIF APP0).
/// Returns `None` when the EXIF block is too large for one segment or the data is not a JPEG.
pub fn insert_into_jpeg(jpeg: &[u8], tiff: &[u8]) -> Option<Vec<u8>> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return None;
    }
    let payload_len = 6 + tiff.len();
    let seg_len = payload_len + 2;
    if seg_len > 0xFFFF {
        return None;
    }
    let mut insert_at = 2;
    if jpeg[2] == 0xFF && jpeg[3] == 0xE0 && jpeg.len() >= 6 {
        let l = u16::from_be_bytes([jpeg[4], jpeg[5]]) as usize;
        if 4 + l <= jpeg.len() {
            insert_at = 4 + l;
        }
    }
    let mut out = Vec::with_capacity(jpeg.len() + seg_len + 2);
    out.extend_from_slice(&jpeg[..insert_at]);
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&(seg_len as u16).to_be_bytes());
    out.extend_from_slice(b"Exif\0\0");
    out.extend_from_slice(tiff);
    out.extend_from_slice(&jpeg[insert_at..]);
    Some(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (n, slot) in table.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// Inserts an `eXIf` chunk right after IHDR of an encoded PNG.
pub fn insert_into_png(png: &[u8], tiff: &[u8]) -> Option<Vec<u8>> {
    const SIG: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    if png.len() < 33 || png[..8] != SIG || &png[12..16] != b"IHDR" {
        return None;
    }
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let after_ihdr = 8 + 12 + ihdr_len;
    if after_ihdr > png.len() {
        return None;
    }
    let mut chunk = Vec::with_capacity(12 + tiff.len());
    chunk.extend_from_slice(&(tiff.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(4 + tiff.len());
    body.extend_from_slice(b"eXIf");
    body.extend_from_slice(tiff);
    chunk.extend_from_slice(&body);
    chunk.extend_from_slice(&crc32(&body).to_be_bytes());
    let mut out = Vec::with_capacity(png.len() + chunk.len());
    out.extend_from_slice(&png[..after_ihdr]);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(&png[after_ihdr..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{ExportFormat, ExportOptions, encode};

    /// Big-endian TIFF with a single IFD0 entry: Orientation = 6, plus Make = "Test".
    fn tiff_with_orientation(le: bool) -> Vec<u8> {
        let mut t = Vec::new();
        #[allow(clippy::type_complexity)]
        let (h, w16, w32): (&[u8], fn(u16) -> [u8; 2], fn(u32) -> [u8; 4]) = if le {
            (b"II", u16::to_le_bytes, u32::to_le_bytes)
        } else {
            (b"MM", u16::to_be_bytes, u32::to_be_bytes)
        };
        t.extend_from_slice(h);
        t.extend_from_slice(&w16(42));
        t.extend_from_slice(&w32(8));
        t.extend_from_slice(&w16(2)); // two entries
        // Orientation
        t.extend_from_slice(&w16(0x0112));
        t.extend_from_slice(&w16(3));
        t.extend_from_slice(&w32(1));
        t.extend_from_slice(&w16(6));
        t.extend_from_slice(&[0, 0]);
        // Make (ASCII, 5 bytes -> stored at offset 38)
        t.extend_from_slice(&w16(0x010F));
        t.extend_from_slice(&w16(2));
        t.extend_from_slice(&w32(5));
        t.extend_from_slice(&w32(38));
        t.extend_from_slice(&w32(0)); // next IFD
        assert_eq!(t.len(), 38);
        t.extend_from_slice(b"Test\0");
        t
    }

    fn orientation_of(tiff: &[u8]) -> Option<u32> {
        let ex = exif::Reader::new().read_raw(tiff.to_vec()).ok()?;
        ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?
            .value
            .get_uint(0)
    }

    #[test]
    fn orientation_reset_both_endians() {
        for le in [true, false] {
            let mut t = tiff_with_orientation(le);
            assert_eq!(orientation_of(&t), Some(6));
            assert!(reset_orientation(&mut t));
            assert_eq!(orientation_of(&t), Some(1));
        }
    }

    #[test]
    fn reset_orientation_survives_garbage() {
        assert!(!reset_orientation(&mut []));
        assert!(!reset_orientation(&mut [1, 2, 3, 4, 5, 6, 7, 8, 9]));
        let mut truncated = tiff_with_orientation(true);
        truncated.truncate(12);
        assert!(!reset_orientation(&mut truncated));
    }

    #[test]
    fn jpeg_export_carries_exif_and_resets_orientation() {
        let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([10, 20, 30, 255]));
        let src = tiff_with_orientation(false);
        let bytes = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                ..Default::default()
            },
            Some(&src),
        )
        .unwrap();
        let ex = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&bytes))
            .expect("exif present");
        assert_eq!(
            ex.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                .unwrap()
                .value
                .get_uint(0),
            Some(1)
        );
        assert!(image::load_from_memory(&bytes).is_ok());
        // Stripping removes it entirely.
        let stripped = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                strip_metadata: true,
                ..Default::default()
            },
            Some(&src),
        )
        .unwrap();
        assert!(
            exif::Reader::new()
                .read_from_container(&mut std::io::Cursor::new(&stripped))
                .is_err()
        );
    }

    #[test]
    fn png_export_carries_exif() {
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        let src = tiff_with_orientation(true);
        let bytes = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Png,
                ..Default::default()
            },
            Some(&src),
        )
        .unwrap();
        let ex = exif::Reader::new()
            .read_from_container(&mut std::io::Cursor::new(&bytes))
            .expect("exif present in png");
        assert!(ex.get_field(exif::Tag::Make, exif::In::PRIMARY).is_some());
        assert!(
            image::load_from_memory(&bytes).is_ok(),
            "png must remain decodable"
        );
    }

    #[test]
    fn oversized_exif_is_skipped_not_corrupting() {
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        let mut huge = tiff_with_orientation(true);
        huge.resize(70_000, 0);
        let bytes = encode(
            &img,
            &ExportOptions {
                format: ExportFormat::Jpeg,
                ..Default::default()
            },
            Some(&huge),
        )
        .unwrap();
        assert!(image::load_from_memory(&bytes).is_ok());
    }
}
