//! Embeds the Windows icon, version information and application manifest when
//! building for Windows. On other targets this script does nothing.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icons/app.ico");
    println!("cargo:rerun-if-changed=assets/windows/app.manifest");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.2.0".into());
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icons/app.ico");
    res.set_manifest_file("assets/windows/app.manifest");
    res.set("ProductName", "Open PhotosVZ");
    res.set(
        "FileDescription",
        "Open PhotosVZ - open-source photo viewer and basic image editor",
    );
    res.set("CompanyName", "faridridgd");
    res.set(
        "LegalCopyright",
        // Shown in Explorer: right-click OpenPhotosVZ.exe > Properties > Details.
        // Keep identical to `open_photosvz::COPYRIGHT` (a unit test checks this).
        "(c) 2026 - 2027 faridridgd - MIT License",
    );
    res.set("OriginalFilename", "OpenPhotosVZ.exe");
    res.set("InternalName", "OpenPhotosVZ");
    res.set("ProductVersion", &version);
    res.set("FileVersion", &version);
    if let Err(e) = res.compile() {
        // Do not fail the whole build if the resource compiler is missing; the program still works.
        println!("cargo:warning=could not embed Windows resources: {e}");
    }
}
