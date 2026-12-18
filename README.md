# Open PhotosVZ

A fast, private, open-source **photo viewer and basic editor for Windows 10/11**, written in Rust with egui.
Fully offline — no telemetry, no ads, no accounts, no network access of any kind.

* Version **1.2.0 (Beta)** · MIT licence · (c) 2026 - 2027 faridridgd
* Repository: <https://github.com/faridridgd/open-photosvz>

> **Beta status.** The code is complete and covered by automated tests on Linux, but this release has **not yet been
> run on a real Windows machine by the author**. See [docs/TESTED-PLATFORMS.md](docs/TESTED-PLATFORMS.md) for exactly what
> was and was not verified. Please report problems on the issue tracker.

## Features

**Viewer** — open file / folder, drag-and-drop, previous / next, collapsible thumbnail gallery, mouse-wheel zoom toward
the cursor, pan, fit-to-window, true 100 %, rotate / flip, slideshow, animated GIF / WebP playback with frame stepping,
checkerboard for transparency, recent files and folders, copy image / copy path, show in Explorer, fullscreen.
Large images are decoded in background threads; thumbnails are lazy and held in a bounded cache.

**Formats (view):** JPEG, PNG, BMP, GIF, WebP, TIFF, ICO, PNM, TGA, QOI, **AVIF**, **JPEG XL**, **Nikon NEF** (shows the embedded JPEG preview, not a RAW development).
**Formats (export):** JPEG, PNG, WebP (lossless), BMP, TIFF, QOI.

**Editor (non-destructive)** — crop with handles and aspect presets (free, original, 1:1, 4:3, 3:2, 16:9, 9:16, custom),
resize (pixels / percent, aspect lock, nearest / bilinear / bicubic / Lanczos3), rotate / flip, brightness, contrast,
saturation, exposure, gamma, hue, sharpness, colour temperature, grayscale, sepia, invert; live preview, undo / redo,
reset, before/after comparison. Your original file is never changed unless you explicitly choose *Overwrite original*
and confirm.

**Export** — Save, Save As, Export as new file; JPEG quality, PNG compression level, strip or preserve metadata
(JPEG/PNG), overwrite confirmation, size estimate, and clear warnings (lost transparency, animation flattened, …).

**Properties** — file, image, EXIF and GPS details with per-row copy, copy all, export to JSON / TXT, on-demand SHA-256.
Missing values are shown as *Not Available*. GPS is text only: no map is loaded.

**Interface** — light / dark / system theme, accent colour, UI scale, English · Bahasa Malaysia · 简体中文 · हिन्दी,
configurable keyboard shortcuts (via `settings.json`), portable mode.

## Install

Download `OpenPhotosVZ-v1.2.0-windows-x64.zip` from the Releases page, verify it against the published
`SHA256SUMS.txt`, extract anywhere and run `OpenPhotosVZ.exe`. No installer, no admin rights.
*Settings → Windows integration → Add to "Open with"* registers the app for the current user only; your default
photo app is never changed automatically.

**Portable mode:** create an empty file named `portable.flag` next to `OpenPhotosVZ.exe`; settings then live in `./data`.

## Build from source

Requires a current stable Rust (1.98 or newer, because of the AVIF decoder) and, on x86_64, [NASM](https://www.nasm.us/) on `PATH` (assembly optimisations of the AV1 decoder).

```sh
cargo run --release                           # OpenGL (glow) backend, default
cargo build --release --no-default-features --features wgpu   # WGPU (DX12/Vulkan) backend
cargo test
```

Windows MSVC (`x86_64-pc-windows-msvc`) and GNU (`x86_64-pc-windows-gnu`) builds are produced by CI; see
[docs/BUILDING.md](docs/BUILDING.md). The renderer can also be chosen at launch with `--glow` / `--wgpu` (when compiled in).

## Keyboard shortcuts

| Action | Shortcut | Action | Shortcut |
|---|---|---|---|
| Open image | Ctrl+O | Previous / next | ← / → |
| Open folder | Ctrl+Shift+O | Zoom in / out | + (or =) / − |
| Save | Ctrl+S | Fit to window | Ctrl+0 |
| Save as | Ctrl+Shift+S | Actual size (100 %) | Ctrl+1 |
| Undo | Ctrl+Z | Rotate clockwise | Ctrl+R |
| Redo | Ctrl+Y / Ctrl+Shift+Z | Toggle editor | Ctrl+E |
| Copy image | Ctrl+C | Toggle properties | Alt+Enter |
| Fullscreen | F11 | Slideshow | F5 |
| Exit / cancel | Esc | | |

The authoritative list is shown in *Settings → Keyboard shortcuts*. Override with a `"shortcuts"` map in `settings.json`,
e.g. `{"shortcuts": {"rotate_cw": "Ctrl+R"}}`.

## Honest limitations

See [docs/LIMITATIONS.md](docs/LIMITATIONS.md). In short: WebP export is lossless only; metadata is preserved only for
JPEG and PNG and the ICC profile is not carried over; the edit preview uses a ≤2048 px proxy (export uses full
resolution); animated images are edited/exported as their first frame; there is no in-app shortcut editor yet;
HEIC, SVG and full camera-RAW development are **planned, not supported**; AVIF, JPEG XL and NEF are view-only.

## Privacy

Nothing leaves your computer. See [PRIVACY.md](PRIVACY.md).

## Contributing, security, licence

[CONTRIBUTING.md](CONTRIBUTING.md) · [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md) · [SECURITY.md](SECURITY.md) ·
[CHANGELOG.md](CHANGELOG.md) · [LICENSE](LICENSE) · [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt)
