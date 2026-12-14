//! Settings, About, Export and confirmation dialogs.

use super::theme;
use crate::app::{Confirm, PhotosApp};
use crate::config::{Backend, DefaultZoom, Settings, ThemeChoice};
use crate::export::{ExportFormat, ExportWarning, PngCompression, warnings};
use crate::localization::LANGUAGES;
use crate::ui::keymap::format_shortcut;
use crate::utils::human_bytes;
use crate::viewer::loader::{spawn_estimate, spawn_export};
use eframe::egui::{self, Color32, RichText};
use std::path::{Path, PathBuf};

/// `dir/stem-edited.ext`, `dir/stem-edited-2.ext`, ... (first name that does not exist yet).
pub fn unique_export_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}-edited.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let p = dir.join(format!("{stem}-edited-{n}.{ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}-edited-{}.{ext}", std::process::id()))
}

impl PhotosApp {
    pub fn draw_dialogs(&mut self, ctx: &egui::Context) {
        self.dialog_confirm(ctx);
        if self.show_settings {
            self.dialog_settings(ctx);
        }
        if self.show_about {
            self.dialog_about(ctx);
        }
        if self.export_dialog.open {
            self.dialog_export(ctx);
        }
    }

    // ------------------------------------------------------------------ confirmations

    fn dialog_confirm(&mut self, ctx: &egui::Context) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        let loc = self.loc.clone();
        let mut keep = true;
        let mut proceed = false;
        let (title, body, yes) = match &confirm {
            Confirm::OverwriteOriginal => (
                loc.t("confirm.overwrite_title"),
                loc.t("confirm.overwrite_body"),
                loc.t("confirm.overwrite_yes"),
            ),
            Confirm::DiscardEdits(_) => (
                loc.t("confirm.discard_title"),
                loc.t("confirm.discard_body"),
                loc.t("confirm.discard_yes"),
            ),
        };
        let name = self
            .current_path()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        egui::Modal::new(egui::Id::unique("confirm_modal")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(title);
            ui.add_space(6.0);
            ui.label(body);
            if matches!(confirm, Confirm::OverwriteOriginal) {
                ui.add_space(4.0);
                ui.label(RichText::new(name).monospace());
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .button(RichText::new(yes).color(Color32::from_rgb(0xef, 0x6b, 0x6b)))
                    .clicked()
                {
                    proceed = true;
                    keep = false;
                }
                if ui.button(loc.t("common.cancel")).clicked() {
                    keep = false;
                }
                if matches!(confirm, Confirm::OverwriteOriginal)
                    && ui.button(loc.t("editor.save_as")).clicked()
                {
                    keep = false;
                    self.export_dialog = crate::app::ExportDialog {
                        open: true,
                        auto_name: false,
                    };
                }
            });
        });
        if keep {
            self.confirm = Some(confirm);
        } else if proceed {
            match confirm {
                Confirm::OverwriteOriginal => {
                    if let Some(ed) = self.editor.as_mut() {
                        let path = ed.source_path.clone();
                        if let Some(f) = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .and_then(ExportFormat::from_extension)
                        {
                            ed.export_opts.format = f;
                        }
                        self.start_export(path);
                    }
                }
                Confirm::DiscardEdits(action) => self.perform(ctx, action),
            }
        }
    }

    /// Starts a background export of the current edit to `target`.
    pub fn start_export(&mut self, target: PathBuf) {
        let sender = self.sender.clone();
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        ed.export_token += 1;
        ed.exporting = true;
        spawn_export(
            sender,
            ed.export_token,
            ed.source.clone(),
            ed.state.clone(),
            ed.export_opts.clone(),
            Some(ed.source_path.clone()),
            target,
        );
    }

    // ------------------------------------------------------------------ export

    fn dialog_export(&mut self, ctx: &egui::Context) {
        let loc = self.loc.clone();
        let Some(mut ed) = self.editor.take() else {
            self.export_dialog.open = false;
            return;
        };
        let mut open = true;
        let mut do_export = false;
        let mut do_estimate = false;
        let source_has_exif = self
            .cur
            .as_ref()
            .map(|c| c.loaded.metadata.has_exif)
            .unwrap_or(false);
        let auto_name = self.export_dialog.auto_name;
        let title = loc
            .t(if auto_name {
                "export.title_new"
            } else {
                "export.title"
            })
            .to_string();
        let mut close_clicked = false;
        let mut win_open = true;
        egui::Window::new(title)
            .open(&mut win_open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                egui::Grid::new("export_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label(loc.t("export.format"));
                        let before = ed.export_opts.format;
                        egui::ComboBox::from_id_salt("export_format")
                            .selected_text(ed.export_opts.format.label())
                            .show_ui(ui, |ui| {
                                for f in ExportFormat::ALL {
                                    ui.selectable_value(&mut ed.export_opts.format, f, f.label());
                                }
                            });
                        if before != ed.export_opts.format {
                            ed.estimate = None;
                        }
                        ui.end_row();

                        match ed.export_opts.format {
                            ExportFormat::Jpeg => {
                                ui.label(loc.t("export.quality"));
                                if ui
                                    .add(egui::Slider::new(
                                        &mut ed.export_opts.jpeg_quality,
                                        1..=100,
                                    ))
                                    .changed()
                                {
                                    ed.estimate = None;
                                }
                                ui.end_row();
                            }
                            ExportFormat::Png => {
                                ui.label(loc.t("export.png_compression"));
                                let before = ed.export_opts.png_compression;
                                egui::ComboBox::from_id_salt("png_comp")
                                    .selected_text(png_label(&loc, ed.export_opts.png_compression))
                                    .show_ui(ui, |ui| {
                                        for c in [
                                            PngCompression::Fast,
                                            PngCompression::Default,
                                            PngCompression::Best,
                                        ] {
                                            ui.selectable_value(
                                                &mut ed.export_opts.png_compression,
                                                c,
                                                png_label(&loc, c),
                                            );
                                        }
                                    });
                                if before != ed.export_opts.png_compression {
                                    ed.estimate = None;
                                }
                                ui.end_row();
                            }
                            ExportFormat::WebP => {
                                ui.label(loc.t("export.quality"));
                                ui.label(loc.t("export.webp_lossless"));
                                ui.end_row();
                            }
                            _ => {}
                        }
                        ui.label(loc.t("export.metadata"));
                        ui.checkbox(
                            &mut ed.export_opts.strip_metadata,
                            loc.t("export.strip_metadata"),
                        );
                        ui.end_row();

                        let (w, h) = ed.output_dims();
                        ui.label(loc.t("export.dimensions"));
                        ui.label(RichText::new(format!("{w} × {h} px")).monospace());
                        ui.end_row();

                        ui.label(loc.t("export.estimated_size"));
                        ui.horizontal(|ui| {
                            match &ed.estimate {
                                Some(Ok(n)) => {
                                    ui.label(
                                        RichText::new(format!("≈ {}", human_bytes(*n as u64)))
                                            .monospace(),
                                    );
                                }
                                Some(Err(e)) => {
                                    ui.label(
                                        RichText::new(e).color(Color32::from_rgb(0xef, 0x6b, 0x6b)),
                                    );
                                }
                                None => {}
                            }
                            if ed.estimate_busy {
                                ui.spinner();
                            } else if ui.small_button(loc.t("export.estimate")).clicked() {
                                do_estimate = true;
                            }
                        });
                        ui.end_row();
                    });

                let ws = warnings(&ed.export_opts, ed.has_alpha, ed.animated, source_has_exif);
                if !ws.is_empty() {
                    ui.add_space(8.0);
                    for w in ws {
                        let key = match w {
                            ExportWarning::AnimatedToStatic => "export.warn_animated",
                            ExportWarning::TransparencyLost => "export.warn_transparency",
                            ExportWarning::MetadataNotSupported => "export.warn_metadata",
                            ExportWarning::NoMetadataInSource => "export.warn_no_metadata",
                        };
                        ui.label(
                            RichText::new(format!("⚠ {}", loc.t(key)))
                                .color(Color32::from_rgb(0xe0, 0xa0, 0x30))
                                .small(),
                        );
                    }
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !ed.exporting,
                            egui::Button::new(loc.t(if auto_name {
                                "export.export_new"
                            } else {
                                "export.export"
                            })),
                        )
                        .clicked()
                    {
                        do_export = true;
                    }
                    if ui.button(loc.t("common.cancel")).clicked() {
                        close_clicked = true;
                    }
                    if ed.exporting {
                        ui.spinner();
                    }
                });
            });

        if close_clicked || !win_open {
            open = false;
        }

        // Estimate (renders and encodes in the background; nothing is written).
        if do_estimate {
            ed.estimate_token += 1;
            ed.estimate_busy = true;
            ed.estimate = None;
            let mut opts = ed.export_opts.clone();
            opts.strip_metadata = true; // metadata size is negligible and not embedded in estimates
            spawn_estimate(
                self.sender.clone(),
                ed.estimate_token,
                ed.source.clone(),
                ed.state.clone(),
                opts,
            );
        }

        let mut target: Option<PathBuf> = None;
        if do_export {
            let stem = ed
                .source_path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "image".into());
            let dir = ed
                .source_path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let ext = ed.export_opts.format.extension();
            if auto_name {
                target = Some(unique_export_path(&dir, &stem, ext));
            } else {
                let dlg = rfd::FileDialog::new()
                    .set_title(loc.t("export.save_dialog"))
                    .set_directory(&dir)
                    .set_file_name(format!("{stem}-edited.{ext}"))
                    .add_filter(ed.export_opts.format.label(), &[ext]);
                if let Some(mut p) = dlg.save_file() {
                    match p
                        .extension()
                        .and_then(|e| e.to_str())
                        .and_then(ExportFormat::from_extension)
                    {
                        Some(f) => ed.export_opts.format = f, // an explicit extension wins
                        None => {
                            p.set_extension(ext);
                        }
                    }
                    target = Some(p);
                }
            }
            if target.is_some() {
                open = false;
            }
        }
        self.editor = Some(ed);
        if let Some(p) = target {
            self.start_export(p);
        }
        if !open {
            self.export_dialog.open = false;
        }
    }

    // ------------------------------------------------------------------ about

    fn dialog_about(&mut self, ctx: &egui::Context) {
        let loc = self.loc.clone();
        let mut open = true;
        egui::Window::new(loc.t("about.title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(crate::APP_NAME)
                            .size(26.0)
                            .strong()
                            .color(theme::accent_color(&self.settings)),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} {} ({})",
                            loc.t("about.version"),
                            crate::APP_VERSION,
                            crate::RELEASE_STAGE
                        ))
                        .weak(),
                    );
                });
                ui.add_space(8.0);
                ui.label(loc.t("about.description"));
                ui.add_space(8.0);
                egui::Grid::new("about_grid")
                    .num_columns(2)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(loc.t("about.application"));
                        ui.label(crate::APP_NAME);
                        ui.end_row();
                        ui.label(loc.t("about.version"));
                        ui.label(format!("{} ({})", crate::APP_VERSION, crate::RELEASE_STAGE));
                        ui.end_row();
                        ui.label(loc.t("about.developer"));
                        ui.label(crate::DEVELOPER);
                        ui.end_row();
                        ui.label(loc.t("about.license"));
                        ui.label("MIT License");
                        ui.end_row();
                        ui.label(loc.t("about.github"));
                        ui.label(RichText::new(crate::REPO_URL).monospace());
                        ui.end_row();
                    });
                ui.add_space(6.0);
                ui.label(format!("Copyright © 2026 {}", crate::DEVELOPER));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (key, url) in [
                        ("about.source_code", crate::REPO_URL.to_string()),
                        ("about.issue_tracker", format!("{}/issues", crate::REPO_URL)),
                        (
                            "about.license_link",
                            format!("{}/blob/main/LICENSE", crate::REPO_URL),
                        ),
                        (
                            "about.third_party",
                            format!("{}/blob/main/THIRD-PARTY-LICENSES.txt", crate::REPO_URL),
                        ),
                    ] {
                        if ui.link(loc.t(key)).on_hover_text(&url).clicked() {
                            if let Err(e) = crate::platform::open_url(&url) {
                                self.toast_error(&e);
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label(RichText::new(loc.t("about.privacy_note")).small().weak());
            });
        if !open {
            self.show_about = false;
        }
    }

    // ------------------------------------------------------------------ settings

    fn dialog_settings(&mut self, ctx: &egui::Context) {
        let loc = self.loc.clone();
        let before = self.settings.clone();
        let mut open = true;
        let mut clear_cache = false;
        let mut clear_recent = false;
        let mut do_reset = false;
        let mut register = None;
        egui::Window::new(loc.t("settings.title"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .default_height(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // Appearance
                        ui.label(RichText::new(loc.t("settings.appearance")).strong());
                        egui::Grid::new("set_appearance")
                            .num_columns(2)
                            .spacing([14.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(loc.t("settings.theme"));
                                ui.horizontal(|ui| {
                                    ui.selectable_value(
                                        &mut self.settings.theme,
                                        ThemeChoice::System,
                                        loc.t("settings.theme_system"),
                                    );
                                    ui.selectable_value(
                                        &mut self.settings.theme,
                                        ThemeChoice::Light,
                                        loc.t("settings.theme_light"),
                                    );
                                    ui.selectable_value(
                                        &mut self.settings.theme,
                                        ThemeChoice::Dark,
                                        loc.t("settings.theme_dark"),
                                    );
                                });
                                ui.end_row();
                                ui.label(loc.t("settings.accent"));
                                ui.horizontal(|ui| {
                                    egui::color_picker::color_edit_button_srgb(
                                        ui,
                                        &mut self.settings.accent,
                                    );
                                    if ui.small_button(loc.t("settings.accent_reset")).clicked() {
                                        self.settings.accent = crate::config::DEFAULT_ACCENT;
                                    }
                                });
                                ui.end_row();
                                ui.label(loc.t("settings.language"));
                                egui::ComboBox::from_id_salt("lang")
                                    .selected_text(
                                        LANGUAGES
                                            .iter()
                                            .find(|l| l.code == self.settings.language)
                                            .map(|l| l.native_name)
                                            .unwrap_or("English"),
                                    )
                                    .show_ui(ui, |ui| {
                                        for l in LANGUAGES {
                                            ui.selectable_value(
                                                &mut self.settings.language,
                                                l.code.to_string(),
                                                l.native_name,
                                            );
                                        }
                                    });
                                ui.end_row();
                                ui.label(loc.t("settings.ui_scale"));
                                ui.add(
                                    egui::Slider::new(&mut self.settings.ui_scale, 0.75..=2.0)
                                        .step_by(0.05)
                                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                                );
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.label(RichText::new(loc.t("settings.viewing")).strong());
                        egui::Grid::new("set_viewing")
                            .num_columns(2)
                            .spacing([14.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(loc.t("settings.default_zoom"));
                                ui.horizontal(|ui| {
                                    ui.selectable_value(
                                        &mut self.settings.default_zoom,
                                        DefaultZoom::Fit,
                                        loc.t("settings.zoom_fit"),
                                    );
                                    ui.selectable_value(
                                        &mut self.settings.default_zoom,
                                        DefaultZoom::Actual,
                                        loc.t("settings.zoom_actual"),
                                    );
                                });
                                ui.end_row();
                                ui.label(loc.t("settings.slideshow"));
                                ui.add(
                                    egui::DragValue::new(&mut self.settings.slideshow_secs)
                                        .range(1.0..=120.0)
                                        .speed(0.1)
                                        .suffix(" s"),
                                );
                                ui.end_row();
                                ui.label(loc.t("settings.thumbnail_size"));
                                ui.add(
                                    egui::Slider::new(&mut self.settings.thumbnail_size, 64..=256)
                                        .suffix(" px"),
                                );
                                ui.end_row();
                                ui.label(loc.t("settings.thumbnail_cache"));
                                ui.add(
                                    egui::Slider::new(
                                        &mut self.settings.thumbnail_cache_mb,
                                        8..=1024,
                                    )
                                    .logarithmic(true)
                                    .suffix(" MB"),
                                );
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.label(RichText::new(loc.t("settings.export")).strong());
                        egui::Grid::new("set_export")
                            .num_columns(2)
                            .spacing([14.0, 8.0])
                            .show(ui, |ui| {
                                ui.label(loc.t("settings.default_format"));
                                egui::ComboBox::from_id_salt("def_fmt")
                                    .selected_text(self.settings.export_format.label())
                                    .show_ui(ui, |ui| {
                                        for f in ExportFormat::ALL {
                                            ui.selectable_value(
                                                &mut self.settings.export_format,
                                                f,
                                                f.label(),
                                            );
                                        }
                                    });
                                ui.end_row();
                                ui.label(loc.t("settings.default_quality"));
                                ui.add(egui::Slider::new(
                                    &mut self.settings.export_quality,
                                    1..=100,
                                ));
                                ui.end_row();
                                ui.label(loc.t("export.png_compression"));
                                egui::ComboBox::from_id_salt("def_png")
                                    .selected_text(png_label(&loc, self.settings.png_compression))
                                    .show_ui(ui, |ui| {
                                        for c in [
                                            PngCompression::Fast,
                                            PngCompression::Default,
                                            PngCompression::Best,
                                        ] {
                                            ui.selectable_value(
                                                &mut self.settings.png_compression,
                                                c,
                                                png_label(&loc, c),
                                            );
                                        }
                                    });
                                ui.end_row();
                                ui.label(loc.t("export.metadata"));
                                ui.checkbox(
                                    &mut self.settings.strip_metadata_on_export,
                                    loc.t("export.strip_metadata"),
                                );
                                ui.end_row();
                            });

                        ui.add_space(10.0);
                        ui.label(RichText::new(loc.t("settings.rendering")).strong());
                        ui.horizontal(|ui| {
                            ui.add_enabled_ui(cfg!(feature = "glow"), |ui| {
                                ui.selectable_value(
                                    &mut self.settings.backend,
                                    Backend::Glow,
                                    loc.t("settings.backend_glow"),
                                )
                            });
                            ui.add_enabled_ui(cfg!(feature = "wgpu"), |ui| {
                                ui.selectable_value(
                                    &mut self.settings.backend,
                                    Backend::Wgpu,
                                    loc.t("settings.backend_wgpu"),
                                )
                            });
                        });
                        ui.label(
                            RichText::new(
                                loc.tf("settings.backend_note", &[("active", self.active_backend)]),
                            )
                            .small()
                            .weak(),
                        );
                        if !cfg!(feature = "wgpu") || !cfg!(feature = "glow") {
                            ui.label(
                                RichText::new(loc.t("settings.backend_single"))
                                    .small()
                                    .weak(),
                            );
                        }

                        ui.add_space(10.0);
                        ui.label(RichText::new(loc.t("settings.windows")).strong());
                        if cfg!(windows) {
                            ui.label(RichText::new(loc.t("settings.windows_note")).small().weak());
                            ui.horizontal_wrapped(|ui| {
                                if ui.button(loc.t("settings.register_open_with")).clicked() {
                                    register = Some(true);
                                }
                                if ui
                                    .add_enabled(
                                        self.registered_open_with,
                                        egui::Button::new(loc.t("settings.unregister_open_with")),
                                    )
                                    .clicked()
                                {
                                    register = Some(false);
                                }
                                if ui.button(loc.t("settings.default_apps")).clicked() {
                                    if let Err(e) = crate::platform::open_default_apps_settings() {
                                        self.toast_error(&e);
                                    }
                                }
                            });
                        } else {
                            ui.label(RichText::new(loc.t("settings.windows_only")).small().weak());
                        }

                        ui.add_space(10.0);
                        ui.label(RichText::new(loc.t("settings.data")).strong());
                        ui.label(
                            RichText::new(format!(
                                "{}: {}",
                                loc.t("settings.data_dir"),
                                self.paths.data_dir.display()
                            ))
                            .small()
                            .monospace(),
                        );
                        if self.paths.portable {
                            ui.label(RichText::new(loc.t("settings.portable_on")).small().weak());
                        }
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(loc.t("settings.clear_cache")).clicked() {
                                clear_cache = true;
                            }
                            if ui.button(loc.t("settings.clear_recent")).clicked() {
                                clear_recent = true;
                            }
                            let armed = self.reset_armed.is_some();
                            let label = if armed {
                                loc.t("settings.reset_confirm")
                            } else {
                                loc.t("settings.reset")
                            };
                            if ui
                                .button(
                                    RichText::new(label).color(Color32::from_rgb(0xef, 0x6b, 0x6b)),
                                )
                                .clicked()
                            {
                                if armed {
                                    do_reset = true;
                                } else {
                                    self.reset_armed = Some(std::time::Instant::now());
                                }
                            }
                        });

                        ui.add_space(10.0);
                        egui::CollapsingHeader::new(
                            RichText::new(loc.t("settings.shortcuts")).strong(),
                        )
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(loc.t("settings.shortcuts_note"))
                                    .small()
                                    .weak(),
                            );
                            egui::Grid::new("shortcut_grid")
                                .num_columns(2)
                                .spacing([14.0, 3.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    let mut last = None;
                                    for (cmd, sc) in &self.bindings {
                                        let text = format_shortcut(sc);
                                        if last == Some(*cmd) {
                                            ui.label("");
                                        } else {
                                            ui.label(loc.t(&cmd.loc_key()));
                                        }
                                        ui.label(RichText::new(text).monospace());
                                        ui.end_row();
                                        last = Some(*cmd);
                                    }
                                });
                        });
                    });
            });

        // Effects of changed settings.
        if self.settings != before {
            self.settings.sanitize();
            self.settings_dirty = true;
            if self.settings.theme != before.theme
                || self.settings.accent != before.accent
                || self.settings.ui_scale != before.ui_scale
            {
                theme::apply(ctx, &self.settings);
            }
            if self.settings.language != before.language {
                self.apply_language();
            }
            if self.settings.thumbnail_size != before.thumbnail_size {
                self.reset_thumbnails();
            }
            self.thumbs
                .set_budget(self.settings.thumbnail_cache_mb as usize * 1024 * 1024);
        }
        if let Some(reg) = register {
            let r = if reg {
                crate::platform::register_open_with()
            } else {
                crate::platform::unregister_open_with()
            };
            match r {
                Ok(()) => {
                    self.registered_open_with = reg;
                    let m = self.t(if reg {
                        "toast.registered"
                    } else {
                        "toast.unregistered"
                    });
                    self.toast(m);
                }
                Err(e) => self.toast_error(&e),
            }
        }
        if clear_cache {
            self.loader.clear_cache();
            self.reset_thumbnails();
            let m = self.t("toast.cache_cleared");
            self.toast(m);
        }
        if clear_recent {
            self.settings.recent_files.clear();
            self.settings.recent_folders.clear();
            self.settings_dirty = true;
        }
        if do_reset {
            self.reset_armed = None;
            self.settings = Settings::default();
            theme::apply(ctx, &self.settings);
            self.apply_language();
            self.reload_bindings();
            self.reset_thumbnails();
            self.settings_dirty = true;
            let m = self.t("toast.settings_reset");
            self.toast(m);
        }
        if !open {
            self.show_settings = false;
            self.save_settings();
        }
    }

    pub fn reset_thumbnails(&mut self) {
        self.thumb_gen += 1;
        self.thumb_pending.clear();
        self.thumb_failed.clear();
        self.thumbs.clear();
        self.loader.cancel_thumbnails();
    }
}

fn png_label(loc: &crate::localization::Localizer, c: PngCompression) -> String {
    match c {
        PngCompression::Fast => loc.t("export.png_fast").to_string(),
        PngCompression::Default => loc.t("export.png_default").to_string(),
        PngCompression::Best => loc.t("export.png_best").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_names_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let p1 = unique_export_path(dir.path(), "photo", "png");
        assert!(p1.ends_with("photo-edited.png"));
        std::fs::write(&p1, b"x").unwrap();
        let p2 = unique_export_path(dir.path(), "photo", "png");
        assert!(p2.ends_with("photo-edited-2.png"));
        std::fs::write(&p2, b"x").unwrap();
        assert!(unique_export_path(dir.path(), "photo", "png").ends_with("photo-edited-3.png"));
    }
}
