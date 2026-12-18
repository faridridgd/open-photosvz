//! Decoder backends for formats that the `image` crate cannot (or should not) handle:
//! AVIF (pure-Rust rav1d), JPEG XL (pure-Rust jxl-oxide) and Nikon NEF (embedded preview).

pub mod avif;
pub mod jxl;
pub mod nef;

use crate::errors::{AppError, Result};
use std::path::Path;

/// Reads a whole file, mapping "not found" to the dedicated error.
pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>> {
    std::fs::read(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::NotFound(path.to_path_buf())
        } else {
            AppError::Io(e)
        }
    })
}

pub(crate) fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}
