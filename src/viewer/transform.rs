//! Rotations and flips as elements of the dihedral group D4.
//!
//! The same type is used by the viewer (view-only rotation) and the editor
//! (non-destructive transformation), so composing rotate/flip operations in any
//! order always yields a correct, canonical result.

use image::RgbaImage;
use image::imageops;

/// 2x2 integer matrix acting on centred, y-down image coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Dihedral {
    m: [[i8; 2]; 2],
}

impl Default for Dihedral {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Dihedral {
    pub const IDENTITY: Dihedral = Dihedral {
        m: [[1, 0], [0, 1]],
    };
    /// 90 degrees clockwise (y axis points down).
    pub const ROT_CW: Dihedral = Dihedral {
        m: [[0, -1], [1, 0]],
    };
    pub const ROT_CCW: Dihedral = Dihedral {
        m: [[0, 1], [-1, 0]],
    };
    pub const ROT_180: Dihedral = Dihedral {
        m: [[-1, 0], [0, -1]],
    };
    /// Mirror left/right.
    pub const FLIP_H: Dihedral = Dihedral {
        m: [[-1, 0], [0, 1]],
    };
    /// Mirror top/bottom.
    pub const FLIP_V: Dihedral = Dihedral {
        m: [[1, 0], [0, -1]],
    };

    /// `self` applied after `first`.
    pub fn after(self, first: Dihedral) -> Dihedral {
        let a = self.m;
        let b = first.m;
        let mut r = [[0i8; 2]; 2];
        for i in 0..2 {
            for j in 0..2 {
                r[i][j] = a[i][0] * b[0][j] + a[i][1] * b[1][j];
            }
        }
        Dihedral { m: r }
    }

    pub fn is_identity(self) -> bool {
        self == Self::IDENTITY
    }

    /// Whether width and height trade places.
    pub fn swaps_axes(self) -> bool {
        self.m[0][0] == 0
    }

    pub fn is_mirrored(self) -> bool {
        self.m[0][0] * self.m[1][1] - self.m[0][1] * self.m[1][0] < 0
    }

    /// Maps a point of the source unit square (u, v in 0..1) to the output unit square.
    pub fn map_unit(self, u: f32, v: f32) -> (f32, f32) {
        let x = u - 0.5;
        let y = v - 0.5;
        let m = self.m;
        (
            m[0][0] as f32 * x + m[0][1] as f32 * y + 0.5,
            m[1][0] as f32 * x + m[1][1] as f32 * y + 0.5,
        )
    }

    /// Output dimensions for a source of `w` x `h`.
    pub fn output_size(self, w: u32, h: u32) -> (u32, u32) {
        if self.swaps_axes() { (h, w) } else { (w, h) }
    }

    /// Canonical decomposition: mirror horizontally first (if `.1`), then rotate clockwise `.0` times.
    pub fn decompose(self) -> (u8, bool) {
        for flip in [false, true] {
            let base = if flip { Self::FLIP_H } else { Self::IDENTITY };
            let mut cur = base;
            for k in 0..4u8 {
                if cur == self {
                    return (k, flip);
                }
                cur = Self::ROT_CW.after(cur);
            }
        }
        (0, false)
    }

    pub fn apply(self, img: &RgbaImage) -> RgbaImage {
        let (turns, flip) = self.decompose();
        let mut out: Option<RgbaImage> = if flip {
            Some(imageops::flip_horizontal(img))
        } else {
            None
        };
        for _ in 0..turns {
            let src = out.as_ref().unwrap_or(img);
            out = Some(imageops::rotate90(src));
        }
        out.unwrap_or_else(|| img.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn probe_image() -> RgbaImage {
        // 3 wide x 2 tall with unique pixels.
        RgbaImage::from_fn(3, 2, |x, y| {
            Rgba([(x * 40 + 10) as u8, (y * 100 + 5) as u8, 0, 255])
        })
    }

    #[test]
    fn four_rotations_are_identity() {
        let mut d = Dihedral::IDENTITY;
        for _ in 0..4 {
            d = Dihedral::ROT_CW.after(d);
        }
        assert!(d.is_identity());
        assert_eq!(
            Dihedral::ROT_CCW.after(Dihedral::ROT_CW),
            Dihedral::IDENTITY
        );
        assert_eq!(Dihedral::FLIP_H.after(Dihedral::FLIP_H), Dihedral::IDENTITY);
        assert_eq!(Dihedral::FLIP_H.after(Dihedral::FLIP_V), Dihedral::ROT_180);
    }

    #[test]
    fn apply_matches_map_unit_for_every_element() {
        let img = probe_image();
        let ops = [
            Dihedral::IDENTITY,
            Dihedral::ROT_CW,
            Dihedral::ROT_CCW,
            Dihedral::ROT_180,
            Dihedral::FLIP_H,
            Dihedral::FLIP_V,
            Dihedral::ROT_CW.after(Dihedral::FLIP_H),
            Dihedral::ROT_CCW.after(Dihedral::FLIP_H),
        ];
        for d in ops {
            let out = d.apply(&img);
            assert_eq!(out.dimensions(), d.output_size(3, 2), "{d:?}");
            for y in 0..2u32 {
                for x in 0..3u32 {
                    let (ou, ov) = d.map_unit((x as f32 + 0.5) / 3.0, (y as f32 + 0.5) / 2.0);
                    let (ow, oh) = out.dimensions();
                    let ox = (ou * ow as f32).floor() as u32;
                    let oy = (ov * oh as f32).floor() as u32;
                    assert_eq!(
                        out.get_pixel(ox, oy),
                        img.get_pixel(x, y),
                        "{d:?} at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn decompose_roundtrip() {
        for flip in [false, true] {
            for k in 0..4u8 {
                let mut d = if flip {
                    Dihedral::FLIP_H
                } else {
                    Dihedral::IDENTITY
                };
                for _ in 0..k {
                    d = Dihedral::ROT_CW.after(d);
                }
                assert_eq!(d.decompose(), (k, flip));
            }
        }
    }

    #[test]
    fn rotate_cw_moves_top_left_to_top_right() {
        let img = probe_image();
        let out = Dihedral::ROT_CW.apply(&img);
        assert_eq!(out.get_pixel(1, 0), img.get_pixel(0, 0));
    }
}
