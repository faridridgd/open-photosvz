//! Windows integration (with harmless fallbacks on other systems so the project can be
//! developed and tested anywhere).

use crate::errors::{AppError, Result};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Parses the command line (`OpenPhotosVZ.exe "C:\Pictures\example.jpg"`).
/// The first argument that is not a flag is the file or folder to open.
/// Uses `args_os`, so non-UTF-8 / Unicode paths survive intact.
pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> Option<PathBuf> {
    args.into_iter()
        .skip(1)
        .find(|a| !a.to_string_lossy().starts_with("--"))
        .map(PathBuf::from)
}

/// Opens the file manager with `path` selected.
pub fn reveal_in_file_manager(path: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // `explorer /select,"C:\path with spaces\file.jpg"` needs the quoting preserved verbatim.
        std::process::Command::new("explorer.exe")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map_err(|e| AppError::Platform(e.to_string()))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let dir = path.parent().unwrap_or(Path::new("."));
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map_err(|e| AppError::Platform(e.to_string()))?;
        Ok(())
    }
}

/// Opens a URL in the default browser. Only called after an explicit click on a link.
pub fn open_url(url: &str) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .raw_arg(format!("/C start \"\" \"{url}\""))
            .spawn()
            .map_err(|e| AppError::Platform(e.to_string()))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| AppError::Platform(e.to_string()))?;
        Ok(())
    }
}

pub mod file_assoc;
pub use file_assoc::{
    is_registered, open_default_apps_settings, register_open_with, unregister_open_with,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_non_flag_argument_is_the_path() {
        let args = vec![
            OsString::from("OpenPhotosVZ.exe"),
            OsString::from("--something"),
            OsString::from("C:\\Pictures\\ünï cödé.jpg"),
        ];
        assert_eq!(
            parse_args(args),
            Some(PathBuf::from("C:\\Pictures\\ünï cödé.jpg"))
        );
        assert_eq!(parse_args(vec![OsString::from("x")]), None);
    }
}
