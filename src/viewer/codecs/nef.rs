//! Nikon NEF support: shows the full-size JPEG preview that every NEF embeds.
//!
//! **This is not a RAW developer.** The sensor data is not demosaiced; what you see is the
//! in-camera JPEG rendering (Picture Control, white balance etc. as shot). Properties come
//! from the NEF's own EXIF block. The TIFF structure is parsed defensively: every offset is
//! bounds-checked, the number of IFDs visited is capped and loops are impossible.

use super::{has_extension, read_file};
use crate::errors::{AppError, Result};
use crate::viewer::decode::{
    DecodeLimits, Frame, ImageDecoderBackend, ImageProbe, decode_encoded_still,
};
use image::ImageFormat;
use image::metadata::Orientation;
use std::path::Path;
use std::sync::Arc;

pub struct NefBackend;

const MAX_IFDS: usize = 64;
const MAX_DEPTH: u8 = 6;
const MAX_ENTRIES: usize = 4096;

fn is_tiff_header(head: &[u8]) -> bool {
    head.starts_with(&[b'I', b'I', 42, 0]) || head.starts_with(&[b'M', b'M', 0, 42])
}

#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> Reader<'a> {
    fn u16(&self, off: usize) -> Option<u16> {
        let b: [u8; 2] = self.data.get(off..off.checked_add(2)?)?.try_into().ok()?;
        Some(if self.le {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    }

    fn u32(&self, off: usize) -> Option<u32> {
        let b: [u8; 4] = self.data.get(off..off.checked_add(4)?)?.try_into().ok()?;
        Some(if self.le {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }
}

#[derive(Clone, Copy)]
struct Entry {
    tag: u16,
    typ: u16,
    count: u32,
    /// Absolute position of the 4-byte value/offset field.
    field: usize,
}

impl Entry {
    fn type_size(&self) -> usize {
        match self.typ {
            1 | 2 | 6 | 7 => 1,
            3 | 8 => 2,
            4 | 9 | 11 | 13 => 4,
            5 | 10 | 12 => 8,
            _ => 0,
        }
    }

    /// Integer values (SHORT/LONG), at most `limit` of them.
    fn ints(&self, r: &Reader, base: usize, limit: usize) -> Vec<u32> {
        let size = self.type_size();
        if size == 0 || !(self.typ == 3 || self.typ == 4) {
            return Vec::new();
        }
        let n = (self.count as usize).min(limit);
        let start = if size * self.count as usize <= 4 {
            self.field
        } else {
            match r.u32(self.field).and_then(|o| base.checked_add(o as usize)) {
                Some(s) => s,
                None => return Vec::new(),
            }
        };
        (0..n)
            .map_while(|i| {
                let off = start.checked_add(i * size)?;
                if self.typ == 3 {
                    r.u16(off).map(u32::from)
                } else {
                    r.u32(off)
                }
            })
            .collect()
    }

    fn first(&self, r: &Reader, base: usize) -> Option<u32> {
        self.ints(r, base, 1).first().copied()
    }
}

fn read_ifd(r: &Reader, ifd: usize) -> Option<(Vec<Entry>, Option<usize>)> {
    let n = r.u16(ifd)? as usize;
    if n > MAX_ENTRIES {
        return None;
    }
    let mut entries = Vec::with_capacity(n);
    for i in 0..n {
        let e = ifd.checked_add(2 + i * 12)?;
        entries.push(Entry {
            tag: r.u16(e)?,
            typ: r.u16(e + 2)?,
            count: r.u32(e + 4)?,
            field: e + 8,
        });
    }
    let next = r
        .u32(ifd + 2 + n * 12)
        .filter(|&o| o != 0)
        .map(|o| o as usize);
    Some((entries, next))
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Candidate {
    offset: usize,
    len: usize,
}

struct Scan<'a> {
    data: &'a [u8],
    candidates: Vec<Candidate>,
    ifds_seen: usize,
    orientation: Option<u8>,
}

impl Scan<'_> {
    fn add(&mut self, offset: usize, len: usize) {
        let ok = len > 4
            && offset
                .checked_add(len)
                .is_some_and(|end| end <= self.data.len())
            && self.data[offset..offset + 2] == [0xFF, 0xD8];
        if ok {
            self.candidates.push(Candidate { offset, len });
        }
    }

    /// Walks one IFD (and, for `follow_next`, its successor). `base` is the TIFF header
    /// position that offsets inside this IFD are relative to.
    fn walk(
        &mut self,
        r: Reader,
        base: usize,
        ifd: usize,
        depth: u8,
        follow_next: bool,
        is_main: bool,
    ) {
        if depth > MAX_DEPTH || self.ifds_seen >= MAX_IFDS {
            return;
        }
        self.ifds_seen += 1;
        let Some((entries, next)) = read_ifd(&r, ifd) else {
            return;
        };
        let mut jpeg_off = None;
        let mut jpeg_len = None;
        let mut compression = None;
        let mut strip_off = Vec::new();
        let mut strip_len = Vec::new();
        for e in &entries {
            match e.tag {
                0x0112 if is_main && self.orientation.is_none() => {
                    self.orientation = e.first(&r, base).and_then(|v| u8::try_from(v).ok());
                }
                0x0103 => compression = e.first(&r, base),
                0x0111 => strip_off = e.ints(&r, base, 8),
                0x0117 => strip_len = e.ints(&r, base, 8),
                0x0201 => jpeg_off = e.first(&r, base),
                0x0202 => jpeg_len = e.first(&r, base),
                0x014A => {
                    for off in e.ints(&r, base, 8) {
                        if let Some(sub) = base.checked_add(off as usize) {
                            self.walk(r, base, sub, depth + 1, false, false);
                        }
                    }
                }
                0x8769 => {
                    if let Some(sub) = e.first(&r, base).and_then(|o| base.checked_add(o as usize))
                    {
                        self.walk(r, base, sub, depth + 1, false, false);
                    }
                }
                0x927C => self.maker_note(&r, base, e, depth),
                _ => {}
            }
        }
        if let (Some(o), Some(l)) = (jpeg_off, jpeg_len) {
            if let Some(abs) = base.checked_add(o as usize) {
                self.add(abs, l as usize);
            }
        } else if matches!(compression, Some(6 | 7)) && strip_off.len() == 1 && strip_len.len() == 1
        {
            if let Some(abs) = base.checked_add(strip_off[0] as usize) {
                self.add(abs, strip_len[0] as usize);
            }
        }
        if follow_next {
            if let Some(n) = next.and_then(|o| base.checked_add(o)) {
                self.walk(r, base, n, depth + 1, false, false);
            }
        }
    }

    /// Nikon type-3 MakerNote: `"Nikon\0"`, 4 version bytes, then a TIFF header; the
    /// IFD inside holds a PreviewIFD pointer (0x0011).
    fn maker_note(&mut self, r: &Reader, base: usize, e: &Entry, depth: u8) {
        let size = e.count as usize;
        let Some(start) = (if size <= 4 {
            Some(e.field)
        } else {
            r.u32(e.field).and_then(|o| base.checked_add(o as usize))
        }) else {
            return;
        };
        if self.data.get(start..start.saturating_add(6.min(size))) != Some(b"Nikon\0".as_slice()) {
            return;
        }
        let mn_base = start + 10;
        let Some(hdr) = self.data.get(mn_base..mn_base + 8) else {
            return;
        };
        let le = match &hdr[..2] {
            b"II" => true,
            b"MM" => false,
            _ => return,
        };
        let mr = Reader {
            data: self.data,
            le,
        };
        let Some(first_ifd) = mr.u32(mn_base + 4) else {
            return;
        };
        let ifd = mn_base + first_ifd as usize;
        let Some((entries, _)) = read_ifd(&mr, ifd) else {
            return;
        };
        for me in entries.iter().filter(|m| m.tag == 0x0011) {
            if let Some(p) = me.first(&mr, mn_base) {
                self.walk(mr, mn_base, mn_base + p as usize, depth + 1, false, false);
            }
        }
    }
}

/// Finds the embedded JPEG preview (largest wins) and the IFD0 orientation.
pub fn find_preview(data: &[u8]) -> Option<(std::ops::Range<usize>, u8)> {
    if !is_tiff_header(data) {
        return None;
    }
    let le = data[0] == b'I';
    let r = Reader { data, le };
    let ifd0 = r.u32(4)? as usize;
    let mut scan = Scan {
        data,
        candidates: Vec::new(),
        ifds_seen: 0,
        orientation: None,
    };
    scan.walk(r, 0, ifd0, 0, true, true);
    let best = scan.candidates.iter().max_by_key(|c| c.len)?;
    Some((
        best.offset..best.offset + best.len,
        scan.orientation.unwrap_or(1),
    ))
}

impl ImageDecoderBackend for NefBackend {
    fn name(&self) -> &'static str {
        "Nikon NEF (embedded JPEG preview)"
    }

    fn can_decode(&self, path: &Path, _format: Option<ImageFormat>, head: &[u8]) -> bool {
        has_extension(path, "nef") && is_tiff_header(head)
    }

    fn decode(
        &self,
        path: &Path,
        _format: Option<ImageFormat>,
        limits: &DecodeLimits,
        _first_frame_only: bool,
    ) -> Result<(ImageProbe, Vec<Frame>)> {
        let data = read_file(path)?;
        let (range, ifd0_orientation) = find_preview(&data)
            .ok_or_else(|| AppError::Unsupported("nef (no embedded preview)".into()))?;
        let (mut probe, image) = decode_encoded_still(
            &data[range],
            Some(ImageFormat::Jpeg),
            limits,
            Orientation::from_exif(ifd0_orientation).unwrap_or(Orientation::NoTransforms),
        )?;
        probe.format_label = Some("Nikon NEF (embedded JPEG preview)");
        Ok((
            probe,
            vec![Frame {
                image: Arc::new(image),
                delay_ms: 0,
            }],
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal little-endian NEF-like TIFF: IFD0 (orientation 6) -> SubIFD with a JPEG.
    pub fn synthetic_nef(jpeg: &[u8]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(b"II*\0");
        d.extend_from_slice(&8u32.to_le_bytes()); // IFD0 at 8
        // IFD0: 2 entries
        d.extend_from_slice(&2u16.to_le_bytes());
        // Orientation = 6 (SHORT, inline)
        d.extend_from_slice(&0x0112u16.to_le_bytes());
        d.extend_from_slice(&3u16.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&6u32.to_le_bytes());
        // SubIFDs -> offset 38
        d.extend_from_slice(&0x014Au16.to_le_bytes());
        d.extend_from_slice(&4u16.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&38u32.to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes()); // next IFD
        assert_eq!(d.len(), 8 + 2 + 24 + 4);
        assert_eq!(d.len(), 38);
        // SubIFD: JPEGInterchangeFormat + length
        let jpeg_at = 38 + 2 + 24 + 4;
        d.extend_from_slice(&2u16.to_le_bytes());
        d.extend_from_slice(&0x0201u16.to_le_bytes());
        d.extend_from_slice(&4u16.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&(jpeg_at as u32).to_le_bytes());
        d.extend_from_slice(&0x0202u16.to_le_bytes());
        d.extend_from_slice(&4u16.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&(jpeg.len() as u32).to_le_bytes());
        d.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(d.len(), jpeg_at);
        d.extend_from_slice(jpeg);
        d
    }

    fn tiny_jpeg() -> Vec<u8> {
        let img = image::RgbImage::from_fn(8, 4, |x, _| image::Rgb([(x * 30) as u8, 40, 90]));
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut out)
            .encode_image(&img)
            .unwrap();
        out
    }

    #[test]
    fn finds_preview_in_subifd_and_orientation() {
        let jpeg = tiny_jpeg();
        let nef = synthetic_nef(&jpeg);
        let (range, orient) = find_preview(&nef).expect("preview");
        assert_eq!(&nef[range.clone()], jpeg.as_slice());
        assert_eq!(orient, 6);
    }

    #[test]
    fn rejects_garbage_and_truncation() {
        assert!(find_preview(b"").is_none());
        assert!(find_preview(b"II*\0\x08\0\0\0").is_none());
        let nef = synthetic_nef(&tiny_jpeg());
        // truncated: the JPEG no longer fits -> no candidate
        assert!(find_preview(&nef[..nef.len() - 10]).is_none());
        // hostile IFD loop / huge counts must not hang or panic
        let mut evil = nef.clone();
        evil[4..8].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        assert!(find_preview(&evil).is_none());
    }

    #[test]
    fn decodes_with_orientation_applied() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("shot.NEF");
        std::fs::write(&p, synthetic_nef(&tiny_jpeg())).unwrap();
        let (probe, frames) = NefBackend
            .decode(&p, None, &DecodeLimits::default(), true)
            .unwrap();
        // 8x4 stored, rotated 90 degrees by IFD0 orientation 6 -> 4x8
        assert_eq!(frames[0].image.dimensions(), (4, 8));
        assert!(probe.format_label.unwrap().contains("NEF"));
    }
}
