//! Window layout: toolbar, navigation bar, status bar, gallery and side panels.

use super::icon_list::Icon;
use super::theme::{accent_color, canvas_color, is_dark};
use super::widgets::{icon_button, separator_v};
use crate::app::{Mode, PhotosApp};
use crate::ui::keymap::Command;
use crate::utils::human_bytes;
use crate::viewer::transform::Dihedral;
use eframe::egui::{self, Align, Layout, Panel, RichText, Ui};
use std::time::Duration;

impl PhotosApp {
    pub fn draw_panels(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let hud_visible =
            !self.fullscreen || self.last_pointer_activity.elapsed() < Duration::from_millis(2500);
        if self.fullscreen
            && self.slideshow.is_some()
            && self.last_pointer_activity.elapsed() >= Duration::from_millis(2500)
        {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
        if self.fullscreen && hud_visible {
            ctx.request_repaint_after(Duration::from_millis(2600));
        }

        if !self.fullscreen {
            Panel::top("toolbar").show(ui, |ui| self.ui_toolbar(ui, &ctx));
            Panel::bottom("status").show(ui, |ui| self.ui_status(ui));
        }
        if hud_visible && !self.is_editor() {
            Panel::bottom("navigation").show(ui, |ui| self.ui_navigation(ui, &ctx));
        } else if hud_visible && self.is_editor() && !self.fullscreen {
            // Editor mode: keep zoom controls available.
            Panel::bottom("navigation").show(ui, |ui| self.ui_navigation(ui, &ctx));
        }
        if self.settings.show_gallery
            && !self.fullscreen
            && !self.is_editor()
            && self.files.len() > 1
        {
            Panel::bottom("gallery")
                .resizable(false)
                .exact_size(self.settings.thumbnail_size as f32 + 30.0)
                .show(ui, |ui| self.ui_gallery(ui, &ctx));
        }
        if self.is_editor() && !self.fullscreen {
            Panel::left("editor_panel")
                .resizable(true)
                .default_size(310.0)
                .min_size(260.0)
                .max_size(460.0)
                .show(ui, |ui| self.ui_editor_panel(ui, &ctx));
        }
        if self.settings.show_properties && !self.fullscreen {
            Panel::right("properties_panel")
                .resizable(true)
                .default_size(360.0)
                .min_size(260.0)
                .max_size(520.0)
                .show(ui, |ui| self.ui_properties(ui, &ctx));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(canvas_color(is_dark(&ctx))))
            .show(ui, |ui| self.ui_canvas(ui));
    }

    fn ui_toolbar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let accent = accent_color(&self.settings);
        let loc = self.loc.clone();
        let has_image = self.cur.is_some();
        let editing = self.is_editor();
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if icon_button(
                &self.icons,
                ui,
                Icon::Image,
                loc.t("toolbar.open_image"),
                true,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::Open);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Folder,
                loc.t("toolbar.open_folder"),
                true,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::OpenFolder);
            }
            ui.menu_button(loc.t("toolbar.recent"), |ui| {
                let files = self.settings.recent_files.clone();
                let folders = self.settings.recent_folders.clone();
                if files.is_empty() && folders.is_empty() {
                    ui.label(RichText::new(loc.t("recent.none")).weak());
                }
                if !files.is_empty() {
                    ui.label(RichText::new(loc.t("recent.files")).strong());
                    for p in files.iter() {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui
                            .button(name)
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            self.request_open(ctx, p.clone());
                            ui.close();
                        }
                    }
                }
                if !folders.is_empty() {
                    ui.separator();
                    ui.label(RichText::new(loc.t("recent.folders")).strong());
                    for p in folders.iter() {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| p.display().to_string());
                        if ui
                            .button(name)
                            .on_hover_text(p.display().to_string())
                            .clicked()
                        {
                            self.request_open(ctx, p.clone());
                            ui.close();
                        }
                    }
                }
                if !files.is_empty() || !folders.is_empty() {
                    ui.separator();
                    if ui.button(loc.t("recent.clear")).clicked() {
                        self.settings.recent_files.clear();
                        self.settings.recent_folders.clear();
                        self.settings_dirty = true;
                        ui.close();
                    }
                }
            });
            separator_v(ui);
            if icon_button(
                &self.icons,
                ui,
                Icon::Edit,
                loc.t("toolbar.edit"),
                has_image,
                editing,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::ToggleEditor);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Save,
                loc.t("toolbar.save"),
                editing,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::Save);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Resize,
                loc.t("toolbar.export"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.save_as_command(ctx);
            }
            separator_v(ui);
            if icon_button(
                &self.icons,
                ui,
                Icon::Copy,
                loc.t("toolbar.copy_image"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::CopyImage);
            }
            ui.menu_button(loc.t("toolbar.file"), |ui| {
                if ui
                    .add_enabled(has_image, egui::Button::new(loc.t("toolbar.copy_path")))
                    .clicked()
                {
                    self.copy_path(ctx);
                    ui.close();
                }
                if ui
                    .add_enabled(
                        has_image,
                        egui::Button::new(loc.t("toolbar.show_in_explorer")),
                    )
                    .clicked()
                {
                    self.reveal_current();
                    ui.close();
                }
            });
            separator_v(ui);
            if icon_button(
                &self.icons,
                ui,
                Icon::Info,
                loc.t("toolbar.properties"),
                true,
                self.settings.show_properties,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::ToggleProperties);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Gallery,
                loc.t("toolbar.gallery"),
                !editing,
                self.settings.show_gallery,
                accent,
            )
            .clicked()
            {
                self.settings.show_gallery = !self.settings.show_gallery;
                self.settings_dirty = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::Settings,
                    loc.t("toolbar.settings"),
                    true,
                    self.show_settings,
                    accent,
                )
                .clicked()
                {
                    self.show_settings = !self.show_settings;
                }
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::Fullscreen,
                    loc.t("toolbar.fullscreen"),
                    true,
                    self.fullscreen,
                    accent,
                )
                .clicked()
                {
                    self.run_command(ctx, Command::ToggleFullscreen);
                }
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::Slideshow,
                    loc.t("toolbar.slideshow"),
                    self.files.len() > 1 && !editing,
                    self.slideshow.is_some(),
                    accent,
                )
                .clicked()
                {
                    self.run_command(ctx, Command::Slideshow);
                }
                ui.menu_button(loc.t("toolbar.help"), |ui| {
                    if ui.button(loc.t("about.title")).clicked() {
                        self.show_about = true;
                        ui.close();
                    }
                    if ui.button(loc.t("about.source_code")).clicked() {
                        let _ = crate::platform::open_url(crate::REPO_URL);
                        ui.close();
                    }
                });
            });
        });
        ui.add_space(2.0);
    }

    fn ui_navigation(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let accent = accent_color(&self.settings);
        let loc = self.loc.clone();
        let editing = self.is_editor();
        let n = self.files.len();
        let idx = self.index.unwrap_or(0);
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if !editing {
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::Prev,
                    loc.t("nav.previous"),
                    idx > 0,
                    false,
                    accent,
                )
                .clicked()
                {
                    self.navigate(ctx, -1, false);
                }
                if n > 0 {
                    ui.label(loc.tf(
                        "status.image_of",
                        &[("index", &(idx + 1).to_string()), ("total", &n.to_string())],
                    ));
                }
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::Next,
                    loc.t("nav.next"),
                    idx + 1 < n,
                    false,
                    accent,
                )
                .clicked()
                {
                    self.navigate(ctx, 1, false);
                }
                separator_v(ui);
            }

            let has_image = self.cur.is_some();
            if icon_button(
                &self.icons,
                ui,
                Icon::ZoomOut,
                loc.t("nav.zoom_out"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::ZoomOut);
            }
            let pct = self.current_zoom_percent(ctx);
            ui.label(RichText::new(format!("{pct:.0}%")).monospace());
            if icon_button(
                &self.icons,
                ui,
                Icon::ZoomIn,
                loc.t("nav.zoom_in"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::ZoomIn);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Fit,
                loc.t("nav.fit"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::FitToWindow);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::Actual,
                loc.t("nav.actual_size"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.run_command(ctx, Command::ActualSize);
            }
            separator_v(ui);
            if icon_button(
                &self.icons,
                ui,
                Icon::RotateCcw,
                loc.t("nav.rotate_ccw"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.rotate(Dihedral::ROT_CCW);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::RotateCw,
                loc.t("nav.rotate_cw"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.rotate(Dihedral::ROT_CW);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::FlipH,
                loc.t("nav.flip_h"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.rotate(Dihedral::FLIP_H);
            }
            if icon_button(
                &self.icons,
                ui,
                Icon::FlipV,
                loc.t("nav.flip_v"),
                has_image,
                false,
                accent,
            )
            .clicked()
            {
                self.rotate(Dihedral::FLIP_V);
            }

            // Animated image controls.
            let mut anim: Option<(bool, usize, usize)> = None;
            if let (Some(cur), false) = (self.cur.as_ref(), editing) {
                if cur.loaded.image.is_animated() {
                    anim = Some((cur.playing, cur.frame, cur.loaded.image.frames.len()));
                }
            }
            if let Some((playing, frame, total)) = anim {
                separator_v(ui);
                let (icon, tip) = if playing {
                    (Icon::Pause, loc.t("anim.pause"))
                } else {
                    (Icon::Play, loc.t("anim.play"))
                };
                if icon_button(&self.icons, ui, icon, tip, true, false, accent).clicked() {
                    if let Some(c) = self.cur.as_mut() {
                        c.playing = !c.playing;
                        c.frame_started = std::time::Instant::now();
                    }
                }
                let mut step: isize = 0;
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::StepBack,
                    loc.t("anim.prev_frame"),
                    true,
                    false,
                    accent,
                )
                .clicked()
                {
                    step = -1;
                }
                if icon_button(
                    &self.icons,
                    ui,
                    Icon::StepForward,
                    loc.t("anim.next_frame"),
                    true,
                    false,
                    accent,
                )
                .clicked()
                {
                    step = 1;
                }
                if step != 0 {
                    if let Some(c) = self.cur.as_mut() {
                        c.playing = false;
                        c.frame = (frame as isize + step).rem_euclid(total as isize) as usize;
                    }
                }
                ui.label(
                    RichText::new(loc.tf(
                        "anim.frame",
                        &[
                            ("frame", &(frame + 1).to_string()),
                            ("total", &total.to_string()),
                        ],
                    ))
                    .monospace(),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.slideshow.is_some() || (n > 1 && !editing) {
                    let mut secs = self.settings.slideshow_secs;
                    let r = ui.add(
                        egui::DragValue::new(&mut secs)
                            .range(1.0..=120.0)
                            .speed(0.1)
                            .suffix(" s"),
                    );
                    if r.changed() {
                        self.settings.slideshow_secs = secs;
                        self.settings_dirty = true;
                    }
                    r.on_hover_text(loc.t("nav.slideshow_interval"));
                    let (icon, tip) = if self.slideshow.is_some() {
                        (Icon::Pause, loc.t("nav.stop_slideshow"))
                    } else {
                        (Icon::Slideshow, loc.t("nav.start_slideshow"))
                    };
                    if icon_button(
                        &self.icons,
                        ui,
                        icon,
                        tip,
                        n > 1 && !editing,
                        self.slideshow.is_some(),
                        accent,
                    )
                    .clicked()
                    {
                        self.run_command(ctx, Command::Slideshow);
                    }
                }
            });
        });
        ui.add_space(2.0);
    }

    pub fn current_zoom_percent(&self, ctx: &egui::Context) -> f32 {
        let (w, h) = self.display_dims();
        let view = if self.is_editor() {
            self.editor.as_ref().map(|e| e.view).unwrap_or(self.view)
        } else {
            self.view
        };
        view.effective_scale(w, h, self.canvas_size, ctx.pixels_per_point()) * 100.0
    }

    fn ui_status(&mut self, ui: &mut Ui) {
        let loc = self.loc.clone();
        ui.horizontal(|ui| {
            if let Some(cur) = self.cur.as_ref() {
                let img = &cur.loaded.image;
                let name = img
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                ui.label(RichText::new(name).strong());
                ui.separator();
                ui.label(RichText::new(format!("{} × {} px", img.width, img.height)).monospace());
                ui.separator();
                ui.label(RichText::new(human_bytes(img.file_size)).monospace());
                if let Some(f) = cur.loaded.metadata.get("format") {
                    ui.separator();
                    ui.label(f);
                }
                if img.is_animated() {
                    ui.separator();
                    ui.label(loc.tf("status.frames", &[("count", &img.frames.len().to_string())]));
                }
            } else if self.loading.is_some() {
                ui.label(loc.t("status.loading"));
            } else {
                ui.label(RichText::new(loc.t("status.ready")).weak());
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.loading.is_some() {
                    ui.spinner();
                    ui.label(loc.t("status.loading"));
                }
                if self.paths.portable {
                    ui.label(RichText::new(loc.t("status.portable")).weak());
                }
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        loc.t("status.renderer"),
                        self.active_backend
                    ))
                    .weak(),
                );
                if self.mode == Mode::Editor {
                    ui.label(RichText::new(loc.t("status.editing")).strong());
                }
            });
        });
    }

    pub fn draw_toast(&mut self, ctx: &egui::Context) {
        if let Some(t) = &self.toast {
            egui::Area::new(egui::Id::unique("toast"))
                .order(egui::Order::Tooltip)
                .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -90.0))
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style())
                        .corner_radius(10)
                        .show(ui, |ui| {
                            ui.label(&t.text);
                        });
                });
        }
    }

    pub fn draw_drop_overlay(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let screen = ctx.content_rect();
            let accent = accent_color(&self.settings);
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("drop_overlay"),
            ));
            painter.rect_filled(screen, 0.0, accent.gamma_multiply(0.18));
            painter.rect_stroke(
                screen.shrink(10.0),
                14,
                egui::Stroke::new(3.0, accent),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                self.loc.t("drop.hint"),
                egui::FontId::proportional(22.0),
                accent,
            );
        }
    }
}
