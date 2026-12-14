//! Collapsible thumbnail strip with lazy loading.

use super::theme::accent_color;
use crate::app::PhotosApp;
use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, StrokeKind, Ui, vec2};

impl PhotosApp {
    pub fn ui_gallery(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let size = self.settings.thumbnail_size as f32;
        let item_w = size + 10.0;
        let n = self.files.len();
        if n == 0 {
            return;
        }
        let accent = accent_color(&self.settings);
        let mut scroll = egui::ScrollArea::horizontal()
            .auto_shrink([false, false])
            .id_salt("gallery_scroll");
        if self.scroll_gallery_to_selected {
            if let Some(i) = self.index {
                let offset =
                    (i as f32 * item_w - ui.available_width() / 2.0 + item_w / 2.0).max(0.0);
                scroll = scroll.horizontal_scroll_offset(offset);
            }
            self.scroll_gallery_to_selected = false;
        }
        let mut clicked: Option<usize> = None;
        let mut requests: Vec<usize> = Vec::new();
        let selected = self.index;

        scroll.show_viewport(ui, |ui, viewport| {
            let (content, _) =
                ui.allocate_exact_size(vec2(n as f32 * item_w, size + 8.0), Sense::hover());
            let first = ((viewport.min.x / item_w).floor().max(0.0) as usize).min(n);
            let last = ((viewport.max.x / item_w).ceil() as usize + 1).min(n);
            for i in first..last {
                let rect = Rect::from_min_size(
                    content.min + vec2(i as f32 * item_w + 5.0, 4.0),
                    vec2(size, size),
                );
                let path = self.files[i].clone();
                let resp = ui.interact(rect, egui::Id::unique(("thumb", i)), Sense::click());
                let is_sel = selected == Some(i);
                let bg = if is_sel {
                    accent.gamma_multiply(0.22)
                } else if resp.hovered() {
                    ui.visuals().widgets.hovered.weak_bg_fill
                } else {
                    ui.visuals().faint_bg_color
                };
                ui.painter().rect_filled(rect, CornerRadius::same(8), bg);
                if let Some(tex) = self.thumbs.get(&path) {
                    let ts = tex.resolution_vec2();
                    let k = ((size - 8.0) / ts.x).min((size - 8.0) / ts.y);
                    let img_rect = Rect::from_center_size(rect.center(), ts * k);
                    ui.painter().image(
                        tex.id(),
                        img_rect,
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else if self.thumb_failed.contains(&path) {
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "!",
                        egui::FontId::proportional(22.0),
                        Color32::from_rgb(0xef, 0x6b, 0x6b),
                    );
                } else {
                    requests.push(i);
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "…",
                        egui::FontId::proportional(20.0),
                        Color32::GRAY,
                    );
                }
                if is_sel {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(8),
                        Stroke::new(2.0, accent),
                        StrokeKind::Inside,
                    );
                }
                if resp.clicked() {
                    clicked = Some(i);
                }
                resp.on_hover_text(
                    path.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                );
            }
        });

        // Lazy loading: only thumbnails that are (nearly) visible are requested.
        for i in requests {
            let p = self.files[i].clone();
            if self.thumb_pending.len() < 48 && self.thumb_pending.insert(p.clone()) {
                self.loader
                    .request_thumbnail(self.thumb_gen, p, self.settings.thumbnail_size * 2);
            }
        }
        if let Some(i) = clicked {
            if Some(i) != self.index {
                self.goto(ctx, i);
            }
        }
    }
}
