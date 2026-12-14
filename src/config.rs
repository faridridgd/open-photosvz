//! Local application settings (JSON), stored in the Windows application-data
//! directory or next to the executable in portable mode.

use crate::errors::{AppError, Result};
use crate::export::{ExportFormat, PngCompression};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const APP_DIR_NAME: &str = "OpenPhotosVZ";
pub const SETTINGS_FILE: &str = "settings.json";
pub const MAX_RECENT: usize = 15;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    Light,
    Dark,
    #[default]
    System,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum DefaultZoom {
    #[default]
    Fit,
    Actual,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    #[default]
    Glow,
    Wgpu,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeChoice,
    /// Accent colour (sRGB).
    pub accent: [u8; 3],
    /// Language code, e.g. `en`, `ms`, `zh-CN`, `hi`.
    pub language: String,
    pub ui_scale: f32,
    pub default_zoom: DefaultZoom,
    pub slideshow_secs: f32,
    pub export_format: ExportFormat,
    pub export_quality: u8,
    pub png_compression: PngCompression,
    pub strip_metadata_on_export: bool,
    pub thumbnail_size: u32,
    pub thumbnail_cache_mb: u32,
    pub show_gallery: bool,
    pub show_properties: bool,
    pub backend: Backend,
    pub recent_files: Vec<PathBuf>,
    pub recent_folders: Vec<PathBuf>,
    /// Optional keyboard shortcut overrides, e.g. `"open_folder": "Ctrl+Shift+O"`.
    pub shortcuts: std::collections::BTreeMap<String, String>,
}

pub const DEFAULT_ACCENT: [u8; 3] = [0x3b, 0x82, 0xf6];

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            accent: DEFAULT_ACCENT,
            language: "en".into(),
            ui_scale: 1.0,
            default_zoom: DefaultZoom::Fit,
            slideshow_secs: 4.0,
            export_format: ExportFormat::Png,
            export_quality: 90,
            png_compression: PngCompression::Default,
            strip_metadata_on_export: true,
            thumbnail_size: 112,
            thumbnail_cache_mb: 64,
            show_gallery: true,
            show_properties: false,
            backend: Backend::Glow,
            recent_files: Vec::new(),
            recent_folders: Vec::new(),
            shortcuts: Default::default(),
        }
    }
}

impl Settings {
    /// Clamps every value into a sane range (settings files can be edited by hand).
    pub fn sanitize(&mut self) {
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.75, 2.0)
        } else {
            1.0
        };
        self.slideshow_secs = if self.slideshow_secs.is_finite() {
            self.slideshow_secs.clamp(1.0, 120.0)
        } else {
            4.0
        };
        self.export_quality = self.export_quality.clamp(1, 100);
        self.thumbnail_size = self.thumbnail_size.clamp(64, 256);
        self.thumbnail_cache_mb = self.thumbnail_cache_mb.clamp(8, 1024);
        if !crate::localization::is_known_language(&self.language) {
            self.language = "en".into();
        }
        self.recent_files.truncate(MAX_RECENT);
        self.recent_folders.truncate(MAX_RECENT);
    }

    /// Loads settings from `path`. A missing file yields defaults; a corrupted
    /// file is renamed to `*.bad` and defaults are returned.
    pub fn load_from(path: &Path) -> Settings {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(_) => return Settings::default(),
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(mut s) => {
                s.sanitize();
                s
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                Settings::default()
            }
        }
    }

    /// Saves atomically (write to a temporary file, then rename).
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let json =
            serde_json::to_string_pretty(self).map_err(|e| AppError::Config(e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Pushes `path` to the front of a recent list, removing duplicates.
    pub fn push_recent(list: &mut Vec<PathBuf>, path: &Path) {
        list.retain(|p| p != path);
        list.insert(0, path.to_path_buf());
        list.truncate(MAX_RECENT);
    }
}

/// Where the application keeps its data.
#[derive(Clone, Debug)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub portable: bool,
}

impl AppPaths {
    /// Portable mode is active when a file named `portable.flag` (or
    /// `OpenPhotosVZ.portable`) exists next to the executable. Settings are then
    /// stored in a `data` folder next to the executable, and nothing is written
    /// to `%APPDATA%`.
    pub fn resolve() -> AppPaths {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable.flag").exists() || dir.join("OpenPhotosVZ.portable").exists()
                {
                    return AppPaths {
                        data_dir: dir.join("data"),
                        portable: true,
                    };
                }
            }
        }
        let base = config_base_dir();
        AppPaths {
            data_dir: base.join(APP_DIR_NAME),
            portable: false,
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join(SETTINGS_FILE)
    }
}

/// Per-user configuration base: `%APPDATA%` on Windows, `$XDG_CONFIG_HOME` or `~/.config` elsewhere.
fn config_base_dir() -> PathBuf {
    let var = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(windows) {
        var("APPDATA").or_else(|| var("USERPROFILE").map(|h| h.join("AppData").join("Roaming")))
    } else {
        var("XDG_CONFIG_HOME").or_else(|| var("HOME").map(|h| h.join(".config")))
    }
    .unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::load_from(&dir.path().join("nope.json"));
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let s = Settings {
            theme: ThemeChoice::Dark,
            language: "ms".into(),
            export_quality: 77,
            ..Settings::default()
        };
        s.save_to(&path).unwrap();
        let loaded = Settings::load_from(&path);
        assert_eq!(loaded, s);
    }

    #[test]
    fn corrupted_file_is_backed_up_and_defaults_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{ this is not json").unwrap();
        let s = Settings::load_from(&path);
        assert_eq!(s, Settings::default());
        assert!(dir.path().join("settings.json.bad").exists());
    }

    #[test]
    fn partial_file_fills_in_defaults_and_values_are_clamped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(
            &path,
            r#"{"ui_scale": 99.0, "language": "xx", "export_quality": 0}"#,
        )
        .unwrap();
        let s = Settings::load_from(&path);
        assert_eq!(s.ui_scale, 2.0);
        assert_eq!(s.language, "en");
        assert_eq!(s.export_quality, 1);
        assert_eq!(s.thumbnail_size, Settings::default().thumbnail_size);
    }

    #[test]
    fn recent_list_is_deduplicated_and_bounded() {
        let mut list = Vec::new();
        for i in 0..40 {
            Settings::push_recent(&mut list, Path::new(&format!("/p/{i}.png")));
        }
        Settings::push_recent(&mut list, Path::new("/p/39.png"));
        assert_eq!(list.len(), MAX_RECENT);
        assert_eq!(list[0], PathBuf::from("/p/39.png"));
        assert_eq!(
            list.iter()
                .filter(|p| p.as_path() == std::path::Path::new("/p/39.png"))
                .count(),
            1
        );
    }
}
