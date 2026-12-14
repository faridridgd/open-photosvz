//! Application state, event handling and commands.

use crate::config::{AppPaths, DefaultZoom, Settings};
use crate::errors::AppError;
use crate::export::ExportFormat;
use crate::gallery::{ThumbCache, scan_folder};
use crate::localization::Localizer;
use crate::ui::editor_ui::EditorSession;
use crate::ui::icons::IconSet;
use crate::ui::keymap::{Command, bindings_with_overrides};
use crate::ui::theme;
use crate::viewer::decode::{is_planned_path, is_supported_path};
use crate::viewer::loader::{
    AppEvent, EventSender, Loaded, Loader, event_channel, spawn_clipboard_render,
};
use crate::viewer::transform::Dihedral;
use crate::viewer::zoom::{ViewState, ZoomMode};
use eframe::egui::{
    self, ColorImage, KeyboardShortcut, TextureHandle, TextureOptions, ViewportCommand,
};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Viewer,
    Editor,
}

pub struct CurrentImage {
    pub loaded: Arc<Loaded>,
    pub level_tex: Vec<Option<TextureHandle>>,
    /// Whether `level_tex[0]` currently uses nearest-neighbour magnification (high zoom).
    pub level0_nearest: bool,
    pub frame_tex: Option<TextureHandle>,
    pub shown_frame: Option<usize>,
    pub frame: usize,
    pub frame_started: Instant,
    pub playing: bool,
    pub checksum: Option<String>,
    pub checksum_busy: bool,
}

pub struct ErrorInfo {
    pub key: &'static str,
    pub detail: String,
    pub path: Option<PathBuf>,
}

pub struct Toast {
    pub text: String,
    pub until: Instant,
}

#[derive(Clone, Debug)]
pub enum PendingAction {
    Goto(usize),
    OpenPath(PathBuf),
    CloseEditor,
    Quit,
}

pub enum Confirm {
    /// Overwrite the original file with the edited image.
    OverwriteOriginal,
    /// Throw away unsaved edits and continue with the pending action.
    DiscardEdits(PendingAction),
}

#[derive(Default)]
pub struct ExportDialog {
    pub open: bool,
    /// `true`: "Export as new image" (auto-named file); `false`: "Save As" (file dialog).
    pub auto_name: bool,
}

pub struct PhotosApp {
    pub settings: Settings,
    pub paths: AppPaths,
    pub loc: Arc<Localizer>,
    pub icons: IconSet,
    pub bindings: Vec<(Command, KeyboardShortcut)>,
    pub loader: Loader,
    pub sender: EventSender,
    events: Receiver<AppEvent>,
    pub checker: TextureHandle,

    pub files: Vec<PathBuf>,
    pub index: Option<usize>,
    pub thumbs: ThumbCache,
    pub thumb_pending: HashSet<PathBuf>,
    pub thumb_failed: HashSet<PathBuf>,
    pub thumb_gen: u64,
    pub scroll_gallery_to_selected: bool,

    pub cur: Option<CurrentImage>,
    pub load_token: u64,
    pub loading: Option<PathBuf>,
    pub error: Option<ErrorInfo>,
    pub view: ViewState,
    pub view_tf: Dihedral,

    pub mode: Mode,
    pub editor: Option<EditorSession>,

    pub show_settings: bool,
    pub show_about: bool,
    pub export_dialog: ExportDialog,
    pub confirm: Option<Confirm>,
    pub toast: Option<Toast>,
    pub slideshow: Option<Instant>,
    pub slideshow_fullscreen: bool,
    pub fullscreen: bool,
    pub last_pointer_activity: Instant,
    pub reset_armed: Option<Instant>,
    pub max_texture_side: u32,
    pub pending_open: Option<PathBuf>,
    pub active_backend: &'static str,
    pub settings_dirty: bool,
    pub registered_open_with: bool,
    pub canvas_size: egui::Vec2,
    token_counter: u64,
    quit_confirmed: bool,
}

impl PhotosApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        settings: Settings,
        paths: AppPaths,
        initial: Option<PathBuf>,
        active_backend: &'static str,
    ) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.set_fonts(theme::font_definitions());
        theme::apply(ctx, &settings);

        let (sender, events) = event_channel(ctx);
        let loader = Loader::new(sender.clone());

        // 2x2 checkerboard, tiled with texture wrapping.
        let light = egui::Color32::from_gray(0xcc);
        let dark = egui::Color32::from_gray(0x99);
        let checker_img = ColorImage::new([2, 2], vec![light, dark, dark, light]);
        let checker = ctx.load_texture(
            "checker",
            checker_img,
            TextureOptions {
                magnification: egui::TextureFilter::Nearest,
                minification: egui::TextureFilter::Nearest,
                wrap_mode: egui::TextureWrapMode::Repeat,
                mipmap_mode: None,
            },
        );

        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("locales")));
        let loc = Arc::new(Localizer::with_override_dir(
            &settings.language,
            exe_dir.as_deref(),
        ));
        let budget = settings.thumbnail_cache_mb as usize * 1024 * 1024;
        let bindings = bindings_with_overrides(&settings.shortcuts);
        let default_zoom = settings.default_zoom;

        let mut app = PhotosApp {
            settings,
            paths,
            loc,
            icons: IconSet::new(),
            bindings,
            loader,
            sender,
            events,
            checker,
            files: Vec::new(),
            index: None,
            thumbs: ThumbCache::new(budget),
            thumb_pending: HashSet::new(),
            thumb_failed: HashSet::new(),
            thumb_gen: 1,
            scroll_gallery_to_selected: false,
            cur: None,
            load_token: 0,
            loading: None,
            error: None,
            view: ViewState::default(),
            view_tf: Dihedral::IDENTITY,
            mode: Mode::Viewer,
            editor: None,
            show_settings: false,
            show_about: false,
            export_dialog: ExportDialog::default(),
            confirm: None,
            toast: None,
            slideshow: None,
            slideshow_fullscreen: false,
            fullscreen: false,
            last_pointer_activity: Instant::now(),
            reset_armed: None,
            max_texture_side: 4096,
            pending_open: initial,
            active_backend,
            settings_dirty: false,
            registered_open_with: crate::platform::is_registered(),
            canvas_size: egui::vec2(800.0, 600.0),
            token_counter: 0,
            quit_confirmed: false,
        };
        app.view.mode = match default_zoom {
            DefaultZoom::Fit => ZoomMode::Fit,
            DefaultZoom::Actual => ZoomMode::Actual,
        };
        app
    }

    // ------------------------------------------------------------------ helpers

    pub fn t(&self, key: &str) -> String {
        self.loc.t(key).to_string()
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            until: Instant::now() + Duration::from_millis(3200),
        });
    }

    pub fn toast_error(&mut self, err: &AppError) {
        let msg = format!("{}: {}", self.loc.t(err.key()), err);
        self.toast = Some(Toast {
            text: msg,
            until: Instant::now() + Duration::from_millis(6000),
        });
    }

    pub fn current_path(&self) -> Option<&Path> {
        self.cur.as_ref().map(|c| c.loaded.image.path.as_path())
    }

    pub fn is_editor(&self) -> bool {
        self.mode == Mode::Editor
    }

    pub fn has_unsaved_edits(&self) -> bool {
        self.editor.as_ref().map(|e| e.is_dirty()).unwrap_or(false)
    }

    pub fn save_settings(&mut self) {
        if let Err(e) = self.settings.save_to(&self.paths.settings_file()) {
            self.toast_error(&e);
        }
        self.settings_dirty = false;
    }

    pub fn apply_language(&mut self) {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|p| p.join("locales")));
        self.loc = Arc::new(Localizer::with_override_dir(
            &self.settings.language,
            exe_dir.as_deref(),
        ));
    }

    pub fn reload_bindings(&mut self) {
        self.bindings = bindings_with_overrides(&self.settings.shortcuts);
    }

    // ------------------------------------------------------------------ opening files

    pub fn pick_and_open_file(&mut self, ctx: &egui::Context) {
        let exts: Vec<&str> = crate::viewer::decode::SUPPORTED_EXTENSIONS.to_vec();
        let mut dlg = rfd::FileDialog::new()
            .set_title(self.t("dialog.open_image"))
            .add_filter(self.t("dialog.images"), &exts);
        if let Some(dir) = self.files.first().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(path) = dlg.pick_file() {
            self.request_open(ctx, path);
        }
    }

    pub fn pick_and_open_folder(&mut self, ctx: &egui::Context) {
        let mut dlg = rfd::FileDialog::new().set_title(self.t("dialog.open_folder"));
        if let Some(dir) = self.files.first().and_then(|p| p.parent()) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(path) = dlg.pick_folder() {
            self.request_open(ctx, path);
        }
    }

    /// Opens a file or folder, asking first when there are unsaved edits.
    pub fn request_open(&mut self, ctx: &egui::Context, path: PathBuf) {
        if self.has_unsaved_edits() {
            self.confirm = Some(Confirm::DiscardEdits(PendingAction::OpenPath(path)));
        } else {
            self.open_path(ctx, path);
        }
    }

    pub fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.close_editor_silently();
        if path.is_dir() {
            match scan_folder(&path) {
                Ok(files) if !files.is_empty() => {
                    Settings::push_recent(&mut self.settings.recent_folders, &path);
                    self.set_folder(files, 0);
                    self.settings_dirty = true;
                    self.load_index(ctx, 0);
                }
                Ok(_) => {
                    self.error = Some(ErrorInfo {
                        key: "error.empty_folder",
                        detail: path.display().to_string(),
                        path: Some(path),
                    });
                }
                Err(e) => {
                    self.error = Some(ErrorInfo {
                        key: "error.io",
                        detail: e.to_string(),
                        path: Some(path),
                    })
                }
            }
            return;
        }
        if !path.exists() {
            self.error = Some(ErrorInfo {
                key: "error.not_found",
                detail: path.display().to_string(),
                path: Some(path),
            });
            return;
        }
        if !is_supported_path(&path) {
            let key = if is_planned_path(&path) {
                "error.planned_format"
            } else {
                "error.unsupported"
            };
            self.error = Some(ErrorInfo {
                key,
                detail: path.display().to_string(),
                path: Some(path),
            });
            return;
        }
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let files = scan_folder(&dir)
            .ok()
            .filter(|f| f.contains(&path))
            .unwrap_or_else(|| vec![path.clone()]);
        let idx = files.iter().position(|p| *p == path).unwrap_or(0);
        Settings::push_recent(&mut self.settings.recent_files, &path);
        self.settings_dirty = true;
        self.set_folder(files, idx);
        self.load_index(ctx, idx);
    }

    fn set_folder(&mut self, files: Vec<PathBuf>, index: usize) {
        self.files = files;
        self.index = Some(index);
        self.thumb_gen += 1;
        self.thumb_pending.clear();
        self.thumb_failed.clear();
        self.thumbs.clear();
        self.loader.cancel_thumbnails();
        self.scroll_gallery_to_selected = true;
    }

    pub fn load_index(&mut self, ctx: &egui::Context, idx: usize) {
        let Some(path) = self.files.get(idx).cloned() else {
            return;
        };
        self.index = Some(idx);
        self.scroll_gallery_to_selected = true;
        self.token_counter += 1;
        self.load_token = self.token_counter;
        self.loading = Some(path.clone());
        self.error = None;
        self.loader
            .request(self.load_token, path, self.max_texture_side);
        // Prefetch the neighbours (next first: that is the common direction).
        let mut near = Vec::new();
        for d in [1isize, -1, 2] {
            let j = idx as isize + d;
            if j >= 0 && (j as usize) < self.files.len() {
                near.push(self.files[j as usize].clone());
            }
        }
        self.loader.prefetch(near, self.max_texture_side);
        ctx.request_repaint();
    }

    pub fn goto(&mut self, ctx: &egui::Context, idx: usize) {
        if idx >= self.files.len() {
            return;
        }
        if self.has_unsaved_edits() {
            self.confirm = Some(Confirm::DiscardEdits(PendingAction::Goto(idx)));
        } else {
            self.close_editor_silently();
            self.load_index(ctx, idx);
        }
    }

    pub fn navigate(&mut self, ctx: &egui::Context, delta: isize, wrap: bool) {
        let n = self.files.len() as isize;
        if n == 0 {
            return;
        }
        let cur = self.index.unwrap_or(0) as isize;
        let mut next = cur + delta;
        if wrap {
            next = next.rem_euclid(n);
        } else if next < 0 || next >= n {
            return;
        }
        if next != cur || self.cur.is_none() {
            self.goto(ctx, next as usize);
        }
    }

    pub fn reload_current(&mut self, ctx: &egui::Context) {
        if let Some(i) = self.index {
            self.loader.clear_cache();
            self.load_index(ctx, i);
        }
    }

    // ------------------------------------------------------------------ events

    fn handle_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.events.try_recv() {
            match ev {
                AppEvent::ImageLoaded {
                    token,
                    path,
                    result,
                } => {
                    if token != self.load_token {
                        continue;
                    }
                    self.loading = None;
                    match result {
                        Ok(loaded) => self.install_image(ctx, loaded),
                        Err(e) => {
                            self.error = Some(ErrorInfo {
                                key: e.key(),
                                detail: e.to_string(),
                                path: Some(path),
                            });
                            self.cur = None;
                        }
                    }
                }
                AppEvent::Thumbnail {
                    generation,
                    path,
                    result,
                } => {
                    if generation != self.thumb_gen {
                        continue;
                    }
                    self.thumb_pending.remove(&path);
                    match result {
                        Ok(img) => {
                            let size = [img.width() as usize, img.height() as usize];
                            let color = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
                            let tex = ctx.load_texture(
                                format!("thumb:{}", path.display()),
                                color,
                                TextureOptions::LINEAR,
                            );
                            self.thumbs.insert(path, tex, size[0] * size[1] * 4);
                            let budget = self.settings.thumbnail_cache_mb as usize * 1024 * 1024;
                            self.thumbs.set_budget(budget);
                            self.thumbs.evict(300);
                        }
                        Err(_) => {
                            self.thumb_failed.insert(path);
                        }
                    }
                }
                AppEvent::Checksum { path, result } => {
                    if let Some(cur) = self.cur.as_mut() {
                        if cur.loaded.image.path == path {
                            cur.checksum_busy = false;
                            match result {
                                Ok(h) => cur.checksum = Some(h),
                                Err(e) => {
                                    let e2 = AppError::Metadata(e.to_string());
                                    self.toast_error(&e2);
                                }
                            }
                        }
                    }
                }
                AppEvent::EditPreview {
                    generation,
                    image,
                    original,
                } => {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.on_preview(ctx, generation, image, original);
                    }
                }
                AppEvent::ExportEstimate { token, result } => {
                    if let Some(ed) = self.editor.as_mut() {
                        ed.on_estimate(token, result.map_err(|e| e.to_string()));
                    }
                }
                AppEvent::ExportDone {
                    token,
                    path,
                    result,
                } => self.on_export_done(ctx, token, path, result),
                AppEvent::ClipboardImage(img) => {
                    let size = [img.width() as usize, img.height() as usize];
                    ctx.copy_image(ColorImage::from_rgba_unmultiplied(size, img.as_raw()));
                    let m = self.t("toast.image_copied");
                    self.toast(m);
                }
            }
        }
    }

    fn install_image(&mut self, ctx: &egui::Context, loaded: Arc<Loaded>) {
        let levels = loaded.image.levels.len().max(1);
        let name = loaded
            .image
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.cur = Some(CurrentImage {
            loaded,
            level_tex: vec![None; levels],
            level0_nearest: false,
            frame_tex: None,
            shown_frame: None,
            frame: 0,
            frame_started: Instant::now(),
            playing: true,
            checksum: None,
            checksum_busy: false,
        });
        self.view.reset(match self.settings.default_zoom {
            DefaultZoom::Fit => ZoomMode::Fit,
            DefaultZoom::Actual => ZoomMode::Actual,
        });
        self.view_tf = Dihedral::IDENTITY;
        self.error = None;
        ctx.send_viewport_cmd(ViewportCommand::Title(format!(
            "{name} - {}",
            crate::APP_NAME
        )));
        if let Some(s) = self.slideshow.as_mut() {
            *s = Instant::now() + Duration::from_secs_f32(self.settings.slideshow_secs);
        }
    }

    // ------------------------------------------------------------------ commands

    pub fn run_command(&mut self, ctx: &egui::Context, cmd: Command) {
        match cmd {
            Command::Open => self.pick_and_open_file(ctx),
            Command::OpenFolder => self.pick_and_open_folder(ctx),
            Command::Save => self.save_command(ctx),
            Command::SaveAs => self.save_as_command(ctx),
            Command::Undo => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.undo();
                }
            }
            Command::Redo => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.redo();
                }
            }
            Command::CopyImage => self.copy_image(ctx),
            Command::Prev => {
                if !self.is_editor() {
                    self.navigate(ctx, -1, false)
                }
            }
            Command::Next => {
                if !self.is_editor() {
                    self.navigate(ctx, 1, false)
                }
            }
            Command::ZoomIn => self.zoom_step(ctx, 1.25),
            Command::ZoomOut => self.zoom_step(ctx, 0.8),
            Command::FitToWindow => self.active_view_mut().reset(ZoomMode::Fit),
            Command::ActualSize => self.active_view_mut().reset(ZoomMode::Actual),
            Command::RotateCw => self.rotate(Dihedral::ROT_CW),
            Command::ToggleEditor => self.toggle_editor(ctx),
            Command::ToggleProperties => {
                self.settings.show_properties = !self.settings.show_properties;
                self.settings_dirty = true;
            }
            Command::ToggleFullscreen => self.set_fullscreen(ctx, !self.fullscreen),
            Command::Slideshow => {
                if self.slideshow.is_some() {
                    self.stop_slideshow(ctx);
                } else {
                    self.start_slideshow(ctx);
                }
            }
            Command::Escape => self.escape(ctx),
        }
    }

    pub fn active_view_mut(&mut self) -> &mut ViewState {
        if self.is_editor() {
            if let Some(ed) = self.editor.as_mut() {
                return &mut ed.view;
            }
        }
        &mut self.view
    }

    fn zoom_step(&mut self, _ctx: &egui::Context, factor: f32) {
        let dims = self.display_dims();
        let canvas = self.last_canvas_size();
        let ppp = _ctx.pixels_per_point();
        let view = self.active_view_mut();
        let current = view.effective_scale(dims.0, dims.1, canvas, ppp);
        view.zoom_at(egui::Vec2::ZERO, factor, current);
    }

    /// Logical (full-resolution) dimensions of what the canvas shows.
    pub fn display_dims(&self) -> (f32, f32) {
        if self.is_editor() {
            if let Some(ed) = self.editor.as_ref() {
                let (w, h) = ed.logical_dims();
                return (w as f32, h as f32);
            }
        }
        match self.cur.as_ref() {
            Some(c) => {
                let (w, h) = self
                    .view_tf
                    .output_size(c.loaded.image.width, c.loaded.image.height);
                (w as f32, h as f32)
            }
            None => (1.0, 1.0),
        }
    }

    pub fn last_canvas_size(&self) -> egui::Vec2 {
        self.canvas_size
    }

    pub fn rotate(&mut self, op: Dihedral) {
        if let (Mode::Editor, Some(ed)) = (self.mode, self.editor.as_mut()) {
            ed.apply_transform(op);
        } else {
            self.view_tf = op.after(self.view_tf);
            self.view.pan = egui::Vec2::ZERO;
        }
    }

    pub fn set_fullscreen(&mut self, ctx: &egui::Context, on: bool) {
        self.fullscreen = on;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
    }

    pub fn start_slideshow(&mut self, ctx: &egui::Context) {
        if self.files.len() < 2 || self.is_editor() {
            let m = self.t("toast.slideshow_needs_images");
            self.toast(m);
            return;
        }
        self.slideshow =
            Some(Instant::now() + Duration::from_secs_f32(self.settings.slideshow_secs));
        if !self.fullscreen {
            self.set_fullscreen(ctx, true);
            self.slideshow_fullscreen = true;
        }
    }

    pub fn stop_slideshow(&mut self, ctx: &egui::Context) {
        self.slideshow = None;
        if self.slideshow_fullscreen {
            self.slideshow_fullscreen = false;
            self.set_fullscreen(ctx, false);
        }
    }

    fn escape(&mut self, ctx: &egui::Context) {
        if self.confirm.is_some() {
            self.confirm = None;
        } else if self.export_dialog.open {
            self.export_dialog.open = false;
        } else if self.show_settings {
            self.show_settings = false;
        } else if self.show_about {
            self.show_about = false;
        } else if self.editor.as_ref().map(|e| e.crop_tool).unwrap_or(false) {
            if let Some(ed) = self.editor.as_mut() {
                ed.cancel_crop_tool();
            }
        } else if self.slideshow.is_some() {
            self.stop_slideshow(ctx);
        } else if self.fullscreen {
            self.set_fullscreen(ctx, false);
        } else if self.is_editor() {
            self.request_close_editor();
        }
    }

    // ------------------------------------------------------------------ editor lifecycle

    pub fn toggle_editor(&mut self, _ctx: &egui::Context) {
        if self.is_editor() {
            self.request_close_editor();
        } else {
            self.open_editor();
        }
    }

    pub fn open_editor(&mut self) {
        let Some(cur) = self.cur.as_ref() else {
            let m = self.t("toast.open_image_first");
            self.toast(m);
            return;
        };
        let img = &cur.loaded.image;
        let frame = cur.frame.min(img.frames.len() - 1);
        let source = img.frames[frame].image.clone();
        let session = EditorSession::new(
            img.path.clone(),
            source,
            img.is_animated(),
            img.probe.has_alpha,
            self.view_tf,
            self.sender.clone(),
            &self.settings,
        );
        self.editor = Some(session);
        self.mode = Mode::Editor;
        self.slideshow = None;
    }

    pub fn request_close_editor(&mut self) {
        if self.has_unsaved_edits() {
            self.confirm = Some(Confirm::DiscardEdits(PendingAction::CloseEditor));
        } else {
            self.close_editor_silently();
        }
    }

    pub fn close_editor_silently(&mut self) {
        self.editor = None;
        self.mode = Mode::Viewer;
        self.export_dialog.open = false;
    }

    // ------------------------------------------------------------------ clipboard

    pub fn copy_image(&mut self, ctx: &egui::Context) {
        if let (Mode::Editor, Some(ed)) = (self.mode, self.editor.as_ref()) {
            spawn_clipboard_render(self.sender.clone(), ed.source.clone(), ed.state.clone());
            return;
        }
        let Some(cur) = self.cur.as_ref() else { return };
        let frame = cur.frame.min(cur.loaded.image.frames.len() - 1);
        let img = &cur.loaded.image.frames[frame].image;
        let out = if self.view_tf.is_identity() {
            (**img).clone()
        } else {
            self.view_tf.apply(img)
        };
        let size = [out.width() as usize, out.height() as usize];
        ctx.copy_image(ColorImage::from_rgba_unmultiplied(size, out.as_raw()));
        let m = self.t("toast.image_copied");
        self.toast(m);
    }

    pub fn copy_path(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.current_path() {
            ctx.copy_text(p.display().to_string());
            let m = self.t("toast.path_copied");
            self.toast(m);
        }
    }

    pub fn reveal_current(&mut self) {
        if let Some(p) = self.current_path().map(Path::to_path_buf) {
            if let Err(e) = crate::platform::reveal_in_file_manager(&p) {
                self.toast_error(&e);
            }
        }
    }

    // ------------------------------------------------------------------ saving

    /// Ctrl+S: overwrite the original after explicit confirmation.
    pub fn save_command(&mut self, ctx: &egui::Context) {
        let Some(ed) = self.editor.as_ref() else {
            let m = self.t("toast.nothing_to_save");
            self.toast(m);
            return;
        };
        if !ed.is_dirty() {
            let m = self.t("toast.no_changes");
            self.toast(m);
            return;
        }
        let writable = ed
            .source_path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(ExportFormat::from_extension)
            .is_some();
        if writable {
            self.confirm = Some(Confirm::OverwriteOriginal);
        } else {
            self.save_as_command(ctx);
        }
    }

    pub fn save_as_command(&mut self, _ctx: &egui::Context) {
        if self.editor.is_none() {
            // Viewer mode: start an editing session so any image can be converted/exported.
            self.open_editor();
        }
        self.export_dialog = ExportDialog {
            open: self.editor.is_some(),
            auto_name: false,
        };
    }

    pub fn export_new_command(&mut self) {
        if self.editor.is_none() {
            self.open_editor();
        }
        self.export_dialog = ExportDialog {
            open: self.editor.is_some(),
            auto_name: true,
        };
    }

    fn on_export_done(
        &mut self,
        ctx: &egui::Context,
        token: u64,
        path: PathBuf,
        result: Result<usize, AppError>,
    ) {
        let Some(ed) = self.editor.as_mut() else {
            return;
        };
        if token != ed.export_token {
            return;
        }
        ed.exporting = false;
        match result {
            Ok(bytes) => {
                let msg = self.loc.tf(
                    "toast.saved",
                    &[
                        (
                            "name",
                            &path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default(),
                        ),
                        ("size", &crate::utils::human_bytes(bytes as u64)),
                    ],
                );
                self.toast(msg);
                let overwrote_original = self
                    .editor
                    .as_ref()
                    .map(|e| e.source_path == path)
                    .unwrap_or(false);
                if overwrote_original {
                    self.close_editor_silently();
                    self.reload_current(ctx);
                } else if let Some(ed) = self.editor.as_mut() {
                    ed.mark_exported();
                    // New file appeared in the folder: refresh the file list, keep the selection.
                    if let Some(dir) = path.parent() {
                        if self.current_path().and_then(|p| p.parent()) == Some(dir) {
                            let current = self.current_path().map(Path::to_path_buf);
                            if let Ok(files) = scan_folder(dir) {
                                let idx = current
                                    .as_ref()
                                    .and_then(|c| files.iter().position(|p| p == c));
                                self.files = files;
                                self.index = idx;
                                self.thumb_gen += 1;
                                self.thumb_pending.clear();
                                self.thumb_failed.clear();
                            }
                        }
                    }
                }
            }
            Err(e) => self.toast_error(&e),
        }
    }

    // ------------------------------------------------------------------ per-frame

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let mut fired: Vec<Command> = Vec::new();
        ctx.input_mut(|i| {
            for (cmd, sc) in &self.bindings {
                if typing && Command::is_plain_key(sc) && *cmd != Command::Escape {
                    continue;
                }
                if i.consume_shortcut(sc) {
                    fired.push(*cmd);
                }
            }
        });
        for cmd in fired {
            self.run_command(ctx, cmd);
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(path) = dropped.into_iter().next().map(|f| f.path().to_path_buf()) {
            self.request_open(ctx, path);
        }
    }

    fn tick_timers(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        // Slideshow
        if let Some(next_at) = self.slideshow {
            if self.is_editor() {
                self.slideshow = None;
            } else if now >= next_at {
                if self.loading.is_none() {
                    self.slideshow =
                        Some(now + Duration::from_secs_f32(self.settings.slideshow_secs));
                    self.navigate(ctx, 1, true);
                } else {
                    ctx.request_repaint_after(Duration::from_millis(100));
                }
            } else {
                ctx.request_repaint_after(next_at - now);
            }
        }
        // Animated playback
        if let Some(cur) = self.cur.as_mut() {
            let frames = &cur.loaded.image.frames;
            if frames.len() > 1 && cur.playing && !self.editor.is_some() {
                let delay = Duration::from_millis(frames[cur.frame].delay_ms.max(20) as u64);
                let elapsed = now.saturating_duration_since(cur.frame_started);
                if elapsed >= delay {
                    cur.frame = (cur.frame + 1) % frames.len();
                    cur.frame_started = now;
                    ctx.request_repaint();
                } else {
                    ctx.request_repaint_after(delay - elapsed);
                }
            }
        }
        if let Some(t) = &self.toast {
            if now >= t.until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(t.until - now);
            }
        }
        if let Some(armed) = self.reset_armed {
            if now.duration_since(armed) > Duration::from_secs(4) {
                self.reset_armed = None;
            }
        }
        if self.settings_dirty && !ctx.input(|i| i.pointer.any_down()) {
            self.save_settings();
        }
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_confirmed {
            if self.has_unsaved_edits() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.confirm = Some(Confirm::DiscardEdits(PendingAction::Quit));
            } else {
                self.save_settings();
            }
        }
    }

    pub fn perform(&mut self, ctx: &egui::Context, action: PendingAction) {
        match action {
            PendingAction::Goto(i) => {
                self.close_editor_silently();
                self.load_index(ctx, i);
            }
            PendingAction::OpenPath(p) => self.open_path(ctx, p),
            PendingAction::CloseEditor => self.close_editor_silently(),
            PendingAction::Quit => {
                self.quit_confirmed = true;
                self.save_settings();
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for PhotosApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.update_frame(ui);
    }

    #[cfg(feature = "glow")]
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }

    #[cfg(not(feature = "glow"))]
    fn on_exit(&mut self) {
        self.save_settings();
    }
}

impl PhotosApp {
    fn update_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let ctx = &ctx;
        self.max_texture_side = ctx.input(|i| i.max_texture_side).clamp(2048, 16384) as u32;
        if let Some(p) = self.pending_open.take() {
            self.open_path(ctx, p);
        }
        self.handle_events(ctx);
        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);
        self.handle_close_request(ctx);
        self.tick_timers(ctx);
        if ctx.input(|i| i.pointer.velocity().length() > 0.0 || i.pointer.any_pressed()) {
            self.last_pointer_activity = Instant::now();
        }
        if let Some(ed) = self.editor.as_mut() {
            ed.tick(ctx);
        }

        self.draw_panels(ui);
        self.draw_dialogs(ctx);
        self.draw_toast(ctx);
        self.draw_drop_overlay(ctx);
    }
}
