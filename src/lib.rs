//! Open PhotosVZ - a lightweight, privacy-focused, open-source photo viewer and basic
//! image editor built with Rust for Windows.
//!
//! The crate is split into a UI-independent core (decoding, metadata, editing, export,
//! settings, localization) and the egui front end (`app`, `ui`). The core is exercised
//! by unit and integration tests.

pub mod app;
pub mod config;
pub mod editor;
pub mod errors;
pub mod export;
pub mod gallery;
pub mod localization;
pub mod metadata;
pub mod platform;
pub mod ui;
pub mod utils;
pub mod viewer;

pub const APP_NAME: &str = "Open PhotosVZ";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const RELEASE_STAGE: &str = "Beta";
pub const DEVELOPER: &str = "faridridgd";
pub const REPO_URL: &str = "https://github.com/faridridgd/open-photosvz";
