//! Properties and details panel.

use super::icon_list::Icon;
use super::widgets::{icon_text_button, small_icon_button};
use crate::app::PhotosApp;
use eframe::egui::{self, RichText, Ui};

impl PhotosApp {
    pub fn ui_properties(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let loc = self.loc.clone();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.heading(loc.t("props.title"));
        });
        let Some(cur) = self.cur.as_ref() else {
            ui.add_space(8.0);
            ui.label(RichText::new(loc.t("props.no_image")).weak());
            return;
        };
        let loaded = cur.loaded.clone();
        let checksum = cur.checksum.clone();
        let checksum_busy = cur.checksum_busy;
        let na = loc.t("common.not_available");
        let mut start_checksum = false;
        let mut export_kind: Option<bool> = None; // Some(true) = JSON, Some(false) = TXT

        ui.horizontal_wrapped(|ui| {
            if icon_text_button(&self.icons, ui, Icon::Copy, loc.t("props.copy_all"), true)
                .clicked()
            {
                ctx.copy_text(loaded.metadata.to_text(&loc));
                let m = loc.t("toast.props_copied").to_string();
                self.toast = Some(crate::app::Toast {
                    text: m,
                    until: std::time::Instant::now() + std::time::Duration::from_millis(2500),
                });
            }
            if ui.button(loc.t("props.export_json")).clicked() {
                export_kind = Some(true);
            }
            if ui.button(loc.t("props.export_txt")).clicked() {
                export_kind = Some(false);
            }
        });
        ui.separator();

        // Width left for the value column: panel width minus label column, copy button and padding.
        let value_w = (ui.available_width() - 150.0 - 22.0 - 40.0).max(90.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for section in &loaded.metadata.sections {
                    let title = loc.t(&format!("section.{}", section.id)).to_string();
                    egui::CollapsingHeader::new(RichText::new(title).strong())
                        .default_open(true)
                        .id_salt(("props", section.id))
                        .show(ui, |ui| {
                            egui::Grid::new(("props_grid", section.id))
                                .num_columns(3)
                                .spacing([8.0, 4.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    for p in &section.props {
                                        ui.label(
                                            RichText::new(loc.t(&format!("prop.{}", p.id))).weak(),
                                        );
                                        let mut value: Option<String> = p.value.clone();
                                        if p.id == "sha256" {
                                            value = checksum.clone();
                                        } else if let Some(v) = &value {
                                            // Values like "yes"/"no" are translated; everything else is shown verbatim.
                                            if let Some(rest) = v.strip_prefix("yes (") {
                                                value = Some(format!(
                                                    "{} ({}",
                                                    loc.t("common.yes"),
                                                    rest
                                                ));
                                            } else if matches!(v.as_str(), "yes" | "no") {
                                                value =
                                                    Some(loc.t(&format!("common.{v}")).to_string());
                                            }
                                        }
                                        match &value {
                                            Some(v) => {
                                                ui.scope(|ui| {
                                                    ui.set_width(value_w);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(v).monospace(),
                                                        )
                                                        .wrap(),
                                                    );
                                                });
                                                if small_icon_button(
                                                    &self.icons,
                                                    ui,
                                                    Icon::Copy,
                                                    loc.t("props.copy_value"),
                                                )
                                                .clicked()
                                                {
                                                    ctx.copy_text(v.clone());
                                                }
                                            }
                                            None if p.id == "sha256" => {
                                                if checksum_busy {
                                                    ui.spinner();
                                                } else if ui
                                                    .button(loc.t("props.calculate"))
                                                    .clicked()
                                                {
                                                    start_checksum = true;
                                                }
                                                ui.label("");
                                            }
                                            None => {
                                                ui.label(RichText::new(na).weak().italics());
                                                ui.label("");
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                            if section.id == "gps" {
                                if let Some((lat, lon)) = loaded.metadata.gps {
                                    if ui.button(loc.t("props.copy_coordinates")).clicked() {
                                        ctx.copy_text(format!("{lat:.6}, {lon:.6}"));
                                    }
                                    ui.label(
                                        RichText::new(loc.t("props.gps_privacy")).small().weak(),
                                    );
                                }
                            }
                        });
                }
            });

        if start_checksum {
            if let Some(c) = self.cur.as_mut() {
                c.checksum_busy = true;
                self.loader.checksum(c.loaded.image.path.clone());
            }
        }
        if let Some(json) = export_kind {
            self.export_metadata_file(json);
        }
    }

    fn export_metadata_file(&mut self, json: bool) {
        let Some(cur) = self.cur.as_ref() else { return };
        let stem = cur
            .loaded
            .image
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "image".into());
        let (ext, label) = if json {
            ("json", "JSON")
        } else {
            ("txt", "TXT")
        };
        let mut metadata = cur.loaded.metadata.clone();
        if let Some(sum) = &cur.checksum {
            metadata.set("sha256", sum.clone());
        }
        let content = if json {
            metadata.to_json()
        } else {
            metadata.to_text(&self.loc)
        };
        let dlg = rfd::FileDialog::new()
            .set_title(self.t("props.export_title"))
            .set_file_name(format!("{stem}-metadata.{ext}"))
            .add_filter(label, &[ext]);
        if let Some(path) = dlg.save_file() {
            match std::fs::write(&path, content) {
                Ok(()) => {
                    let m = self.t("toast.metadata_exported");
                    self.toast(m);
                }
                Err(e) => self.toast_error(&e.into()),
            }
        }
    }
}
