//! Non-destructive photo editing.
//!
//! The editor never stores edited pixel copies in its history. A session keeps the
//! original image plus a tiny [`EditState`] description (transform, crop, resize,
//! adjustments); undo/redo only moves between these descriptions, and pixels are
//! re-rendered from the original on demand (a small proxy for the live preview, the
//! full-resolution image only when exporting).

pub mod adjust;
pub mod crop;
pub mod history;

use crate::viewer::transform::Dihedral;
use adjust::Adjustments;
use crop::CropNorm;
use image::RgbaImage;
use image::imageops::{self, FilterType};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ResizeFilter {
    Nearest,
    Bilinear,
    Bicubic,
    #[default]
    Lanczos3,
}

impl ResizeFilter {
    pub const ALL: [ResizeFilter; 4] = [
        ResizeFilter::Nearest,
        ResizeFilter::Bilinear,
        ResizeFilter::Bicubic,
        ResizeFilter::Lanczos3,
    ];

    pub fn filter_type(self) -> FilterType {
        match self {
            ResizeFilter::Nearest => FilterType::Nearest,
            ResizeFilter::Bilinear => FilterType::Triangle,
            ResizeFilter::Bicubic => FilterType::CatmullRom,
            ResizeFilter::Lanczos3 => FilterType::Lanczos3,
        }
    }

    pub fn loc_key(self) -> &'static str {
        match self {
            ResizeFilter::Nearest => "editor.filter.nearest",
            ResizeFilter::Bilinear => "editor.filter.bilinear",
            ResizeFilter::Bicubic => "editor.filter.bicubic",
            ResizeFilter::Lanczos3 => "editor.filter.lanczos3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeSpec {
    pub width: u32,
    pub height: u32,
    pub filter: ResizeFilter,
}

/// Everything that makes the edited image differ from the original.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EditState {
    pub transform: Dihedral,
    /// Crop in normalised coordinates of the *transformed* image.
    pub crop: Option<CropNorm>,
    pub resize: Option<ResizeSpec>,
    pub adjustments: Adjustments,
}

/// Hard cap for the output size of a resize (protects against typos like 999999 px).
pub const MAX_OUTPUT_DIMENSION: u32 = 16_384;
pub const MAX_OUTPUT_PIXELS: u64 = 200_000_000;

impl EditState {
    pub fn is_identity(&self) -> bool {
        *self == EditState::default()
    }

    /// Dimensions of the image after transform and crop (before resize).
    pub fn cropped_size(&self, src_w: u32, src_h: u32) -> (u32, u32) {
        let (tw, th) = self.transform.output_size(src_w, src_h);
        match self.crop {
            Some(c) => c.to_pixels(tw, th).size(),
            None => (tw, th),
        }
    }

    /// Final output dimensions for a source of `src_w` x `src_h`.
    pub fn output_size(&self, src_w: u32, src_h: u32) -> (u32, u32) {
        match self.resize {
            Some(r) => (r.width, r.height),
            None => self.cropped_size(src_w, src_h),
        }
    }
}

/// Validates a requested output size.
pub fn validate_output_size(w: u32, h: u32) -> bool {
    w >= 1
        && h >= 1
        && w <= MAX_OUTPUT_DIMENSION
        && h <= MAX_OUTPUT_DIMENSION
        && (w as u64) * (h as u64) <= MAX_OUTPUT_PIXELS
}

/// Geometry only (transform + crop). Cheap, used by both preview and export.
pub fn render_geometry(src: &RgbaImage, state: &EditState) -> RgbaImage {
    let transformed = if state.transform.is_identity() {
        None
    } else {
        Some(state.transform.apply(src))
    };
    let base = transformed.as_ref().unwrap_or(src);
    match state.crop {
        Some(c) => {
            let r = c.to_pixels(base.width(), base.height());
            if r.w == base.width() && r.h == base.height() {
                base.clone()
            } else {
                imageops::crop_imm(base, r.x, r.y, r.w, r.h).to_image()
            }
        }
        None => base.clone(),
    }
}

/// Full pipeline: transform -> crop -> adjustments -> resize.
pub fn render(src: &RgbaImage, state: &EditState, apply_resize: bool) -> RgbaImage {
    let mut img = render_geometry(src, state);
    adjust::apply(&mut img, &state.adjustments);
    if apply_resize {
        if let Some(r) = state.resize {
            if validate_output_size(r.width, r.height) && (r.width, r.height) != img.dimensions() {
                img = imageops::resize(&img, r.width, r.height, r.filter.filter_type());
            }
        }
    }
    img
}

/// Down-scales `src` so its long side is at most `max_side` (for the live-preview proxy).
pub fn make_proxy(src: &RgbaImage, max_side: u32) -> RgbaImage {
    let long = src.width().max(src.height());
    if long <= max_side {
        return src.clone();
    }
    let k = max_side as f32 / long as f32;
    let w = ((src.width() as f32 * k).round() as u32).max(1);
    let h = ((src.height() as f32 * k).round() as u32).max(1);
    imageops::resize(src, w, h, FilterType::Triangle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn img() -> RgbaImage {
        RgbaImage::from_fn(40, 20, |x, y| {
            Rgba([(x * 6) as u8, (y * 12) as u8, 100, 255])
        })
    }

    #[test]
    fn identity_state_is_a_noop() {
        let src = img();
        let out = render(&src, &EditState::default(), true);
        assert_eq!(out.as_raw(), src.as_raw());
    }

    #[test]
    fn rotate_swaps_dimensions_and_four_rotations_restore() {
        let src = img();
        let mut st = EditState {
            transform: Dihedral::ROT_CW,
            ..EditState::default()
        };
        assert_eq!(render(&src, &st, true).dimensions(), (20, 40));
        st.transform = Dihedral::ROT_CW
            .after(Dihedral::ROT_CW)
            .after(Dihedral::ROT_CW)
            .after(Dihedral::ROT_CW);
        assert_eq!(render(&src, &st, true).as_raw(), src.as_raw());
    }

    #[test]
    fn crop_then_resize_output_size() {
        let src = img();
        let st = EditState {
            crop: Some(CropNorm {
                x0: 0.25,
                y0: 0.0,
                x1: 0.75,
                y1: 1.0,
            }),
            resize: Some(ResizeSpec {
                width: 10,
                height: 10,
                filter: ResizeFilter::Bilinear,
            }),
            ..Default::default()
        };
        assert_eq!(st.cropped_size(40, 20), (20, 20));
        assert_eq!(render(&src, &st, false).dimensions(), (20, 20));
        assert_eq!(render(&src, &st, true).dimensions(), (10, 10));
        assert_eq!(st.output_size(40, 20), (10, 10));
    }

    #[test]
    fn crop_pixels_come_from_the_right_place() {
        let src = img();
        let st = EditState {
            crop: Some(CropNorm {
                x0: 0.5,
                y0: 0.5,
                x1: 1.0,
                y1: 1.0,
            }),
            ..Default::default()
        };
        let out = render(&src, &st, true);
        assert_eq!(out.dimensions(), (20, 10));
        assert_eq!(out.get_pixel(0, 0), src.get_pixel(20, 10));
    }

    #[test]
    fn all_resize_filters_work() {
        let src = img();
        for f in ResizeFilter::ALL {
            let st = EditState {
                resize: Some(ResizeSpec {
                    width: 80,
                    height: 40,
                    filter: f,
                }),
                ..Default::default()
            };
            assert_eq!(render(&src, &st, true).dimensions(), (80, 40));
        }
    }

    #[test]
    fn nearest_neighbour_keeps_exact_colours() {
        let src = RgbaImage::from_fn(2, 2, |x, y| {
            Rgba([(x * 200) as u8, (y * 200) as u8, 0, 255])
        });
        let st = EditState {
            resize: Some(ResizeSpec {
                width: 4,
                height: 4,
                filter: ResizeFilter::Nearest,
            }),
            ..Default::default()
        };
        let out = render(&src, &st, true);
        for p in out.pixels() {
            assert!(src.pixels().any(|s| s == p));
        }
    }

    #[test]
    fn absurd_resize_is_ignored() {
        let src = img();
        let st = EditState {
            resize: Some(ResizeSpec {
                width: 100_000,
                height: 100_000,
                filter: ResizeFilter::Nearest,
            }),
            ..Default::default()
        };
        assert_eq!(render(&src, &st, true).dimensions(), (40, 20));
        assert!(!validate_output_size(0, 10));
        assert!(validate_output_size(4000, 3000));
    }

    #[test]
    fn proxy_is_bounded_and_keeps_aspect() {
        let big = RgbaImage::new(4000, 2000);
        let p = make_proxy(&big, 1000);
        assert_eq!(p.dimensions(), (1000, 500));
        assert_eq!(make_proxy(&img(), 1000).dimensions(), (40, 20));
    }
}
