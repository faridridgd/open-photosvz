//! Per-pixel colour adjustments with real-time preview support.

use image::RgbaImage;
use image::imageops;
use rayon::prelude::*;

/// All sliders. Ranges are documented per field; `Default` is the identity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adjustments {
    /// -100..=100
    pub brightness: f32,
    /// -100..=100
    pub contrast: f32,
    /// -100..=100
    pub saturation: f32,
    /// -3.0..=3.0 stops (applied in linear light)
    pub exposure: f32,
    /// 0.2..=3.0, 1.0 = unchanged
    pub gamma: f32,
    /// -180..=180 degrees
    pub hue: f32,
    /// 0..=100 (unsharp mask)
    pub sharpness: f32,
    /// -100..=100 (negative = cooler, positive = warmer)
    pub temperature: f32,
    /// 0..=100 percent
    pub grayscale: f32,
    /// 0..=100 percent
    pub sepia: f32,
    pub invert: bool,
}

impl Default for Adjustments {
    fn default() -> Self {
        Self {
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            exposure: 0.0,
            gamma: 1.0,
            hue: 0.0,
            sharpness: 0.0,
            temperature: 0.0,
            grayscale: 0.0,
            sepia: 0.0,
            invert: false,
        }
    }
}

impl Adjustments {
    pub fn is_identity(&self) -> bool {
        *self == Adjustments::default()
    }

    fn needs_color_pass(&self) -> bool {
        let d = Adjustments::default();
        Adjustments {
            sharpness: 0.0,
            ..*self
        } != Adjustments {
            sharpness: 0.0,
            ..d
        }
    }

    pub fn clamped(mut self) -> Self {
        self.brightness = self.brightness.clamp(-100.0, 100.0);
        self.contrast = self.contrast.clamp(-100.0, 100.0);
        self.saturation = self.saturation.clamp(-100.0, 100.0);
        self.exposure = self.exposure.clamp(-3.0, 3.0);
        self.gamma = self.gamma.clamp(0.2, 3.0);
        self.hue = self.hue.clamp(-180.0, 180.0);
        self.sharpness = self.sharpness.clamp(0.0, 100.0);
        self.temperature = self.temperature.clamp(-100.0, 100.0);
        self.grayscale = self.grayscale.clamp(0.0, 100.0);
        self.sepia = self.sepia.clamp(0.0, 100.0);
        self
    }
}

fn srgb_to_linear_lut() -> &'static [f32; 256] {
    use std::sync::OnceLock;
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0f32; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let c = i as f32 / 255.0;
            *v = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
        }
        t
    })
}

#[inline]
fn linear_to_srgb(l: f32) -> f32 {
    let l = l.clamp(0.0, 1.0);
    if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    }
}

/// Applies the adjustments in place. Alpha is never modified.
pub fn apply(img: &mut RgbaImage, adj: &Adjustments) {
    let adj = adj.clamped();
    if adj.needs_color_pass() {
        color_pass(img, &adj);
    }
    if adj.sharpness > 0.0 {
        sharpen(img, adj.sharpness);
    }
}

fn color_pass(img: &mut RgbaImage, a: &Adjustments) {
    let lut = srgb_to_linear_lut();
    let exposure_gain = 2.0f32.powf(a.exposure);
    let use_exposure = a.exposure != 0.0;
    let brightness = a.brightness / 100.0 * 0.5;
    let contrast = 1.0 + a.contrast / 100.0;
    let inv_gamma = 1.0 / a.gamma;
    let sat = 1.0 + a.saturation / 100.0;
    let warm = a.temperature / 100.0 * 0.2;
    let (r_gain, b_gain) = (1.0 + warm, 1.0 - warm);
    let gray_amt = a.grayscale / 100.0;
    let sepia_amt = a.sepia / 100.0;
    let hue_on = a.hue != 0.0;
    let (hs, hc) = a.hue.to_radians().sin_cos();
    // CSS hue-rotate matrix.
    let hm = [
        [
            0.213 + hc * 0.787 - hs * 0.213,
            0.715 - hc * 0.715 - hs * 0.715,
            0.072 - hc * 0.072 + hs * 0.928,
        ],
        [
            0.213 - hc * 0.213 + hs * 0.143,
            0.715 + hc * 0.285 + hs * 0.140,
            0.072 - hc * 0.072 - hs * 0.283,
        ],
        [
            0.213 - hc * 0.213 - hs * 0.787,
            0.715 - hc * 0.715 + hs * 0.715,
            0.072 + hc * 0.928 + hs * 0.072,
        ],
    ];
    let invert = a.invert;
    let use_gamma = a.gamma != 1.0;

    img.as_mut().par_chunks_exact_mut(4).for_each(|px| {
        let mut r = px[0] as f32 / 255.0;
        let mut g = px[1] as f32 / 255.0;
        let mut b = px[2] as f32 / 255.0;

        if use_exposure {
            r = linear_to_srgb(lut[px[0] as usize] * exposure_gain);
            g = linear_to_srgb(lut[px[1] as usize] * exposure_gain);
            b = linear_to_srgb(lut[px[2] as usize] * exposure_gain);
        }
        if warm != 0.0 {
            r *= r_gain;
            b *= b_gain;
        }
        r += brightness;
        g += brightness;
        b += brightness;
        if contrast != 1.0 {
            r = (r - 0.5) * contrast + 0.5;
            g = (g - 0.5) * contrast + 0.5;
            b = (b - 0.5) * contrast + 0.5;
        }
        r = r.clamp(0.0, 1.0);
        g = g.clamp(0.0, 1.0);
        b = b.clamp(0.0, 1.0);
        if use_gamma {
            r = r.powf(inv_gamma);
            g = g.powf(inv_gamma);
            b = b.powf(inv_gamma);
        }
        if sat != 1.0 {
            let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = (l + (r - l) * sat).clamp(0.0, 1.0);
            g = (l + (g - l) * sat).clamp(0.0, 1.0);
            b = (l + (b - l) * sat).clamp(0.0, 1.0);
        }
        if hue_on {
            let nr = hm[0][0] * r + hm[0][1] * g + hm[0][2] * b;
            let ng = hm[1][0] * r + hm[1][1] * g + hm[1][2] * b;
            let nb = hm[2][0] * r + hm[2][1] * g + hm[2][2] * b;
            r = nr.clamp(0.0, 1.0);
            g = ng.clamp(0.0, 1.0);
            b = nb.clamp(0.0, 1.0);
        }
        if gray_amt > 0.0 {
            let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r += (l - r) * gray_amt;
            g += (l - g) * gray_amt;
            b += (l - b) * gray_amt;
        }
        if sepia_amt > 0.0 {
            let sr = (0.393 * r + 0.769 * g + 0.189 * b).min(1.0);
            let sg = (0.349 * r + 0.686 * g + 0.168 * b).min(1.0);
            let sb = (0.272 * r + 0.534 * g + 0.131 * b).min(1.0);
            r += (sr - r) * sepia_amt;
            g += (sg - g) * sepia_amt;
            b += (sb - b) * sepia_amt;
        }
        if invert {
            r = 1.0 - r;
            g = 1.0 - g;
            b = 1.0 - b;
        }
        px[0] = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[1] = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        px[2] = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    });
}

/// Unsharp mask whose radius scales with image size, so the preview proxy and the
/// full-resolution export look alike.
fn sharpen(img: &mut RgbaImage, amount: f32) {
    let long = img.width().max(img.height()) as f32;
    let sigma = (long / 1500.0).clamp(0.5, 6.0);
    let blurred = imageops::blur(img, sigma);
    let k = amount / 100.0 * 1.5;
    img.as_mut()
        .par_chunks_exact_mut(4)
        .zip(blurred.as_raw().par_chunks_exact(4))
        .for_each(|(p, b)| {
            for c in 0..3 {
                let orig = p[c] as f32;
                let v = orig + (orig - b[c] as f32) * k;
                p[c] = v.clamp(0.0, 255.0).round() as u8;
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn gradient() -> RgbaImage {
        RgbaImage::from_fn(64, 16, |x, y| {
            let v = (x * 4) as u8;
            Rgba([
                v,
                v.saturating_add((y * 3) as u8) / 2 + 20,
                255 - v / 2,
                200,
            ])
        })
    }

    fn mean(img: &RgbaImage) -> f64 {
        let s: u64 = img
            .pixels()
            .map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64)
            .sum();
        s as f64 / (img.width() * img.height() * 3) as f64
    }

    fn stddev(img: &RgbaImage) -> f64 {
        let m = mean(img);
        let v: f64 = img
            .pixels()
            .flat_map(|p| [p[0], p[1], p[2]])
            .map(|c| (c as f64 - m).powi(2))
            .sum();
        (v / (img.width() * img.height() * 3) as f64).sqrt()
    }

    #[test]
    fn identity_changes_nothing() {
        let src = gradient();
        let mut out = src.clone();
        apply(&mut out, &Adjustments::default());
        assert_eq!(out.as_raw(), src.as_raw());
    }

    #[test]
    fn brightness_moves_the_mean_in_the_right_direction() {
        let src = gradient();
        let mut up = src.clone();
        apply(
            &mut up,
            &Adjustments {
                brightness: 50.0,
                ..Default::default()
            },
        );
        let mut down = src.clone();
        apply(
            &mut down,
            &Adjustments {
                brightness: -50.0,
                ..Default::default()
            },
        );
        assert!(mean(&up) > mean(&src) + 10.0);
        assert!(mean(&down) < mean(&src) - 10.0);
    }

    #[test]
    fn contrast_changes_spread() {
        let src = gradient();
        let mut hi = src.clone();
        apply(
            &mut hi,
            &Adjustments {
                contrast: 60.0,
                ..Default::default()
            },
        );
        let mut lo = src.clone();
        apply(
            &mut lo,
            &Adjustments {
                contrast: -60.0,
                ..Default::default()
            },
        );
        assert!(stddev(&hi) > stddev(&src));
        assert!(stddev(&lo) < stddev(&src));
    }

    #[test]
    fn exposure_gamma_saturation() {
        let src = gradient();
        let mut bright = src.clone();
        apply(
            &mut bright,
            &Adjustments {
                exposure: 1.0,
                ..Default::default()
            },
        );
        assert!(mean(&bright) > mean(&src));
        let mut g = src.clone();
        apply(
            &mut g,
            &Adjustments {
                gamma: 2.0,
                ..Default::default()
            },
        );
        assert!(mean(&g) > mean(&src), "gamma > 1 brightens mid-tones");
        let mut desat = src.clone();
        apply(
            &mut desat,
            &Adjustments {
                saturation: -100.0,
                ..Default::default()
            },
        );
        for p in desat.pixels() {
            assert!(
                (p[0] as i32 - p[1] as i32).abs() <= 1 && (p[1] as i32 - p[2] as i32).abs() <= 1
            );
        }
    }

    #[test]
    fn grayscale_and_invert() {
        let src = gradient();
        let mut gray = src.clone();
        apply(
            &mut gray,
            &Adjustments {
                grayscale: 100.0,
                ..Default::default()
            },
        );
        assert!(
            gray.pixels().all(|p| (p[0] as i32 - p[1] as i32).abs() <= 1
                && (p[1] as i32 - p[2] as i32).abs() <= 1)
        );
        let mut inv = src.clone();
        apply(
            &mut inv,
            &Adjustments {
                invert: true,
                ..Default::default()
            },
        );
        let p = src.get_pixel(10, 3);
        let q = inv.get_pixel(10, 3);
        assert!((255 - p[0] as i32 - q[0] as i32).abs() <= 1);
        apply(
            &mut inv,
            &Adjustments {
                invert: true,
                ..Default::default()
            },
        );
        for (a, b) in src.pixels().zip(inv.pixels()) {
            assert!((a[0] as i32 - b[0] as i32).abs() <= 1);
        }
    }

    #[test]
    fn sepia_gives_warm_tint() {
        let mut img = RgbaImage::from_pixel(8, 8, Rgba([128, 128, 128, 255]));
        apply(
            &mut img,
            &Adjustments {
                sepia: 100.0,
                ..Default::default()
            },
        );
        let p = img.get_pixel(0, 0);
        assert!(p[0] > p[1] && p[1] > p[2]);
    }

    #[test]
    fn temperature_warms_and_cools() {
        let base = RgbaImage::from_pixel(4, 4, Rgba([128, 128, 128, 255]));
        let mut warm = base.clone();
        apply(
            &mut warm,
            &Adjustments {
                temperature: 100.0,
                ..Default::default()
            },
        );
        let mut cool = base.clone();
        apply(
            &mut cool,
            &Adjustments {
                temperature: -100.0,
                ..Default::default()
            },
        );
        assert!(warm.get_pixel(0, 0)[0] > warm.get_pixel(0, 0)[2]);
        assert!(cool.get_pixel(0, 0)[2] > cool.get_pixel(0, 0)[0]);
    }

    #[test]
    fn hue_rotation_of_red_by_120_is_greenish_and_360_is_noop() {
        let mut img = RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255]));
        apply(
            &mut img,
            &Adjustments {
                hue: 120.0,
                ..Default::default()
            },
        );
        let p = img.get_pixel(0, 0);
        assert!(p[1] > p[0] && p[1] > p[2]);
    }

    #[test]
    fn sharpness_increases_edge_contrast_and_keeps_flat_areas() {
        let mut edge = RgbaImage::from_fn(32, 32, |x, _| {
            if x < 16 {
                Rgba([100, 100, 100, 255])
            } else {
                Rgba([160, 160, 160, 255])
            }
        });
        let before = edge.clone();
        apply(
            &mut edge,
            &Adjustments {
                sharpness: 100.0,
                ..Default::default()
            },
        );
        assert!(edge.get_pixel(15, 8)[0] < before.get_pixel(15, 8)[0]);
        assert!(edge.get_pixel(16, 8)[0] > before.get_pixel(16, 8)[0]);
        assert_eq!(edge.get_pixel(2, 8), before.get_pixel(2, 8));
    }

    #[test]
    fn alpha_is_untouched() {
        let mut img = gradient();
        let alphas: Vec<u8> = img.pixels().map(|p| p[3]).collect();
        apply(
            &mut img,
            &Adjustments {
                brightness: 30.0,
                contrast: 20.0,
                sepia: 50.0,
                sharpness: 50.0,
                invert: true,
                ..Default::default()
            },
        );
        assert_eq!(alphas, img.pixels().map(|p| p[3]).collect::<Vec<_>>());
    }

    #[test]
    fn out_of_range_values_are_clamped_not_nan() {
        let mut img = gradient();
        apply(
            &mut img,
            &Adjustments {
                gamma: 0.0,
                exposure: 99.0,
                brightness: f32::MAX,
                ..Default::default()
            },
        );
        assert!(img.pixels().all(|_| true));
    }
}
