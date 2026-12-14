//! Background loading: full images (with prefetching and a small LRU cache),
//! thumbnails, and other long-running jobs. Results travel back to the UI thread as
//! [`AppEvent`]s; the UI is woken with `Context::request_repaint`.

use crate::errors::{AppError, Result};
use crate::export::{self, ExportOptions};
use crate::metadata::{self, Metadata};
use crate::utils::JobQueue;
use crate::viewer::decode::{DecodeLimits, LoadedImage, load_image, load_thumbnail};
use eframe::egui;
use image::RgbaImage;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// A decoded image together with its properties.
pub struct Loaded {
    pub image: LoadedImage,
    pub metadata: Metadata,
}

pub enum AppEvent {
    ImageLoaded {
        token: u64,
        path: PathBuf,
        result: std::result::Result<Arc<Loaded>, AppError>,
    },
    Thumbnail {
        generation: u64,
        path: PathBuf,
        result: std::result::Result<RgbaImage, AppError>,
    },
    Checksum {
        path: PathBuf,
        result: std::result::Result<String, AppError>,
    },
    EditPreview {
        generation: u64,
        image: RgbaImage,
        original: bool,
    },
    ExportEstimate {
        token: u64,
        result: std::result::Result<usize, AppError>,
    },
    ExportDone {
        token: u64,
        path: PathBuf,
        result: std::result::Result<usize, AppError>,
    },
    ClipboardImage(RgbaImage),
}

/// Cloneable handle that delivers events to the UI thread and wakes it up.
#[derive(Clone)]
pub struct EventSender {
    tx: Sender<AppEvent>,
    ctx: egui::Context,
}

impl EventSender {
    pub fn send(&self, ev: AppEvent) {
        let _ = self.tx.send(ev);
        self.ctx.request_repaint();
    }
}

pub fn event_channel(ctx: &egui::Context) -> (EventSender, Receiver<AppEvent>) {
    let (tx, rx) = channel();
    (
        EventSender {
            tx,
            ctx: ctx.clone(),
        },
        rx,
    )
}

type Key = (PathBuf, Option<SystemTime>, u64);

fn key_of(path: &std::path::Path) -> Key {
    let m = std::fs::metadata(path).ok();
    (
        path.to_path_buf(),
        m.as_ref().and_then(|m| m.modified().ok()),
        m.map(|m| m.len()).unwrap_or(0),
    )
}

/// Small LRU of decoded images keyed by path + modification time + size.
struct ImageCache {
    items: VecDeque<(Key, Arc<Loaded>)>,
    budget: u64,
}

impl ImageCache {
    fn get(&mut self, key: &Key) -> Option<Arc<Loaded>> {
        let pos = self.items.iter().position(|(k, _)| k == key)?;
        let item = self.items.remove(pos)?;
        let out = item.1.clone();
        self.items.push_back(item);
        Some(out)
    }

    fn put(&mut self, key: Key, value: Arc<Loaded>) {
        self.items.retain(|(k, _)| k.0 != key.0);
        self.items.push_back((key, value));
        // Always keep the newest entry, even when it alone exceeds the budget.
        while self.items.len() > 1
            && self
                .items
                .iter()
                .map(|(_, v)| v.image.approx_bytes())
                .sum::<u64>()
                > self.budget
        {
            self.items.pop_front();
        }
    }

    fn clear(&mut self) {
        self.items.clear();
    }
}

struct LoadJob {
    token: u64,
    path: PathBuf,
    max_texture_side: u32,
    notify: bool,
}

pub struct Loader {
    sender: EventSender,
    main_q: JobQueue<LoadJob>,
    prefetch_q: JobQueue<LoadJob>,
    thumb_q: JobQueue<(u64, PathBuf, u32)>,
    cache: Arc<Mutex<ImageCache>>,
    limits: Arc<DecodeLimits>,
}

impl Loader {
    pub fn new(sender: EventSender) -> Self {
        let cache = Arc::new(Mutex::new(ImageCache {
            items: VecDeque::new(),
            budget: 384 << 20,
        }));
        let limits = Arc::new(DecodeLimits::default());
        let main_q: JobQueue<LoadJob> = JobQueue::new();
        let prefetch_q: JobQueue<LoadJob> = JobQueue::new();
        let thumb_q: JobQueue<(u64, PathBuf, u32)> = JobQueue::new();

        for (name, q) in [
            ("opvz-load", main_q.clone()),
            ("opvz-prefetch", prefetch_q.clone()),
        ] {
            let (cache, limits, sender) = (cache.clone(), limits.clone(), sender.clone());
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    while let Some(job) = q.pop_blocking() {
                        let result = load_cached(&cache, &limits, &job.path, job.max_texture_side);
                        if job.notify {
                            sender.send(AppEvent::ImageLoaded {
                                token: job.token,
                                path: job.path,
                                result,
                            });
                        }
                    }
                })
                .expect("spawn loader thread");
        }

        // Two thumbnail workers keep integrated-graphics laptops responsive.
        for i in 0..2 {
            let (limits, sender, q) = (limits.clone(), sender.clone(), thumb_q.clone());
            std::thread::Builder::new()
                .name(format!("opvz-thumb-{i}"))
                .spawn(move || {
                    while let Some((generation, path, size)) = q.pop_blocking() {
                        let result = load_thumbnail(&path, &limits, size);
                        sender.send(AppEvent::Thumbnail {
                            generation,
                            path,
                            result,
                        });
                    }
                })
                .expect("spawn thumbnail thread");
        }

        Loader {
            sender,
            main_q,
            prefetch_q,
            thumb_q,
            cache,
            limits,
        }
    }

    pub fn sender(&self) -> EventSender {
        self.sender.clone()
    }

    pub fn limits(&self) -> Arc<DecodeLimits> {
        self.limits.clone()
    }

    /// Requests the main image. Newer requests win; older queued ones are dropped.
    pub fn request(&self, token: u64, path: PathBuf, max_texture_side: u32) {
        self.main_q.clear();
        if let Ok(mut c) = self.cache.lock() {
            if let Some(hit) = c.get(&key_of(&path)) {
                drop(c);
                self.sender.send(AppEvent::ImageLoaded {
                    token,
                    path,
                    result: Ok(hit),
                });
                return;
            }
        }
        self.main_q.push(LoadJob {
            token,
            path,
            max_texture_side,
            notify: true,
        });
    }

    /// Decodes neighbouring images ahead of time so navigation feels instant.
    pub fn prefetch(&self, paths: Vec<PathBuf>, max_texture_side: u32) {
        self.prefetch_q.clear();
        for p in paths.into_iter().rev() {
            self.prefetch_q.push(LoadJob {
                token: 0,
                path: p,
                max_texture_side,
                notify: false,
            });
        }
    }

    pub fn request_thumbnail(&self, generation: u64, path: PathBuf, size: u32) {
        self.thumb_q.push((generation, path, size));
    }

    pub fn cancel_thumbnails(&self) {
        self.thumb_q.clear();
    }

    pub fn clear_cache(&self) {
        if let Ok(mut c) = self.cache.lock() {
            c.clear();
        }
    }

    /// Computes the SHA-256 of a file on a background thread.
    pub fn checksum(&self, path: PathBuf) {
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let result = metadata::sha256_file(&path);
            sender.send(AppEvent::Checksum { path, result });
        });
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        self.main_q.close();
        self.prefetch_q.close();
        self.thumb_q.close();
    }
}

fn load_cached(
    cache: &Mutex<ImageCache>,
    limits: &DecodeLimits,
    path: &std::path::Path,
    max_tex: u32,
) -> Result<Arc<Loaded>> {
    let key = key_of(path);
    if let Ok(mut c) = cache.lock() {
        if let Some(hit) = c.get(&key) {
            return Ok(hit);
        }
    }
    let image = load_image(path, limits, max_tex)?;
    let metadata =
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| metadata::build(&image)))
            .unwrap_or_default();
    let loaded = Arc::new(Loaded { image, metadata });
    if let Ok(mut c) = cache.lock() {
        c.put(key, loaded.clone());
    }
    Ok(loaded)
}

/// Runs a full-resolution export on a background thread.
pub fn spawn_export(
    sender: EventSender,
    token: u64,
    source: Arc<RgbaImage>,
    state: crate::editor::EditState,
    opts: ExportOptions,
    exif_from: Option<PathBuf>,
    target: PathBuf,
) {
    std::thread::spawn(move || {
        let result = {
            let rendered = crate::editor::render(&source, &state, true);
            let exif = if opts.strip_metadata {
                None
            } else {
                exif_from.as_deref().and_then(metadata::read_raw_exif)
            };
            export::save(&target, &rendered, &opts, exif.as_deref())
        };
        sender.send(AppEvent::ExportDone {
            token,
            path: target,
            result,
        });
    });
}

/// Encodes in memory (no file written) to estimate the output size.
pub fn spawn_estimate(
    sender: EventSender,
    token: u64,
    source: Arc<RgbaImage>,
    state: crate::editor::EditState,
    opts: ExportOptions,
) {
    std::thread::spawn(move || {
        let result = (|| -> Result<usize> {
            let rendered = crate::editor::render(&source, &state, true);
            Ok(export::encode(&rendered, &opts, None)?.len())
        })();
        sender.send(AppEvent::ExportEstimate { token, result });
    });
}

struct PreviewJob {
    generation: u64,
    source: Arc<RgbaImage>,
    state: crate::editor::EditState,
    /// Render the unedited image (for before/after comparison).
    original: bool,
}

/// Renders live previews on a background thread. Only the newest queued job is rendered,
/// so dragging a slider never builds a backlog. The down-scaled proxy is created lazily
/// here (off the UI thread) and cached per source image.
pub struct PreviewWorker {
    tx: Sender<PreviewJob>,
}

impl PreviewWorker {
    pub const PROXY_SIDE: u32 = 2048;

    pub fn new(sender: EventSender) -> Self {
        let (tx, rx) = channel::<PreviewJob>();
        std::thread::Builder::new()
            .name("opvz-preview".into())
            .spawn(move || {
                let mut proxy: Option<(Arc<RgbaImage>, Arc<RgbaImage>)> = None;
                while let Ok(mut job) = rx.recv() {
                    while let Ok(newer) = rx.try_recv() {
                        // Never drop an "original" request in favour of an edit request or vice versa.
                        if newer.original != job.original {
                            let (a, b) = (job, newer);
                            let (edit, orig) = if a.original { (b, a) } else { (a, b) };
                            let p = ensure_proxy(&mut proxy, &edit.source);
                            let img = crate::editor::render(&p, &orig_state(), false);
                            sender.send(AppEvent::EditPreview {
                                generation: orig.generation,
                                image: img,
                                original: true,
                            });
                            job = edit;
                        } else {
                            job = newer;
                        }
                    }
                    let p = ensure_proxy(&mut proxy, &job.source);
                    let state = if job.original {
                        orig_state()
                    } else {
                        job.state.clone()
                    };
                    let image = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        crate::editor::render(&p, &state, false)
                    }));
                    if let Ok(image) = image {
                        sender.send(AppEvent::EditPreview {
                            generation: job.generation,
                            image,
                            original: job.original,
                        });
                    }
                }
            })
            .expect("spawn preview thread");
        Self { tx }
    }

    pub fn request(
        &self,
        generation: u64,
        source: Arc<RgbaImage>,
        state: crate::editor::EditState,
        original: bool,
    ) {
        let _ = self.tx.send(PreviewJob {
            generation,
            source,
            state,
            original,
        });
    }
}

fn orig_state() -> crate::editor::EditState {
    crate::editor::EditState::default()
}

fn ensure_proxy(
    slot: &mut Option<(Arc<RgbaImage>, Arc<RgbaImage>)>,
    source: &Arc<RgbaImage>,
) -> Arc<RgbaImage> {
    // Holding the source Arc keeps its address unique, so pointer equality is a safe cache key.
    if let Some((src, img)) = slot {
        if Arc::ptr_eq(src, source) {
            return img.clone();
        }
    }
    let proxy = Arc::new(crate::editor::make_proxy(source, PreviewWorker::PROXY_SIDE));
    *slot = Some((source.clone(), proxy.clone()));
    proxy
}

/// Renders the edited image at full size for the clipboard.
pub fn spawn_clipboard_render(
    sender: EventSender,
    source: Arc<RgbaImage>,
    state: crate::editor::EditState,
) {
    std::thread::spawn(move || {
        sender.send(AppEvent::ClipboardImage(crate::editor::render(
            &source, &state, true,
        )));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn loads_in_background_uses_cache_and_reports_errors() {
        let ctx = egui::Context::default();
        let (tx, rx) = event_channel(&ctx);
        let loader = Loader::new(tx);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.png");
        RgbaImage::from_pixel(10, 10, image::Rgba([1, 2, 3, 255]))
            .save(&p)
            .unwrap();

        loader.request(1, p.clone(), 8192);
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            AppEvent::ImageLoaded { token, result, .. } => {
                assert_eq!(token, 1);
                let l = result.unwrap();
                assert_eq!(l.image.width, 10);
                assert_eq!(l.metadata.get("width"), Some("10 px"));
            }
            _ => panic!("unexpected event"),
        }
        // Second request is served from the cache.
        loader.request(2, p.clone(), 8192);
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            AppEvent::ImageLoaded {
                token: 2,
                result: Ok(_),
                ..
            }
        ));

        loader.request(3, dir.path().join("missing.png"), 8192);
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            AppEvent::ImageLoaded {
                token: 3,
                result: Err(_),
                ..
            }
        ));

        loader.request_thumbnail(7, p.clone(), 4);
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            AppEvent::Thumbnail {
                generation, result, ..
            } => {
                assert_eq!(generation, 7);
                assert!(result.unwrap().width() <= 4);
            }
            _ => panic!("unexpected event"),
        }
    }

    #[test]
    fn export_task_writes_file() {
        let ctx = egui::Context::default();
        let (tx, rx) = event_channel(&ctx);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.png");
        let src = Arc::new(RgbaImage::from_pixel(20, 10, image::Rgba([5, 6, 7, 255])));
        let st = crate::editor::EditState {
            transform: crate::viewer::transform::Dihedral::ROT_CW,
            ..Default::default()
        };
        spawn_export(
            tx,
            9,
            src,
            st,
            ExportOptions::default(),
            None,
            target.clone(),
        );
        match rx.recv_timeout(Duration::from_secs(10)).unwrap() {
            AppEvent::ExportDone { token, result, .. } => {
                assert_eq!(token, 9);
                assert!(result.unwrap() > 0);
            }
            _ => panic!(),
        }
        let out = image::open(&target).unwrap();
        assert_eq!((out.width(), out.height()), (10, 20));
    }
}
