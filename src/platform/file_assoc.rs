//! "Open With" registration for the *current user* (HKCU, no administrator rights).
//!
//! Windows 10/11 does not allow programs to set the default app silently, and this
//! application never tries to. Registering only adds Open PhotosVZ to the "Open with"
//! list; the user then chooses defaults in Windows Settings (a button opens that page).
//! Nothing is changed unless the user clicks the corresponding button.

use crate::errors::{AppError, Result};
use crate::viewer::decode::SUPPORTED_EXTENSIONS;

pub const APP_KEY: &str = "OpenPhotosVZ.exe";

/// The `reg add` commands that registration performs (also used by tests/docs).
pub fn registration_commands(exe: &str) -> Vec<Vec<String>> {
    let base = format!("HKCU\\Software\\Classes\\Applications\\{APP_KEY}");
    let mut cmds = vec![
        vec![
            "add".into(),
            format!("{base}\\shell\\open\\command"),
            "/ve".into(),
            "/d".into(),
            format!("\"{exe}\" \"%1\""),
            "/f".into(),
        ],
        vec![
            "add".into(),
            base.clone(),
            "/v".into(),
            "FriendlyAppName".into(),
            "/d".into(),
            "Open PhotosVZ".into(),
            "/f".into(),
        ],
    ];
    for ext in SUPPORTED_EXTENSIONS {
        cmds.push(vec![
            "add".into(),
            format!("{base}\\SupportedTypes"),
            "/v".into(),
            format!(".{ext}"),
            "/d".into(),
            String::new(),
            "/f".into(),
        ]);
    }
    cmds
}

#[cfg(windows)]
fn reg(args: &[String]) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = std::process::Command::new("reg.exe")
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| AppError::Platform(e.to_string()))?;
    if status.success() {
        Ok(())
    } else {
        Err(AppError::Platform(format!("reg.exe exited with {status}")))
    }
}

#[cfg(windows)]
pub fn register_open_with() -> Result<()> {
    let exe = std::env::current_exe().map_err(AppError::Io)?;
    for cmd in registration_commands(&exe.display().to_string()) {
        reg(&cmd)?;
    }
    Ok(())
}

#[cfg(windows)]
pub fn unregister_open_with() -> Result<()> {
    reg(&[
        "delete".into(),
        format!("HKCU\\Software\\Classes\\Applications\\{APP_KEY}"),
        "/f".into(),
    ])
}

#[cfg(windows)]
pub fn is_registered() -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("reg.exe")
        .args([
            "query",
            &format!("HKCU\\Software\\Classes\\Applications\\{APP_KEY}"),
        ])
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn open_default_apps_settings() -> Result<()> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("cmd")
        .raw_arg("/C start \"\" \"ms-settings:defaultapps\"")
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| AppError::Platform(e.to_string()))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn register_open_with() -> Result<()> {
    Err(AppError::Platform(
        "Open With registration is only available on Windows".into(),
    ))
}
#[cfg(not(windows))]
pub fn unregister_open_with() -> Result<()> {
    Err(AppError::Platform(
        "Open With registration is only available on Windows".into(),
    ))
}
#[cfg(not(windows))]
pub fn is_registered() -> bool {
    false
}
#[cfg(not(windows))]
pub fn open_default_apps_settings() -> Result<()> {
    Err(AppError::Platform("only available on Windows".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registration_only_touches_current_user_hive() {
        let cmds = registration_commands("C:\\Apps\\OpenPhotosVZ.exe");
        assert!(cmds.len() > SUPPORTED_EXTENSIONS.len());
        for c in &cmds {
            assert!(c.iter().any(|a| a.starts_with("HKCU\\")), "{c:?}");
            assert!(
                !c.iter().any(|a| a.starts_with("HKLM")),
                "must never write machine-wide keys"
            );
        }
        assert!(
            cmds[0]
                .iter()
                .any(|a| a == "\"C:\\Apps\\OpenPhotosVZ.exe\" \"%1\"")
        );
    }
}
