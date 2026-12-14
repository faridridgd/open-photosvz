//! Folder scanning and a bounded thumbnail cache.

use crate::utils::natural_sort::natural_cmp;
use crate::viewer::decode::is_supported_path;
use eframe::egui::TextureHandle;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Lists supported image files of `dir` in natural filename order (no recursion).
pub fn scan_folder(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| is_supported_path(p))
        .collect();
    files.sort_by(|a, b| {
        natural_cmp(
            &a.file_name().unwrap_or_default().to_string_lossy(),
            &b.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    Ok(files)
}

struct Entry {
    tex: TextureHandle,
    bytes: usize,
    last_used: u64,
}

/// Least-recently-used thumbnail texture cache with a byte budget.
pub struct ThumbCache {
    map: HashMap<PathBuf, Entry>,
    bytes: usize,
    budget: usize,
    tick: u64,
}

impl ThumbCache {
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            map: HashMap::new(),
            bytes: 0,
            budget: budget_bytes,
            tick: 0,
        }
    }

    pub fn set_budget(&mut self, budget_bytes: usize) {
        self.budget = budget_bytes;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }

    pub fn contains(&self, p: &Path) -> bool {
        self.map.contains_key(p)
    }

    pub fn get(&mut self, p: &Path) -> Option<TextureHandle> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(p).map(|e| {
            e.last_used = t;
            e.tex.clone()
        })
    }

    pub fn insert(&mut self, p: PathBuf, tex: TextureHandle, bytes: usize) {
        self.tick += 1;
        if let Some(old) = self.map.insert(
            p,
            Entry {
                tex,
                bytes,
                last_used: self.tick,
            },
        ) {
            self.bytes -= old.bytes;
        }
        self.bytes += bytes;
    }

    /// Evicts least-recently-used entries until under budget. Entries touched in the
    /// last `protect_recent` ticks (i.e. currently visible) are kept.
    pub fn evict(&mut self, protect_recent: u64) {
        while self.bytes > self.budget && self.map.len() > 1 {
            let threshold = self.tick.saturating_sub(protect_recent);
            let victim = self
                .map
                .iter()
                .filter(|(_, e)| e.last_used <= threshold)
                .min_by_key(|(_, e)| e.last_used)
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    if let Some(e) = self.map.remove(&k) {
                        self.bytes -= e.bytes;
                    }
                }
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_filters_and_sorts_naturally() {
        let dir = tempfile::tempdir().unwrap();
        for n in ["b10.png", "b2.png", "a.jpg", "notes.txt", "c.heic"] {
            std::fs::write(dir.path().join(n), b"x").unwrap();
        }
        std::fs::create_dir(dir.path().join("sub.png")).unwrap();
        let names: Vec<String> = scan_folder(dir.path())
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["a.jpg", "b2.png", "b10.png"]);
    }

    #[test]
    fn scan_missing_folder_is_an_error() {
        assert!(scan_folder(Path::new("/definitely/not/here")).is_err());
    }

    #[test]
    fn lru_eviction_respects_budget_and_protects_recent() {
        let ctx = eframe::egui::Context::default();
        let mk = |name: &str| {
            ctx.load_texture(
                name,
                eframe::egui::ColorImage::example(),
                Default::default(),
            )
        };
        let mut c = ThumbCache::new(250);
        for i in 0..5 {
            c.insert(PathBuf::from(format!("{i}")), mk("t"), 100);
        }
        assert_eq!(c.bytes(), 500);
        // Touch entries 3 and 4 so they are the most recent, then evict.
        c.get(Path::new("3"));
        c.get(Path::new("4"));
        c.evict(2);
        assert!(c.bytes() <= 250 || c.len() <= 2);
        assert!(c.contains(Path::new("3")) && c.contains(Path::new("4")));
        c.clear();
        assert!(c.is_empty());
    }
}
