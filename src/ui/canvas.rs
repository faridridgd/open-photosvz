//! The central image canvas: zoom, pan, checkerboard and texture handling.

use super::theme::{accent_color, is_dark};
use super::widgets::icon_text_button;
use crate::app::PhotosApp;
use crate::ui::icon_list::Icon;
use crate::ui::keymap::Command;
use crate::viewer::decode::pick_level;
use crate::viewer::transform::Dihedral;
use crate::viewer::zoom::{ViewState, ZoomMode};
use eframe::egui::{
    self, Color32, ColorImage, Mesh, Painter, PointerButton, Pos2, Rect, Response, TextureHandle,
    TextureId, TextureOptions, Ui, Vec2, pos2, vec2,
};
use image::RgbaImage;

pub const CHECKER_TILE: f32 = 9.0;

pub fn texture_options(nearest: bool) -> TextureOptions {
    if nearest {
        TextureOptions::NEAREST
    } else {
        TextureOptions::LINEAR
    }
}

pub fn color_image(img: &RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

/// Draws `tex` into `rect`, mapping the source through the rotate/flip `tf`.
pub fn paint_textured(painter: &Painter, tex: TextureId, rect: Rect, tf: Dihedral) {
    let mut mesh = Mesh::with_texture(tex);
    for (u, v) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
        let (x, y) = tf.map_unit(u, v);
        mesh.colored_vertex(
            pos2(
                rect.min.x + x * rect.width(),
                rect.min.y + y * rect.height(),
            ),
            Color32::WHITE,
        );
        let last = mesh.vertices.len() - 1;
        mesh.vertices[last].uv = pos2(u, v);
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints the transparency checkerboard behind `image_rect`, clipped to `clip`.
/// The pattern is anchored to the image so it does not swim while panning.
pub fn paint_checker(
    painter: &Painter,
    checker: &TextureHandle,
    image_rect: Rect,
    clip: Rect,
    dark: bool,
) {
    let visible = image_rect.intersect(clip);
    if visible.width() <= 0.0 || visible.height() <= 0.0 {
        return;
    }
    let period = CHECKER_TILE * 2.0;
    let uv = Rect::from_min_max(
        pos2(
            (visible.min.x - image_rect.min.x) / period,
            (visible.min.y - image_rect.min.y) / period,
        ),
        pos2(
            (visible.max.x - image_rect.min.x) / period,
            (visible.max.y - image_rect.min.y) / period,
        ),
    );
    let tint = if dark {
        Color32::from_gray(105)
    } else {
        Color32::WHITE
    };
    painter.image(checker.id(), visible, uv, tint);
}

/// Handles wheel zoom, drag-pan and double-click for a view; returns the effective scale
/// (physical px per image px) and the on-screen rectangle of the image.
pub fn interact_view(
    ui: &Ui,
    resp: &Response,
    canvas: Rect,
    view: &mut ViewState,
    dw: f32,
    dh: f32,
    allow_pan: bool,
) -> (f32, Rect) {
    let ppp = ui.ctx().pixels_per_point();
    let mut scale = view.effective_scale(dw, dh, canvas.size(), ppp);

    if resp.hovered() {
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
        let factor = (scroll * 0.0025).exp() * pinch;
        if (factor - 1.0).abs() > 1e-4 {
            if let Some(p) = resp.hover_pos() {
                view.zoom_at(p - canvas.center(), factor, scale);
                scale = view.effective_scale(dw, dh, canvas.size(), ppp);
            }
        }
    }
    if allow_pan && resp.dragged_by(PointerButton::Primary) {
        if view.mode != ZoomMode::Custom {
            view.scale = scale;
            view.mode = ZoomMode::Custom;
        }
        view.pan += resp.drag_delta();
    }
    if allow_pan && resp.double_clicked() {
        if view.mode == ZoomMode::Fit && scale < 0.999
            || view.mode == ZoomMode::Custom && (scale - 1.0).abs() > 0.01
        {
            let rel = resp
                .interact_pointer_pos()
                .map(|p| p - canvas.center())
                .unwrap_or(Vec2::ZERO);
            view.zoom_at(rel, 1.0 / scale, scale);
            scale = 1.0;
        } else {
            view.reset(ZoomMode::Fit);
            scale = view.effective_scale(dw, dh, canvas.size(), ppp);
        }
    }
    let shown = vec2(dw * scale / ppp, dh * scale / ppp);
    view.clamp_pan(shown, canvas.size(), 48.0);
    let mut rect = Rect::from_center_size(canvas.center() + view.pan, shown);
    if (scale - 1.0).abs() < 1e-3 {
        // Pixel-perfect 100 %: align to the physical pixel grid.
        let snap = |v: f32| (v * ppp).round() / ppp;
        rect = Rect::from_min_size(pos2(snap(rect.min.x), snap(rect.min.y)), shown);
    }
    (scale, rect)
}

impl PhotosApp {
    pub fn ui_canvas(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let canvas = ui.available_rect_before_wrap();
        self.canvas_size = canvas.size();
        let resp = ui.allocate_rect(canvas, egui::Sense::click_and_drag());
        let painter = ui.painter_at(canvas);

        if self.is_editor() && self.editor.is_some() {
            self.paint_editor_canvas(ui, canvas, &resp, &painter);
            return;
        }

        if self.cur.is_none() {
            self.paint_empty_state(ui, canvas);
            return;
        }

        let dark = is_dark(&ctx);
        let (dw, dh) = self.display_dims();
        let (scale, rect) = interact_view(ui, &resp, canvas, &mut self.view, dw, dh, true);
        let tf = self.view_tf;
        let max_tex = self.max_texture_side;
        let checker = self.checker.clone();
        let ppp = ctx.pixels_per_point();

        if let Some(cur) = self.cur.as_mut() {
            let img = &cur.loaded.image;
            let tex_id = if img.is_animated() {
                let frame = cur.frame.min(img.frames.len() - 1);
                if cur.shown_frame != Some(frame) || cur.frame_tex.is_none() {
                    let src = &img.frames[frame].image;
                    let ci = if src.width().max(src.height()) > max_tex {
                        color_image(&image::imageops::resize(
                            &**src,
                            (src.width() / 2).max(1),
                            (src.height() / 2).max(1),
                            image::imageops::FilterType::Triangle,
                        ))
                    } else {
                        color_image(src)
                    };
                    match cur.frame_tex.as_mut() {
                        Some(t) => t.set(ci, TextureOptions::LINEAR),
                        None => {
                            cur.frame_tex =
                                Some(ctx.load_texture("frame", ci, TextureOptions::LINEAR))
                        }
                    }
                    cur.shown_frame = Some(frame);
                }
                cur.frame_tex.as_ref().map(|t| t.id())
            } else {
                let level = pick_level(&img.levels, img.width, scale, max_tex);
                let want_nearest = scale >= 4.0 && level == 0;
                if cur.level_tex[level].is_none() {
                    let ci = color_image(&img.levels[level]);
                    cur.level_tex[level] = Some(ctx.load_texture(
                        format!("img{level}"),
                        ci,
                        texture_options(want_nearest && level == 0),
                    ));
                    if level == 0 {
                        cur.level0_nearest = want_nearest;
                    }
                } else if level == 0 && cur.level0_nearest != want_nearest {
                    if let Some(t) = cur.level_tex[0].as_mut() {
                        t.set(color_image(&img.levels[0]), texture_options(want_nearest));
                    }
                    cur.level0_nearest = want_nearest;
                }
                cur.level_tex[level].as_ref().map(|t| t.id())
            };
            if img.probe.has_alpha {
                paint_checker(&painter, &checker, rect, canvas, dark);
            }
            if let Some(id) = tex_id {
                paint_textured(&painter, id, rect, tf);
            }
            let _ = (ppp, scale);
        }

        // Fullscreen HUD: file name while the pointer is active.
        if self.fullscreen && self.last_pointer_activity.elapsed().as_millis() < 2500 {
            if let Some(p) = self.current_path() {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                painter.text(
                    canvas.left_top() + vec2(14.0, 12.0),
                    egui::Align2::LEFT_TOP,
                    name,
                    egui::FontId::proportional(15.0),
                    Color32::from_white_alpha(200),
                );
            }
        }
        // Click zones are not provided: navigation uses keys, the bottom bar and the gallery.
    }

    fn paint_empty_state(&mut self, ui: &mut Ui, canvas: Rect) {
        let ctx = ui.ctx().clone();
        let loc = self.loc.clone();
        let accent = accent_color(&self.settings);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(canvas.shrink2(vec2(24.0, 0.0)))
                .layout(egui::Layout::top_down(egui::Align::Center)),
        );
        child.add_space((canvas.height() * 0.5 - 150.0).max(10.0));
        if self.loading.is_some() {
            child.add_space(80.0);
            child.spinner();
            child.label(loc.t("status.loading"));
            return;
        }
        if let Some(err) = &self.error {
            child.label(
                egui::RichText::new(loc.t(err.key))
                    .size(20.0)
                    .strong()
                    .color(Color32::from_rgb(0xef, 0x6b, 0x6b)),
            );
            child.add_space(4.0);
            child.label(egui::RichText::new(&err.detail).weak().monospace());
            child.add_space(16.0);
        } else {
            child.label(
                egui::RichText::new(loc.t("app.name"))
                    .size(30.0)
                    .strong()
                    .color(accent),
            );
            child.add_space(2.0);
            child.label(egui::RichText::new(loc.t("welcome.subtitle")).weak());
            child.add_space(18.0);
        }
        child.horizontal(|ui| {
            let total = 2.0 * 190.0 + 10.0;
            ui.add_space(((ui.available_width() - total) / 2.0).max(0.0));
            if icon_text_button(
                &self.icons,
                ui,
                Icon::Image,
                loc.t("toolbar.open_image"),
                true,
            )
            .clicked()
            {
                self.run_command(&ctx, Command::Open);
            }
            if icon_text_button(
                &self.icons,
                ui,
                Icon::Folder,
                loc.t("toolbar.open_folder"),
                true,
            )
            .clicked()
            {
                self.run_command(&ctx, Command::OpenFolder);
            }
        });
        child.add_space(14.0);
        child.label(egui::RichText::new(loc.t("welcome.drop_hint")).weak());
        if !self.settings.recent_files.is_empty() && self.error.is_none() {
            child.add_space(18.0);
            child.label(egui::RichText::new(loc.t("recent.files")).strong());
            let recents: Vec<_> = self.settings.recent_files.iter().take(6).cloned().collect();
            for p in recents {
                let name = p
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if child
                    .link(name)
                    .on_hover_text(p.display().to_string())
                    .clicked()
                {
                    self.request_open(&ctx, p);
                }
            }
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Pos2) {}
