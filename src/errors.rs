//! Application error type.
//!
//! Every error maps to a localization key (see [`AppError::key`]) so that the
//! user interface can show translated messages. The `Display` output is English
//! and intended for logs and technical details.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),

    #[error("File not found: {0}")]
    NotFound(PathBuf),

    #[error("File is too large ({size} bytes, limit {limit} bytes)")]
    FileTooLarge { size: u64, limit: u64 },

    #[error("Image dimensions {width}x{height} exceed the safety limits")]
    DimensionsTooLarge { width: u32, height: u32 },

    #[error("Image is too large to process safely: {0}")]
    TooLarge(String),

    #[error("Unsupported or unrecognised image format: {0}")]
    Unsupported(String),

    #[error("The decoder failed unexpectedly while reading this file")]
    DecoderPanic,

    #[error("Invalid input: {0}")]
    Invalid(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Platform error: {0}")]
    Platform(String),

    #[error("Metadata error: {0}")]
    Metadata(String),
}

pub type Result<T> = std::result::Result<T, AppError>;

impl AppError {
    /// Localization key describing this error class.
    pub fn key(&self) -> &'static str {
        match self {
            AppError::Io(_) => "error.io",
            AppError::Image(_) => "error.decode",
            AppError::NotFound(_) => "error.not_found",
            AppError::FileTooLarge { .. } => "error.file_too_large",
            AppError::DimensionsTooLarge { .. } | AppError::TooLarge(_) => "error.too_large",
            AppError::Unsupported(_) => "error.unsupported",
            AppError::DecoderPanic => "error.decoder_panic",
            AppError::Invalid(_) => "error.invalid",
            AppError::Config(_) => "error.config",
            AppError::Platform(_) => "error.platform",
            AppError::Metadata(_) => "error.metadata",
        }
    }
}
