//! Lightweight header parsers for resolution (DPI) and compression information.
//! All parsers are bounds-checked and work on a bounded prefix of the file.

use image::ImageFormat;
use std::io::Read;
use std::path::Path;

/// Reads at most `limit` bytes from the start of the file.
pub fn read_head(path: &Path, limit: usize) -> Vec<u8> {
    let mut buf = Vec::new();
    if let Ok(f) = std::fs::File::open(path) {
        let _ = f.take(limit as u64).read_to_end(&mut buf);
    }
    buf
}

fn be32(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}
fn be16(b: &[u8], o: usize) -> Option<u16> {
    let s = b.get(o..o + 2)?;
    Some(u16::from_be_bytes([s[0], s[1]]))
}
fn le32(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// DPI stored in the container header itself (PNG pHYs, JFIF, BMP).
pub fn header_dpi(head: &[u8], format: Option<ImageFormat>) -> Option<(f64, f64)> {
    match format? {
        ImageFormat::Png => {
            let mut pos = 8usize;
            while pos + 12 <= head.len() {
                let len = be32(head, pos)? as usize;
                let kind = head.get(pos + 4..pos + 8)?;
                if kind == b"pHYs" {
                    let x = be32(head, pos + 8)? as f64;
                    let y = be32(head, pos + 12)? as f64;
                    let unit = *head.get(pos + 16)?;
                    return if unit == 1 && x > 0.0 && y > 0.0 {
                        Some((x * 0.0254, y * 0.0254))
                    } else {
                        None
                    };
                }
                if kind == b"IDAT" {
                    return None;
                }
                pos = pos.checked_add(12)?.checked_add(len)?;
            }
            None
        }
        ImageFormat::Jpeg => {
            let mut pos = 2usize;
            while pos + 4 <= head.len() && head[pos] == 0xFF {
                let marker = head[pos + 1];
                if marker == 0xDA || marker == 0xD9 {
                    break;
                }
                let len = be16(head, pos + 2)? as usize;
                if marker == 0xE0 && head.get(pos + 4..pos + 9) == Some(b"JFIF\0") {
                    let units = *head.get(pos + 11)?;
                    let x = be16(head, pos + 12)? as f64;
                    let y = be16(head, pos + 14)? as f64;
                    return match units {
                        1 if x > 0.0 && y > 0.0 => Some((x, y)),
                        2 if x > 0.0 && y > 0.0 => Some((x * 2.54, y * 2.54)),
                        _ => None,
                    };
                }
                pos = pos.checked_add(2)?.checked_add(len)?;
            }
            None
        }
        ImageFormat::Bmp => {
            let x = le32(head, 38)? as i32;
            let y = le32(head, 42)? as i32;
            if x > 0 && y > 0 {
                Some((x as f64 * 0.0254, y as f64 * 0.0254))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Describes how the image data is compressed, when the container says so.
pub fn compression(head: &[u8], format: Option<ImageFormat>) -> Option<String> {
    match format? {
        ImageFormat::Png => Some("Deflate (zlib)".into()),
        ImageFormat::Gif => Some("LZW".into()),
        ImageFormat::Qoi => Some("QOI (lossless)".into()),
        ImageFormat::Jpeg => {
            let mut pos = 2usize;
            while pos + 4 <= head.len() && head[pos] == 0xFF {
                let marker = head[pos + 1];
                match marker {
                    0xC0 => return Some("JPEG baseline DCT (lossy)".into()),
                    0xC1 => return Some("JPEG extended sequential DCT (lossy)".into()),
                    0xC2 => return Some("JPEG progressive DCT (lossy)".into()),
                    0xC3 => return Some("JPEG lossless".into()),
                    0xDA | 0xD9 => break,
                    _ => {}
                }
                let len = be16(head, pos + 2)? as usize;
                pos = pos.checked_add(2)?.checked_add(len)?;
            }
            Some("JPEG (lossy)".into())
        }
        ImageFormat::WebP => {
            if head.get(0..4)? != b"RIFF" || head.get(8..12)? != b"WEBP" {
                return None;
            }
            let mut pos = 12usize;
            while pos + 8 <= head.len() {
                let kind = head.get(pos..pos + 4)?;
                let len = le32(head, pos + 4)? as usize;
                match kind {
                    b"VP8 " => return Some("VP8 (lossy)".into()),
                    b"VP8L" => return Some("VP8L (lossless)".into()),
                    b"ANMF" | b"ANIM" => return Some("Animated WebP".into()),
                    _ => {}
                }
                pos = pos.checked_add(8)?.checked_add(len + (len & 1))?;
            }
            None
        }
        ImageFormat::Bmp => {
            let c = le32(head, 30)?;
            Some(match c {
                0 => "None (BI_RGB)".to_string(),
                1 => "RLE 8-bit".into(),
                2 => "RLE 4-bit".into(),
                3 => "Bit fields".into(),
                n => format!("Type {n}"),
            })
        }
        ImageFormat::Ico => Some("None / embedded PNG".into()),
        ImageFormat::Pnm | ImageFormat::Tga => Some("None / RLE".into()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_phys_chunk() {
        let mut p = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10];
        p.extend_from_slice(&13u32.to_be_bytes());
        p.extend_from_slice(b"IHDR");
        p.extend_from_slice(&[0; 13]);
        p.extend_from_slice(&[0; 4]);
        p.extend_from_slice(&9u32.to_be_bytes());
        p.extend_from_slice(b"pHYs");
        p.extend_from_slice(&11811u32.to_be_bytes()); // 300 dpi
        p.extend_from_slice(&11811u32.to_be_bytes());
        p.push(1);
        p.extend_from_slice(&[0; 4]);
        let (x, y) = header_dpi(&p, Some(ImageFormat::Png)).unwrap();
        assert!((x - 300.0).abs() < 0.1 && (y - 300.0).abs() < 0.1);
    }

    #[test]
    fn jfif_density() {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16];
        j.extend_from_slice(b"JFIF\0");
        j.extend_from_slice(&[1, 1, 1]); // version, units=dpi
        j.extend_from_slice(&72u16.to_be_bytes());
        j.extend_from_slice(&96u16.to_be_bytes());
        j.extend_from_slice(&[0, 0]);
        assert_eq!(header_dpi(&j, Some(ImageFormat::Jpeg)), Some((72.0, 96.0)));
        assert!(compression(&j, Some(ImageFormat::Jpeg)).is_some());
    }

    #[test]
    fn truncated_data_does_not_panic() {
        for fmt in [
            ImageFormat::Png,
            ImageFormat::Jpeg,
            ImageFormat::Bmp,
            ImageFormat::WebP,
        ] {
            for n in 0..40 {
                let data = vec![0xFFu8; n];
                let _ = header_dpi(&data, Some(fmt));
                let _ = compression(&data, Some(fmt));
            }
        }
    }

    #[test]
    fn webp_lossless_detected() {
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF\0\0\0\0WEBPVP8L");
        w.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            compression(&w, Some(ImageFormat::WebP)).unwrap(),
            "VP8L (lossless)"
        );
    }
}
