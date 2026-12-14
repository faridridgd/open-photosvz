//! Zoom and pan maths for the image canvas (kept free of any drawing code).
//!
//! `scale` is expressed in **physical pixels per image pixel**, so `1.0` is a true
//! 100 % view regardless of the display's DPI scaling.

use eframe::egui::Vec2;

pub const MIN_SCALE: f32 = 0.01;
pub const MAX_SCALE: f32 = 64.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomMode {
    /// Shrink to fit the canvas (never enlarges beyond 100 %).
    Fit,
    /// 1 image pixel = 1 screen pixel.
    Actual,
    /// User-chosen scale.
    Custom,
}

#[derive(Clone, Copy, Debug)]
pub struct ViewState {
    pub mode: ZoomMode,
    pub scale: f32,
    /// Offset of the image centre from the canvas centre, in points.
    pub pan: Vec2,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            mode: ZoomMode::Fit,
            scale: 1.0,
            pan: Vec2::ZERO,
        }
    }
}

/// Scale at which an `img_w` x `img_h` image fits a canvas of `canvas_pts` points.
pub fn fit_scale(img_w: f32, img_h: f32, canvas_pts: Vec2, pixels_per_point: f32) -> f32 {
    if img_w <= 0.0 || img_h <= 0.0 || canvas_pts.x <= 0.0 || canvas_pts.y <= 0.0 {
        return 1.0;
    }
    let sx = canvas_pts.x * pixels_per_point / img_w;
    let sy = canvas_pts.y * pixels_per_point / img_h;
    sx.min(sy).clamp(MIN_SCALE, 1.0)
}

impl ViewState {
    pub fn reset(&mut self, mode: ZoomMode) {
        self.mode = mode;
        self.pan = Vec2::ZERO;
    }

    /// Resolves the scale that should be used this frame.
    pub fn effective_scale(&self, img_w: f32, img_h: f32, canvas_pts: Vec2, ppp: f32) -> f32 {
        match self.mode {
            ZoomMode::Fit => fit_scale(img_w, img_h, canvas_pts, ppp),
            ZoomMode::Actual => 1.0,
            ZoomMode::Custom => self.scale.clamp(MIN_SCALE, MAX_SCALE),
        }
    }

    /// Zooms by `factor`, keeping the image point under `cursor` (relative to the canvas
    /// centre, in points) fixed. `current` is the scale in effect before the change.
    pub fn zoom_at(&mut self, cursor: Vec2, factor: f32, current: f32) {
        let new = (current * factor).clamp(MIN_SCALE, MAX_SCALE);
        let ratio = new / current;
        self.pan = cursor - (cursor - self.pan) * ratio;
        self.scale = new;
        self.mode = ZoomMode::Custom;
    }

    /// Keeps at least `margin` points of the image inside the canvas.
    pub fn clamp_pan(&mut self, shown_size_pts: Vec2, canvas_pts: Vec2, margin: f32) {
        let max_x = (shown_size_pts.x + canvas_pts.x) * 0.5 - margin;
        let max_y = (shown_size_pts.y + canvas_pts.y) * 0.5 - margin;
        self.pan.x = self.pan.x.clamp(-max_x.max(0.0), max_x.max(0.0));
        self.pan.y = self.pan.y.clamp(-max_y.max(0.0), max_y.max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_never_upscales() {
        assert_eq!(fit_scale(100.0, 100.0, Vec2::new(1000.0, 1000.0), 1.0), 1.0);
        let s = fit_scale(4000.0, 2000.0, Vec2::new(1000.0, 1000.0), 1.0);
        assert!((s - 0.25).abs() < 1e-6);
    }

    #[test]
    fn fit_accounts_for_dpi_scaling() {
        // 1000x1000 points at 2x DPI = 2000x2000 physical pixels.
        let s = fit_scale(4000.0, 4000.0, Vec2::new(1000.0, 1000.0), 2.0);
        assert!((s - 0.5).abs() < 1e-6);
    }

    #[test]
    fn zoom_keeps_point_under_cursor_fixed() {
        let mut v = ViewState::default();
        let cursor = Vec2::new(120.0, -40.0);
        // Image point under the cursor, in image-centred points at scale s: (cursor - pan) / s.
        let before = (cursor - v.pan) / 1.0;
        v.zoom_at(cursor, 2.0, 1.0);
        let after = (cursor - v.pan) / v.scale;
        assert!((before - after).length() < 1e-4);
        assert_eq!(v.mode, ZoomMode::Custom);
        assert_eq!(v.scale, 2.0);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut v = ViewState::default();
        v.zoom_at(Vec2::ZERO, 1e9, 1.0);
        assert_eq!(v.scale, MAX_SCALE);
        v.zoom_at(Vec2::ZERO, 1e-9, 1.0);
        assert_eq!(v.scale, MIN_SCALE);
    }

    #[test]
    fn pan_is_clamped_to_keep_image_reachable() {
        let mut v = ViewState {
            pan: Vec2::new(5000.0, -5000.0),
            ..Default::default()
        };
        v.clamp_pan(Vec2::new(400.0, 300.0), Vec2::new(800.0, 600.0), 64.0);
        assert_eq!(v.pan, Vec2::new(536.0, -386.0));
    }
}
