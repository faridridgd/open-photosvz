//! Tiny, defensive ICC profile header reader (colour space and description).

fn be32(b: &[u8], o: usize) -> Option<u32> {
    let s = b.get(o..o + 4)?;
    Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// Returns a short human-readable summary such as `RGB - sRGB IEC61966-2.1`.
pub fn summarize(profile: &[u8]) -> Option<String> {
    if profile.len() < 132 || profile.get(36..40)? != b"acsp" {
        return None;
    }
    let space = match profile.get(16..20)? {
        b"RGB " => "RGB",
        b"GRAY" => "Grayscale",
        b"CMYK" => "CMYK",
        b"Lab " => "Lab",
        b"XYZ " => "XYZ",
        _ => "Unknown",
    };
    let count = be32(profile, 128)? as usize;
    let mut desc = None;
    for i in 0..count.min(200) {
        let e = 132 + i * 12;
        if profile.get(e..e + 4)? == b"desc" {
            let off = be32(profile, e + 4)? as usize;
            let len = be32(profile, e + 8)? as usize;
            let data = profile.get(off..off.checked_add(len)?)?;
            desc = parse_desc(data);
            break;
        }
    }
    Some(match desc {
        Some(d) if !d.is_empty() => format!("{space} - {d}"),
        _ => space.to_string(),
    })
}

fn parse_desc(data: &[u8]) -> Option<String> {
    match data.get(0..4)? {
        b"desc" => {
            // ICC v2 textDescriptionType: sig(4) reserved(4) count(4) ascii...
            let n = be32(data, 8)? as usize;
            let text = data.get(12..12 + n.min(data.len().saturating_sub(12)))?;
            Some(
                String::from_utf8_lossy(text)
                    .trim_matches('\0')
                    .trim()
                    .to_string(),
            )
        }
        b"mluc" => {
            // ICC v4 multiLocalizedUnicodeType: first record.
            let len = be32(data, 20)? as usize;
            let off = be32(data, 24)? as usize;
            let bytes = data.get(off..off.checked_add(len)?)?;
            let units: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            Some(String::from_utf16_lossy(&units).trim().to_string())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_profile(desc: &str) -> Vec<u8> {
        let mut p = vec![0u8; 128];
        p[16..20].copy_from_slice(b"RGB ");
        p[36..40].copy_from_slice(b"acsp");
        p.extend_from_slice(&1u32.to_be_bytes()); // tag count
        let data_off = 132 + 12;
        p.extend_from_slice(b"desc");
        p.extend_from_slice(&(data_off as u32).to_be_bytes());
        let mut d = Vec::new();
        d.extend_from_slice(b"desc\0\0\0\0");
        d.extend_from_slice(&((desc.len() + 1) as u32).to_be_bytes());
        d.extend_from_slice(desc.as_bytes());
        d.push(0);
        p.extend_from_slice(&(d.len() as u32).to_be_bytes());
        p.extend_from_slice(&d);
        p
    }

    #[test]
    fn reads_v2_description() {
        assert_eq!(
            summarize(&fake_profile("sRGB test")).as_deref(),
            Some("RGB - sRGB test")
        );
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(summarize(&[0u8; 10]), None);
        assert_eq!(summarize(&vec![1u8; 300]), None);
    }
}
