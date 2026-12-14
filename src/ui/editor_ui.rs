//! Editing workspace: session state, the sidebar and the interactive canvas.

use super::canvas::{color_image, interact_view, paint_checker, paint_textured};
use super::icon_list::Icon;
use super::theme::{accent_color, is_dark};
use super::widgets::{icon_button, section_title};
use crate::app::PhotosApp;
use crate::config::Settings;
use crate::editor::adjust::Adjustments;
use crate::editor::crop::{AspectChoice, CropNorm, Handle, RectF, centered_aspect, drag};
use crate::editor::history::History;
use crate::editor::{EditState, ResizeFilter, ResizeSpec, validate_output_size};
use crate::export::{ExportFormat, ExportOptions};
use crate::ui::keymap::Command;
use crate::viewer::loader::{EventSender, PreviewWorker};
use crate::viewer::transform::Dihedral;
use crate::viewer::zoom::ViewState;
use eframe::egui::{
    self, Color32, CursorIcon, Painter, Pos2, Rect, Response, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, pos2, vec2,
};
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;

pub struct EditorSession {
    pub source_path: PathBuf,
    pub source: Arc<RgbaImage>,
    pub animated: bool,
    pub has_alpha: bool,
    pub history: History,
    pub state: EditState,
    /// State at the last successful export (clean baseline), if any.
    saved_state: Option<EditState>,
    pub view: ViewState,
    worker: PreviewWorker,
    generation: u64,
    last_requested: Option<EditState>,
    pending_logical: (u64, (u32, u32)),
    shown_logical: Option<(u32, u32)>,
    pub preview_tex: Option<TextureHandle>,
    original_tex: Option<TextureHandle>,
    original_requested: bool,
    pub compare: bool,
    pub crop_tool: bool,
    pub crop_rect: RectF,
    pub aspect: AspectChoice,
    pub custom_w: f32,
    pub custom_h: f32,
    active_handle: Option<Handle>,
    pub resize_percent_mode: bool,
    pub resize_percent: f32,
    pub resize_w: u32,
    pub resize_h: u32,
    pub resize_lock: bool,
    pub resize_filter: ResizeFilter,
    pub export_opts: ExportOptions,
    pub export_token: u64,
    pub exporting: bool,
    pub estimate_token: u64,
    pub estimate_busy: bool,
    pub estimate: Option<Result<usize, String>>,
    pub sender: EventSender,
}

impl EditorSession {
    pub fn new(
        path: PathBuf,
        source: Arc<RgbaImage>,
        animated: bool,
        has_alpha: bool,
        initial_transform: Dihedral,
        sender: EventSender,
        settings: &Settings,
    ) -> Self {
        let state = EditState {
            transform: initial_transform,
            ..Default::default()
        };
        let (cw, ch) = state.cropped_size(source.width(), source.height());
        // Default export format: same as the source when possible, otherwise the user's default.
        let fmt = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(ExportFormat::from_extension)
            .unwrap_or(settings.export_format);
        Self {
            source_path: path,
            source,
            animated,
            has_alpha,
            history: History::new(state.clone()),
            state,
            saved_state: None,
            view: ViewState::default(),
            worker: PreviewWorker::new(sender.clone()),
            generation: 0,
            last_requested: None,
            pending_logical: (0, (cw, ch)),
            shown_logical: None,
            preview_tex: None,
            original_tex: None,
            original_requested: false,
            compare: false,
            crop_tool: false,
            crop_rect: RectF {
                x0: 0.0,
                y0: 0.0,
                x1: cw as f32,
                y1: ch as f32,
            },
            aspect: AspectChoice::Free,
            custom_w: 16.0,
            custom_h: 10.0,
            active_handle: None,
            resize_percent_mode: false,
            resize_percent: 100.0,
            resize_w: cw,
            resize_h: ch,
            resize_lock: true,
            resize_filter: ResizeFilter::Lanczos3,
            export_opts: ExportOptions {
                format: fmt,
                jpeg_quality: settings.export_quality,
                png_compression: settings.png_compression,
                strip_metadata: settings.strip_metadata_on_export,
            },
            export_token: 0,
            exporting: false,
            estimate_token: 0,
            estimate_busy: false,
            estimate: None,
            sender,
        }
    }

    pub fn is_dirty(&self) -> bool {
        match &self.saved_state {
            Some(s) => self.state != *s,
            None => !self.state.is_identity(),
        }
    }

    pub fn mark_exported(&mut self) {
        self.saved_state = Some(self.state.clone());
    }

    pub fn transformed_dims(&self) -> (u32, u32) {
        self.state
            .transform
            .output_size(self.source.width(), self.source.height())
    }

    /// Full-resolution size of what the canvas currently shows.
    pub fn logical_dims(&self) -> (u32, u32) {
        if let (Some(d), Some(_)) = (self.shown_logical, self.preview_tex.as_ref()) {
            return d;
        }
        self.computed_logical()
    }

    fn computed_logical(&self) -> (u32, u32) {
        if self.crop_tool {
            self.transformed_dims()
        } else {
            self.state
                .cropped_size(self.source.width(), self.source.height())
        }
    }

    pub fn output_dims(&self) -> (u32, u32) {
        self.state
            .output_size(self.source.width(), self.source.height())
    }

    /// State used for the live preview: no resize (done only on export), no crop while cropping.
    fn preview_state(&self) -> EditState {
        let mut s = self.state.clone();
        s.resize = None;
        if self.crop_tool {
            s.crop = None;
        }
        s
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.pointer.any_down()) {
            self.history.commit(self.state.clone());
        }
        let want = self.preview_state();
        if self.last_requested.as_ref() != Some(&want) {
            self.generation += 1;
            let logical = if self.crop_tool {
                self.transformed_dims()
            } else {
                want.cropped_size(self.source.width(), self.source.height())
            };
            self.pending_logical = (self.generation, logical);
            self.worker
                .request(self.generation, self.source.clone(), want.clone(), false);
            self.last_requested = Some(want);
        }
        if self.compare && self.original_tex.is_none() && !self.original_requested {
            self.original_requested = true;
            self.worker
                .request(0, self.source.clone(), EditState::default(), true);
        }
        // Keep the resize fields in step with the crop while no custom size is set.
        if self.state.resize.is_none() {
            let (cw, ch) = self
                .state
                .cropped_size(self.source.width(), self.source.height());
            self.resize_w = cw;
            self.resize_h = ch;
            self.resize_percent = 100.0;
        }
    }

    pub fn on_preview(
        &mut self,
        ctx: &egui::Context,
        generation: u64,
        image: RgbaImage,
        original: bool,
    ) {
        if original {
            let ci = color_image(&image);
            self.original_tex =
                Some(ctx.load_texture("editor-original", ci, TextureOptions::LINEAR));
            return;
        }
        if generation != self.generation {
            return;
        }
        let ci = color_image(&image);
        match self.preview_tex.as_mut() {
            Some(t) => t.set(ci, TextureOptions::LINEAR),
            None => {
                self.preview_tex =
                    Some(ctx.load_texture("editor-preview", ci, TextureOptions::LINEAR))
            }
        }
        if self.pending_logical.0 == generation {
            self.shown_logical = Some(self.pending_logical.1);
        }
    }

    pub fn on_estimate(&mut self, token: u64, result: Result<usize, String>) {
        if token == self.estimate_token {
            self.estimate_busy = false;
            self.estimate = Some(result);
        }
    }

    fn after_state_replaced(&mut self) {
        self.crop_tool = false;
        self.estimate = None;
        self.sync_crop_rect();
    }

    fn sync_crop_rect(&mut self) {
        let (tw, th) = self.transformed_dims();
        self.crop_rect = match self.state.crop {
            Some(c) => c.to_rect_f(tw, th),
            None => RectF {
                x0: 0.0,
                y0: 0.0,
                x1: tw as f32,
                y1: th as f32,
            },
        };
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.history.undo().cloned() {
            self.state = s;
            self.after_state_replaced();
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.history.redo().cloned() {
            self.state = s;
            self.after_state_replaced();
        }
    }

    pub fn reset_all(&mut self) {
        self.state = EditState::default();
        self.history.reset_all();
        self.after_state_replaced();
    }

    pub fn apply_transform(&mut self, op: Dihedral) {
        self.state.transform = op.after(self.state.transform);
        self.state.crop = None;
        self.state.resize = None;
        self.sync_crop_rect();
        self.estimate = None;
    }

    pub fn start_crop_tool(&mut self) {
        self.crop_tool = true;
        self.sync_crop_rect();
        if let Some(a) = self
            .aspect
            .ratio(self.transformed_dims().0, self.transformed_dims().1)
        {
            if self.state.crop.is_none() {
                let (tw, th) = self.transformed_dims();
                self.crop_rect = centered_aspect(tw as f32, th as f32, a);
            }
        }
    }

    pub fn cancel_crop_tool(&mut self) {
        self.crop_tool = false;
        self.sync_crop_rect();
    }

    pub fn apply_crop(&mut self) {
        let (tw, th) = self.transformed_dims();
        let norm = CropNorm::from_pixel_rect(self.crop_rect, tw, th);
        self.state.crop = if norm.to_pixels(tw, th).size() == (tw, th) {
            None
        } else {
            Some(norm)
        };
        self.state.resize = None;
        self.crop_tool = false;
        self.estimate = None;
    }

    pub fn reset_crop(&mut self) {
        self.state.crop = None;
        self.state.resize = None;
        self.sync_crop_rect();
    }

    fn set_aspect(&mut self, choice: AspectChoice) {
        self.aspect = choice;
        if self.crop_tool {
            let (tw, th) = self.transformed_dims();
            if let Some(a) = choice.ratio(tw, th) {
                // Largest rectangle with the new ratio that fits inside the current selection's centre.
                let (cx, cy) = (self.crop_rect.cx(), self.crop_rect.cy());
                let max = centered_aspect(tw as f32, th as f32, a);
                let (mut w, mut h) = (max.w(), max.h());
                let cur_w = self.crop_rect.w().max(8.0);
                if cur_w < w {
                    w = cur_w;
                    h = w / a;
                }
                let x0 = (cx - w / 2.0).clamp(0.0, tw as f32 - w);
                let y0 = (cy - h / 2.0).clamp(0.0, th as f32 - h);
                self.crop_rect = RectF {
                    x0,
                    y0,
                    x1: x0 + w,
                    y1: y0 + h,
                };
            }
        }
    }

    /// Applies the resize fields to the state.
    fn commit_resize(&mut self, from_percent: bool) {
        let (cw, ch) = self
            .state
            .cropped_size(self.source.width(), self.source.height());
        if from_percent {
            self.resize_w = ((cw as f32 * self.resize_percent / 100.0).round() as u32).max(1);
            self.resize_h = ((ch as f32 * self.resize_percent / 100.0).round() as u32).max(1);
        }
        self.state.resize = if (self.resize_w, self.resize_h) == (cw, ch)
            || !validate_output_size(self.resize_w, self.resize_h)
        {
            None
        } else {
            Some(ResizeSpec {
                width: self.resize_w,
                height: self.resize_h,
                filter: self.resize_filter,
            })
        };
        self.estimate = None;
    }
}

fn handle_cursor(h: Handle) -> CursorIcon {
    match h {
        Handle::TopLeft | Handle::BottomRight => CursorIcon::ResizeNwSe,
        Handle::TopRight | Handle::BottomLeft => CursorIcon::ResizeNeSw,
        Handle::Top | Handle::Bottom => CursorIcon::ResizeVertical,
        Handle::Left | Handle::Right => CursorIcon::ResizeHorizontal,
        Handle::Move => CursorIcon::Grab,
    }
}

fn handle_points(r: Rect) -> [(Handle, Pos2); 8] {
    [
        (Handle::TopLeft, r.left_top()),
        (Handle::Top, pos2(r.center().x, r.min.y)),
        (Handle::TopRight, r.right_top()),
        (Handle::Right, pos2(r.max.x, r.center().y)),
        (Handle::BottomRight, r.right_bottom()),
        (Handle::Bottom, pos2(r.center().x, r.max.y)),
        (Handle::BottomLeft, r.left_bottom()),
        (Handle::Left, pos2(r.min.x, r.center().y)),
    ]
}

fn hit_test(cr: Rect, p: Pos2) -> Option<Handle> {
    let mut best: Option<(f32, Handle)> = None;
    for (h, hp) in handle_points(cr) {
        let d = hp.distance(p);
        if d <= 14.0 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, h));
        }
    }
    best.map(|(_, h)| h)
        .or_else(|| cr.contains(p).then_some(Handle::Move))
}

fn adj_slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    suffix: &str,
    reset_tip: &str,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let r = ui.add(
            egui::Slider::new(value, range)
                .suffix(suffix)
                .fixed_decimals(if suffix.is_empty() { 2 } else { 0 }),
        );
        if r.double_clicked() {
            *value = default;
        }
        let changed = (*value - default).abs() > f32::EPSILON;
        if ui
            .add_enabled(changed, egui::Button::new("↺").small())
            .on_hover_text(reset_tip)
            .clicked()
        {
            *value = default;
        }
    });
    ui.end_row();
}

impl PhotosApp {
    pub fn ui_editor_panel(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(mut ed) = self.editor.take() else {
            return;
        };
        let mut deferred: Option<Command> = None;
        self.editor_panel_contents(ui, ctx, &mut ed, &mut deferred);
        self.editor = Some(ed);
        match deferred {
            Some(Command::Save) => self.save_command(ctx),
            Some(Command::SaveAs) => self.save_as_command(ctx),
            Some(Command::ToggleEditor) => self.request_close_editor(),
            Some(_) => {}
            None => {}
        }
    }

    fn editor_panel_contents(
        &mut self,
        ui: &mut Ui,
        _ctx: &egui::Context,
        ed: &mut EditorSession,
        deferred: &mut Option<Command>,
    ) {
        let loc = self.loc.clone();
        let accent = accent_color(&self.settings);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(loc.t("editor.title"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            &self.icons,
                            ui,
                            Icon::Close,
                            loc.t("editor.close"),
                            true,
                            false,
                            accent,
                        )
                        .clicked()
                        {
                            *deferred = Some(Command::ToggleEditor);
                        }
                    });
                });
                if ed.animated {
                    ui.label(
                        egui::RichText::new(loc.t("editor.animated_warning"))
                            .color(Color32::from_rgb(0xe0, 0xa0, 0x30))
                            .small(),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if icon_button(
                        &self.icons,
                        ui,
                        Icon::Undo,
                        loc.t("editor.undo"),
                        ed.history.can_undo(),
                        false,
                        accent,
                    )
                    .clicked()
                    {
                        ed.undo();
                    }
                    if icon_button(
                        &self.icons,
                        ui,
                        Icon::Redo,
                        loc.t("editor.redo"),
                        ed.history.can_redo(),
                        false,
                        accent,
                    )
                    .clicked()
                    {
                        ed.redo();
                    }
                    if icon_button(
                        &self.icons,
                        ui,
                        Icon::Reset,
                        loc.t("editor.reset_all"),
                        !ed.state.is_identity(),
                        false,
                        accent,
                    )
                    .clicked()
                    {
                        ed.reset_all();
                    }
                    if icon_button(
                        &self.icons,
                        ui,
                        Icon::Compare,
                        loc.t("editor.compare"),
                        true,
                        ed.compare,
                        accent,
                    )
                    .clicked()
                    {
                        ed.compare = !ed.compare;
                    }
                });

                // ---- Transform ----
                section_title(ui, loc.t("editor.transform"));
                ui.horizontal_wrapped(|ui| {
                    for (icon, tip, op) in [
                        (Icon::RotateCcw, "editor.rotate_ccw", Dihedral::ROT_CCW),
                        (Icon::RotateCw, "editor.rotate_cw", Dihedral::ROT_CW),
                        (Icon::Reset, "editor.rotate_180", Dihedral::ROT_180),
                        (Icon::FlipH, "editor.flip_h", Dihedral::FLIP_H),
                        (Icon::FlipV, "editor.flip_v", Dihedral::FLIP_V),
                    ] {
                        if icon_button(&self.icons, ui, icon, loc.t(tip), true, false, accent)
                            .clicked()
                        {
                            ed.apply_transform(op);
                        }
                    }
                });

                // ---- Crop ----
                ui.add_space(6.0);
                egui::CollapsingHeader::new(egui::RichText::new(loc.t("editor.crop")).strong())
                    .default_open(true)
                    .show(ui, |ui| {
                        let (tw, th) = ed.transformed_dims();
                        let current = ed.aspect;
                        egui::ComboBox::from_id_salt("aspect")
                            .selected_text(aspect_label(&loc, current))
                            .show_ui(ui, |ui| {
                                let options = [
                                    AspectChoice::Free,
                                    AspectChoice::Original,
                                    AspectChoice::Square,
                                    AspectChoice::R4x3,
                                    AspectChoice::R3x2,
                                    AspectChoice::R16x9,
                                    AspectChoice::R9x16,
                                    AspectChoice::Custom(ed.custom_w, ed.custom_h),
                                ];
                                for o in options {
                                    let selected = std::mem::discriminant(&o)
                                        == std::mem::discriminant(&current);
                                    if ui
                                        .selectable_label(selected, aspect_label(&loc, o))
                                        .clicked()
                                    {
                                        ed.set_aspect(o);
                                    }
                                }
                            });
                        if let AspectChoice::Custom(..) = ed.aspect {
                            ui.horizontal(|ui| {
                                let a = ui.add(
                                    egui::DragValue::new(&mut ed.custom_w)
                                        .range(0.1..=100.0)
                                        .speed(0.1),
                                );
                                ui.label(":");
                                let b = ui.add(
                                    egui::DragValue::new(&mut ed.custom_h)
                                        .range(0.1..=100.0)
                                        .speed(0.1),
                                );
                                if a.changed() || b.changed() {
                                    ed.set_aspect(AspectChoice::Custom(ed.custom_w, ed.custom_h));
                                }
                            });
                        }
                        if ed.crop_tool {
                            ui.label(
                                egui::RichText::new(loc.tf(
                                    "editor.crop_size",
                                    &[
                                        ("w", &ed.crop_rect.w().round().to_string()),
                                        ("h", &ed.crop_rect.h().round().to_string()),
                                    ],
                                ))
                                .monospace(),
                            );
                            ui.horizontal(|ui| {
                                if ui.button(loc.t("editor.crop_apply")).clicked() {
                                    ed.apply_crop();
                                }
                                if ui.button(loc.t("editor.crop_cancel")).clicked() {
                                    ed.cancel_crop_tool();
                                }
                                if ui.button(loc.t("editor.crop_reset")).clicked() {
                                    let a = ed.aspect.ratio(tw, th);
                                    ed.crop_rect = match a {
                                        Some(a) => centered_aspect(tw as f32, th as f32, a),
                                        None => RectF {
                                            x0: 0.0,
                                            y0: 0.0,
                                            x1: tw as f32,
                                            y1: th as f32,
                                        },
                                    };
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if ui.button(loc.t("editor.crop_start")).clicked() {
                                    ed.start_crop_tool();
                                }
                                if ui
                                    .add_enabled(
                                        ed.state.crop.is_some(),
                                        egui::Button::new(loc.t("editor.crop_reset")),
                                    )
                                    .clicked()
                                {
                                    ed.reset_crop();
                                }
                            });
                            if ed.state.crop.is_some() {
                                let (cw, ch) =
                                    ed.state.cropped_size(ed.source.width(), ed.source.height());
                                ui.label(
                                    egui::RichText::new(loc.tf(
                                        "editor.crop_size",
                                        &[("w", &cw.to_string()), ("h", &ch.to_string())],
                                    ))
                                    .monospace()
                                    .weak(),
                                );
                            }
                        }
                    });

                // ---- Resize ----
                egui::CollapsingHeader::new(egui::RichText::new(loc.t("editor.resize")).strong())
                    .default_open(false)
                    .show(ui, |ui| {
                        let (cw, ch) = ed.state.cropped_size(ed.source.width(), ed.source.height());
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut ed.resize_percent_mode,
                                false,
                                loc.t("editor.resize_pixels"),
                            );
                            ui.selectable_value(
                                &mut ed.resize_percent_mode,
                                true,
                                loc.t("editor.resize_percent"),
                            );
                        });
                        if ed.resize_percent_mode {
                            let r = ui.add(
                                egui::DragValue::new(&mut ed.resize_percent)
                                    .range(1.0..=800.0)
                                    .speed(0.5)
                                    .suffix(" %"),
                            );
                            if r.changed() {
                                ed.commit_resize(true);
                            }
                        } else {
                            let aspect = cw as f32 / ch.max(1) as f32;
                            ui.horizontal(|ui| {
                                ui.label(loc.t("editor.width"));
                                let rw = ui.add(
                                    egui::DragValue::new(&mut ed.resize_w)
                                        .range(1..=crate::editor::MAX_OUTPUT_DIMENSION)
                                        .suffix(" px"),
                                );
                                ui.label(loc.t("editor.height"));
                                let rh = ui.add(
                                    egui::DragValue::new(&mut ed.resize_h)
                                        .range(1..=crate::editor::MAX_OUTPUT_DIMENSION)
                                        .suffix(" px"),
                                );
                                if rw.changed() && ed.resize_lock {
                                    ed.resize_h = ((ed.resize_w as f32 / aspect).round() as u32)
                                        .clamp(1, crate::editor::MAX_OUTPUT_DIMENSION);
                                } else if rh.changed() && ed.resize_lock {
                                    ed.resize_w = ((ed.resize_h as f32 * aspect).round() as u32)
                                        .clamp(1, crate::editor::MAX_OUTPUT_DIMENSION);
                                }
                                if rw.changed() || rh.changed() {
                                    ed.commit_resize(false);
                                }
                            });
                            ui.checkbox(&mut ed.resize_lock, loc.t("editor.lock_aspect"));
                        }
                        let before = ed.resize_filter;
                        egui::ComboBox::from_id_salt("filter")
                            .selected_text(loc.t(ed.resize_filter.loc_key()))
                            .show_ui(ui, |ui| {
                                for f in ResizeFilter::ALL {
                                    ui.selectable_value(
                                        &mut ed.resize_filter,
                                        f,
                                        loc.t(f.loc_key()),
                                    );
                                }
                            });
                        if before != ed.resize_filter {
                            ed.commit_resize(ed.resize_percent_mode);
                        }
                        let (ow, oh) = ed.output_dims();
                        ui.label(
                            egui::RichText::new(loc.tf(
                                "editor.output_size",
                                &[("w", &ow.to_string()), ("h", &oh.to_string())],
                            ))
                            .monospace(),
                        );
                        if !validate_output_size(ed.resize_w, ed.resize_h) {
                            ui.label(
                                egui::RichText::new(loc.t("editor.resize_too_large"))
                                    .color(Color32::from_rgb(0xef, 0x6b, 0x6b)),
                            );
                        }
                        if ui
                            .add_enabled(
                                ed.state.resize.is_some(),
                                egui::Button::new(loc.t("editor.resize_reset")),
                            )
                            .clicked()
                        {
                            ed.state.resize = None;
                        }
                    });

                // ---- Adjustments ----
                egui::CollapsingHeader::new(
                    egui::RichText::new(loc.t("editor.adjustments")).strong(),
                )
                .default_open(true)
                .show(ui, |ui| {
                    let tip = loc.t("editor.reset_slider");
                    let a: &mut Adjustments = &mut ed.state.adjustments;
                    egui::Grid::new("adjust_grid")
                        .num_columns(1)
                        .spacing([8.0, 2.0])
                        .show(ui, |ui| {
                            adj_slider(
                                ui,
                                loc.t("adj.brightness"),
                                &mut a.brightness,
                                -100.0..=100.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.contrast"),
                                &mut a.contrast,
                                -100.0..=100.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.saturation"),
                                &mut a.saturation,
                                -100.0..=100.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.exposure"),
                                &mut a.exposure,
                                -3.0..=3.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.gamma"),
                                &mut a.gamma,
                                0.2..=3.0,
                                1.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.hue"),
                                &mut a.hue,
                                -180.0..=180.0,
                                0.0,
                                "°",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.sharpness"),
                                &mut a.sharpness,
                                0.0..=100.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.temperature"),
                                &mut a.temperature,
                                -100.0..=100.0,
                                0.0,
                                "",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.grayscale"),
                                &mut a.grayscale,
                                0.0..=100.0,
                                0.0,
                                " %",
                                tip,
                            );
                            adj_slider(
                                ui,
                                loc.t("adj.sepia"),
                                &mut a.sepia,
                                0.0..=100.0,
                                0.0,
                                " %",
                                tip,
                            );
                        });
                    ui.checkbox(&mut a.invert, loc.t("adj.invert"));
                    if ui
                        .add_enabled(
                            !a.is_identity(),
                            egui::Button::new(loc.t("editor.reset_adjustments")),
                        )
                        .clicked()
                    {
                        *a = Adjustments::default();
                    }
                });

                // ---- Save / export ----
                ui.add_space(8.0);
                ui.separator();
                section_title(ui, loc.t("editor.save_section"));
                ui.label(
                    egui::RichText::new(loc.t("editor.original_safe"))
                        .small()
                        .weak(),
                );
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            ed.is_dirty() && !ed.exporting,
                            egui::Button::new(loc.t("editor.save_overwrite")),
                        )
                        .clicked()
                    {
                        *deferred = Some(Command::Save);
                    }
                    if ui
                        .add_enabled(!ed.exporting, egui::Button::new(loc.t("editor.save_as")))
                        .clicked()
                    {
                        *deferred = Some(Command::SaveAs);
                    }
                });
                if ed.exporting {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(loc.t("editor.exporting"));
                    });
                }
            });
    }

    pub fn paint_editor_canvas(
        &mut self,
        ui: &mut Ui,
        canvas: Rect,
        resp: &Response,
        painter: &Painter,
    ) {
        let Some(mut ed) = self.editor.take() else {
            return;
        };
        let dark = is_dark(ui.ctx());
        let accent = accent_color(&self.settings);
        let (dw, dh) = ed.logical_dims();
        let (_scale, rect) = interact_view(
            ui,
            resp,
            canvas,
            &mut ed.view,
            dw as f32,
            dh as f32,
            !ed.crop_tool,
        );

        let showing_original = ed.compare && ed.original_tex.is_some();
        let tex = if showing_original {
            ed.original_tex.as_ref()
        } else {
            ed.preview_tex.as_ref()
        };
        match tex {
            Some(t) => {
                let draw_rect = if showing_original {
                    let (sw, sh) = (ed.source.width() as f32, ed.source.height() as f32);
                    let k = (rect.width() / sw).min(rect.height() / sh);
                    Rect::from_center_size(rect.center(), vec2(sw * k, sh * k))
                } else {
                    rect
                };
                if ed.has_alpha {
                    paint_checker(painter, &self.checker, draw_rect, canvas, dark);
                }
                paint_textured(painter, t.id(), draw_rect, Dihedral::IDENTITY);
            }
            None => {
                painter.text(
                    canvas.center(),
                    egui::Align2::CENTER_CENTER,
                    self.loc.t("status.loading"),
                    egui::FontId::proportional(16.0),
                    Color32::GRAY,
                );
            }
        }
        if showing_original {
            let badge =
                Rect::from_min_size(canvas.left_top() + vec2(12.0, 12.0), vec2(120.0, 26.0));
            painter.rect_filled(badge, 8, accent);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                self.loc.t("editor.original_badge"),
                egui::FontId::proportional(14.0),
                Color32::WHITE,
            );
        }
        if ed.crop_tool && !showing_original {
            self.paint_crop_overlay(ui, painter, resp, rect, &mut ed, accent);
        }
        self.editor = Some(ed);
    }

    fn paint_crop_overlay(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        resp: &Response,
        img_rect: Rect,
        ed: &mut EditorSession,
        accent: Color32,
    ) {
        let (tw, th) = ed.transformed_dims();
        let (twf, thf) = (tw as f32, th as f32);
        let to_screen = |x: f32, y: f32| {
            pos2(
                img_rect.min.x + x / twf * img_rect.width(),
                img_rect.min.y + y / thf * img_rect.height(),
            )
        };
        let cr = Rect::from_min_max(
            to_screen(ed.crop_rect.x0, ed.crop_rect.y0),
            to_screen(ed.crop_rect.x1, ed.crop_rect.y1),
        );

        // Dim everything outside the selection.
        let shade = Color32::from_black_alpha(150);
        painter.rect_filled(
            Rect::from_min_max(img_rect.min, pos2(img_rect.max.x, cr.min.y)),
            0.0,
            shade,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(img_rect.min.x, cr.max.y), img_rect.max),
            0.0,
            shade,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(img_rect.min.x, cr.min.y), pos2(cr.min.x, cr.max.y)),
            0.0,
            shade,
        );
        painter.rect_filled(
            Rect::from_min_max(pos2(cr.max.x, cr.min.y), pos2(img_rect.max.x, cr.max.y)),
            0.0,
            shade,
        );
        // Rule-of-thirds guides.
        let guide = Stroke::new(1.0, Color32::from_white_alpha(70));
        for k in 1..3 {
            let f = k as f32 / 3.0;
            painter.line_segment(
                [
                    pos2(cr.min.x + cr.width() * f, cr.min.y),
                    pos2(cr.min.x + cr.width() * f, cr.max.y),
                ],
                guide,
            );
            painter.line_segment(
                [
                    pos2(cr.min.x, cr.min.y + cr.height() * f),
                    pos2(cr.max.x, cr.min.y + cr.height() * f),
                ],
                guide,
            );
        }
        painter.rect_stroke(cr, 0.0, Stroke::new(2.0, accent), StrokeKind::Outside);
        for (_, p) in handle_points(cr) {
            let r = Rect::from_center_size(p, vec2(11.0, 11.0));
            painter.rect_filled(r, 3, Color32::WHITE);
            painter.rect_stroke(r, 3, Stroke::new(1.5, accent), StrokeKind::Inside);
        }

        // Interaction
        let hover = resp.hover_pos().and_then(|p| hit_test(cr, p));
        if let Some(h) = ed.active_handle.or(hover) {
            ui.ctx().set_cursor_icon(handle_cursor(h));
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin());
            ed.active_handle = origin.and_then(|p| hit_test(cr, p));
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            if let Some(h) = ed.active_handle {
                let d = resp.drag_delta();
                let (dx, dy) = (d.x * twf / img_rect.width(), d.y * thf / img_rect.height());
                let aspect = ed.aspect.ratio(tw, th);
                ed.crop_rect = drag(ed.crop_rect, h, dx, dy, aspect, twf, thf);
            }
        }
        if resp.drag_stopped() {
            ed.active_handle = None;
        }
    }
}

fn aspect_label(loc: &crate::localization::Localizer, a: AspectChoice) -> String {
    match a {
        AspectChoice::Free => loc.t("aspect.free").to_string(),
        AspectChoice::Original => loc.t("aspect.original").to_string(),
        AspectChoice::Square => "1:1".into(),
        AspectChoice::R4x3 => "4:3".into(),
        AspectChoice::R3x2 => "3:2".into(),
        AspectChoice::R16x9 => "16:9".into(),
        AspectChoice::R9x16 => "9:16".into(),
        AspectChoice::Custom(..) => loc.t("aspect.custom").to_string(),
    }
}
