# What has actually been tested

Honest status for release 1.0.0 (Beta).

| Area | Status |
|---|---|
| Unit and integration tests (`cargo test`, 117 tests) | **Passing on Linux x86_64** (Rust 1.97) |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | Clean on Linux |
| `cargo check` for both backends (`glow`, `wgpu`) | Compiles on Linux |
| `cargo deny check` (licences, advisories, sources) | Passing at release time |
| Release build (`cargo build --release`) | Succeeds on Linux |
| **Windows 10/11 runtime** (rendering, native file dialogs, drag-drop, clipboard image) | **Not tested by the author.** Windows builds are produced by CI; nobody has yet run them. |
| GUI on Linux (Xvfb virtual display, software OpenGL) | **Smoke-tested**: the app starts, opens an image, shows thumbnails, toolbar, status bar, properties panel, editor sidebar and the Settings window, and persists settings. Crop dragging, export dialogs, slideshow, animation playback, drag-and-drop and real-GPU rendering were **not** exercised interactively. |
| Windows MSVC / GNU cross-builds | **Not built in the development environment** (the Windows Rust targets could not be downloaded). CI builds both. |
| Glow vs WGPU rendering on real GPUs | Not tested |
| "Open with" registration (HKCU via `reg.exe`) | Not tested |
| High-DPI / multi-monitor | Not tested |

If you try a Windows build, please report results (OS version, GPU, backend) via the issue tracker.
