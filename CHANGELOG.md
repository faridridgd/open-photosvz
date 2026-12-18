# Changelog

## 1.2.0 — Beta (2026-12-18)
### Added
* **AVIF** viewing (pure-Rust `rav1d` decoder): 8/10/12-bit, grayscale, alpha channel. Rotation/mirror boxes (`irot`/`imir`) and HDR tone mapping are not applied; only the primary image of sequences is shown.
* **JPEG XL (.jxl)** viewing (pure-Rust `jxl-oxide`): lossless and lossy, grayscale, alpha, orientation, converted to sRGB. First frame only for animations; CMYK is rejected.
* **Nikon NEF** viewing: displays the full-size JPEG preview embedded in the file (RAW data is **not** developed). EXIF/camera details are read from the NEF.
* All three formats go through the same decoding limits (file size, dimensions, memory) and panic guard as other formats, and are included in "Open with" registration.
### Changed
* Version 1.2.0; copyright line is now "(c) 2026 - 2027 faridridgd - MIT License" in the About dialog, the LICENSE file and the Windows file properties (right-click the `.exe` → Properties → Details).
* AVIF, JPEG XL and NEF are *view-only*: export formats are unchanged.
* New dependencies: `avif-decode` (BSD-3-Clause; pulls in `avif-parse`, **MPL-2.0**, and `rav1d`, BSD-2-Clause), `jxl-oxide` (MIT OR Apache-2.0). Building now requires NASM on x86_64 (for rav1d assembly) and a current stable Rust: `avif-decode` declares Rust 1.98 as its minimum.

## 1.0.0 — Beta (2026)
First public release: viewer, non-destructive editor, export, properties panel, four languages, light/dark themes,
portable mode, glow and wgpu backends. See docs/LIMITATIONS.md and docs/TESTED-PLATFORMS.md.
