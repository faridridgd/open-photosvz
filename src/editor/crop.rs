//! Crop geometry: normalised storage, pixel conversion, handle dragging and aspect ratios.

/// Crop rectangle in normalised (0..1) coordinates of the transformed image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropNorm {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl PixelRect {
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
}

impl CropNorm {
    pub const FULL: CropNorm = CropNorm {
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 1.0,
    };

    pub fn is_full(&self) -> bool {
        *self == Self::FULL
    }

    pub fn to_pixels(&self, img_w: u32, img_h: u32) -> PixelRect {
        let conv = |a: f32, b: f32, n: u32| -> (u32, u32) {
            let a = if a.is_finite() {
                a.clamp(0.0, 1.0)
            } else {
                0.0
            };
            let b = if b.is_finite() {
                b.clamp(0.0, 1.0)
            } else {
                1.0
            };
            let lo = ((a.min(b)) * n as f32).round() as u32;
            let hi = ((a.max(b)) * n as f32).round() as u32;
            let lo = lo.min(n.saturating_sub(1));
            let hi = hi.clamp(lo + 1, n.max(1));
            (lo, hi - lo)
        };
        let (x, w) = conv(self.x0, self.x1, img_w);
        let (y, h) = conv(self.y0, self.y1, img_h);
        PixelRect { x, y, w, h }
    }

    pub fn from_pixel_rect(r: RectF, img_w: u32, img_h: u32) -> CropNorm {
        CropNorm {
            x0: r.x0 / img_w as f32,
            y0: r.y0 / img_h as f32,
            x1: r.x1 / img_w as f32,
            y1: r.y1 / img_h as f32,
        }
    }

    pub fn to_rect_f(&self, img_w: u32, img_h: u32) -> RectF {
        RectF {
            x0: self.x0 * img_w as f32,
            y0: self.y0 * img_h as f32,
            x1: self.x1 * img_w as f32,
            y1: self.y1 * img_h as f32,
        }
    }
}

/// Floating-point rectangle in image-pixel coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectF {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl RectF {
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn cx(&self) -> f32 {
        (self.x0 + self.x1) * 0.5
    }
    pub fn cy(&self) -> f32 {
        (self.y0 + self.y1) * 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
    Move,
}

/// Preset aspect ratios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AspectChoice {
    Free,
    Original,
    Square,
    R4x3,
    R3x2,
    R16x9,
    R9x16,
    Custom(f32, f32),
}

impl AspectChoice {
    /// Width / height, or `None` for freeform.
    pub fn ratio(self, img_w: u32, img_h: u32) -> Option<f32> {
        match self {
            AspectChoice::Free => None,
            AspectChoice::Original => Some(img_w as f32 / img_h.max(1) as f32),
            AspectChoice::Square => Some(1.0),
            AspectChoice::R4x3 => Some(4.0 / 3.0),
            AspectChoice::R3x2 => Some(3.0 / 2.0),
            AspectChoice::R16x9 => Some(16.0 / 9.0),
            AspectChoice::R9x16 => Some(9.0 / 16.0),
            AspectChoice::Custom(w, h) if w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite() => {
                Some(w / h)
            }
            AspectChoice::Custom(..) => None,
        }
    }
}

/// Largest rectangle of the given aspect ratio, centred in an `img_w` x `img_h` image.
pub fn centered_aspect(img_w: f32, img_h: f32, aspect: f32) -> RectF {
    let (mut w, mut h) = (img_w, img_w / aspect);
    if h > img_h {
        h = img_h;
        w = img_h * aspect;
    }
    let (cx, cy) = (img_w * 0.5, img_h * 0.5);
    RectF {
        x0: cx - w * 0.5,
        y0: cy - h * 0.5,
        x1: cx + w * 0.5,
        y1: cy + h * 0.5,
    }
}

/// Smallest allowed crop edge, in image pixels.
pub const MIN_CROP: f32 = 8.0;

/// Applies a drag of (`dx`, `dy`) image pixels to `handle`, honouring bounds and an optional aspect lock.
pub fn drag(
    rect: RectF,
    handle: Handle,
    dx: f32,
    dy: f32,
    aspect: Option<f32>,
    bw: f32,
    bh: f32,
) -> RectF {
    let min = MIN_CROP.min(bw).min(bh);
    if handle == Handle::Move {
        let w = rect.w();
        let h = rect.h();
        let x0 = (rect.x0 + dx).clamp(0.0, (bw - w).max(0.0));
        let y0 = (rect.y0 + dy).clamp(0.0, (bh - h).max(0.0));
        return RectF {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        };
    }
    let (left, right, top, bottom) = match handle {
        Handle::TopLeft => (true, false, true, false),
        Handle::Top => (false, false, true, false),
        Handle::TopRight => (false, true, true, false),
        Handle::Right => (false, true, false, false),
        Handle::BottomRight => (false, true, false, true),
        Handle::Bottom => (false, false, false, true),
        Handle::BottomLeft => (true, false, false, true),
        Handle::Left => (true, false, false, false),
        Handle::Move => unreachable!(),
    };
    let mut r = rect;
    if left {
        r.x0 = (r.x0 + dx).clamp(0.0, r.x1 - min);
    }
    if right {
        r.x1 = (r.x1 + dx).clamp(r.x0 + min, bw);
    }
    if top {
        r.y0 = (r.y0 + dy).clamp(0.0, r.y1 - min);
    }
    if bottom {
        r.y1 = (r.y1 + dy).clamp(r.y0 + min, bh);
    }
    let Some(a) = aspect else { return r };

    let horizontal = left || right;
    let vertical = top || bottom;
    if horizontal && vertical {
        // Corner: the opposite corner is the anchor.
        let ax = if left { rect.x1 } else { rect.x0 };
        let ay = if top { rect.y1 } else { rect.y0 };
        let mut w = r.w();
        let mut h = r.h();
        if w / a >= h {
            h = w / a
        } else {
            w = h * a
        }
        let max_w = if left { ax } else { bw - ax };
        let max_h = if top { ay } else { bh - ay };
        let s = (max_w / w).min(max_h / h).min(1.0);
        w *= s;
        h *= s;
        let (min_w, min_h) = (min.max(min * a), min.max(min / a));
        if w < min_w || h < min_h {
            let s = (min_w / w).max(min_h / h);
            w *= s;
            h *= s;
        }
        let x0 = if left { ax - w } else { ax };
        let y0 = if top { ay - h } else { ay };
        RectF {
            x0,
            y0,
            x1: x0 + w,
            y1: y0 + h,
        }
    } else if horizontal {
        let anchor = if left { rect.x1 } else { rect.x0 };
        let max_w = if left { anchor } else { bw - anchor };
        let mut w = r.w().min(max_w);
        let mut h = w / a;
        if h > bh {
            h = bh;
            w = h * a;
        }
        let cy = rect.cy().clamp(h * 0.5, bh - h * 0.5);
        let x0 = if left { anchor - w } else { anchor };
        RectF {
            x0,
            y0: cy - h * 0.5,
            x1: x0 + w,
            y1: cy + h * 0.5,
        }
    } else {
        let anchor = if top { rect.y1 } else { rect.y0 };
        let max_h = if top { anchor } else { bh - anchor };
        let mut h = r.h().min(max_h);
        let mut w = h * a;
        if w > bw {
            w = bw;
            h = w / a;
        }
        let cx = rect.cx().clamp(w * 0.5, bw - w * 0.5);
        let y0 = if top { anchor - h } else { anchor };
        RectF {
            x0: cx - w * 0.5,
            y0,
            x1: cx + w * 0.5,
            y1: y0 + h,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: RectF = RectF {
        x0: 100.0,
        y0: 100.0,
        x1: 300.0,
        y1: 250.0,
    };

    fn ratio(r: RectF) -> f32 {
        r.w() / r.h()
    }

    #[test]
    fn norm_to_pixels_is_always_valid() {
        let c = CropNorm {
            x0: -1.0,
            y0: 0.5,
            x1: 2.0,
            y1: 0.5,
        };
        let p = c.to_pixels(100, 80);
        assert!(p.w >= 1 && p.h >= 1 && p.x + p.w <= 100 && p.y + p.h <= 80);
        let nan = CropNorm {
            x0: f32::NAN,
            y0: f32::INFINITY,
            x1: f32::NAN,
            y1: 0.0,
        };
        let p = nan.to_pixels(10, 10);
        assert!(p.w >= 1 && p.h >= 1);
        assert_eq!(
            CropNorm::FULL.to_pixels(7, 9),
            PixelRect {
                x: 0,
                y: 0,
                w: 7,
                h: 9
            }
        );
    }

    #[test]
    fn freeform_edges_move_independently_and_clamp() {
        let r = drag(R, Handle::Right, 50.0, 999.0, None, 1000.0, 800.0);
        assert_eq!((r.x0, r.x1, r.y0, r.y1), (100.0, 350.0, 100.0, 250.0));
        let r = drag(R, Handle::Left, -9999.0, 0.0, None, 1000.0, 800.0);
        assert_eq!(r.x0, 0.0);
        let r = drag(R, Handle::Right, 99999.0, 0.0, None, 1000.0, 800.0);
        assert_eq!(r.x1, 1000.0);
        let r = drag(R, Handle::Right, -99999.0, 0.0, None, 1000.0, 800.0);
        assert_eq!(r.w(), MIN_CROP);
    }

    #[test]
    fn move_keeps_size_and_stays_inside() {
        let r = drag(R, Handle::Move, 5000.0, -5000.0, None, 1000.0, 800.0);
        assert_eq!((r.w(), r.h()), (200.0, 150.0));
        assert_eq!((r.x1, r.y0), (1000.0, 0.0));
    }

    #[test]
    fn aspect_lock_holds_for_every_handle() {
        let a = 16.0 / 9.0;
        let start = centered_aspect(1000.0, 800.0, a);
        for h in [
            Handle::TopLeft,
            Handle::Top,
            Handle::TopRight,
            Handle::Right,
            Handle::BottomRight,
            Handle::Bottom,
            Handle::BottomLeft,
            Handle::Left,
        ] {
            for (dx, dy) in [
                (30.0, 20.0),
                (-40.0, -15.0),
                (200.0, -90.0),
                (-300.0, 300.0),
                (5000.0, 5000.0),
                (-5000.0, -5000.0),
            ] {
                let r = drag(start, h, dx, dy, Some(a), 1000.0, 800.0);
                assert!(
                    (ratio(r) - a).abs() < 0.02,
                    "{h:?} {dx},{dy}: {r:?} ratio {}",
                    ratio(r)
                );
                assert!(
                    r.x0 >= -0.01 && r.y0 >= -0.01 && r.x1 <= 1000.01 && r.y1 <= 800.01,
                    "{h:?} out of bounds {r:?}"
                );
                assert!(
                    r.w() >= MIN_CROP - 0.01 && r.h() >= MIN_CROP / a - 0.01
                        || r.h() >= MIN_CROP - 0.01,
                    "{h:?} too small {r:?}"
                );
            }
        }
    }

    #[test]
    fn centered_aspect_fits_and_is_centred() {
        let r = centered_aspect(1000.0, 500.0, 1.0);
        assert_eq!((r.w(), r.h()), (500.0, 500.0));
        assert_eq!(r.cx(), 500.0);
        let r = centered_aspect(400.0, 900.0, 16.0 / 9.0);
        assert!((r.w() - 400.0).abs() < 1e-3 && (ratio(r) - 16.0 / 9.0).abs() < 1e-3);
    }

    #[test]
    fn aspect_choices() {
        assert_eq!(AspectChoice::Free.ratio(10, 10), None);
        assert_eq!(AspectChoice::Original.ratio(400, 200), Some(2.0));
        assert_eq!(AspectChoice::R9x16.ratio(1, 1), Some(0.5625));
        assert_eq!(AspectChoice::Custom(0.0, 5.0).ratio(1, 1), None);
        assert_eq!(
            AspectChoice::Custom(21.0, 9.0).ratio(1, 1),
            Some(21.0 / 9.0)
        );
    }

    #[test]
    fn norm_roundtrip() {
        let n = CropNorm::from_pixel_rect(R, 1000, 800);
        let back = n.to_rect_f(1000, 800);
        assert!((back.x0 - R.x0).abs() < 1e-3 && (back.y1 - R.y1).abs() < 1e-3);
    }
}
