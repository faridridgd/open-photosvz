# Building Open PhotosVZ

## Requirements
* Current stable Rust, **1.98 or newer** (the `avif-decode` crate declares 1.98 as its minimum). Install via <https://rustup.rs>.
* **NASM** on `PATH` for x86_64 builds (AV1 decoder assembly): `apt install nasm`, `choco install nasm`, or `pacman -S mingw-w64-x86_64-nasm`.
* **Windows MSVC build:** Visual Studio Build Tools (C++ workload) and target `x86_64-pc-windows-msvc`.
* **Windows GNU build:** MinGW-w64 (e.g. MSYS2 `mingw-w64-x86_64-gcc`) and target `x86_64-pc-windows-gnu`.
* **Linux (development only):** `libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`.

## Commands
```sh
cargo build --release                                     # glow (OpenGL) — default
cargo build --release --no-default-features --features wgpu   # WGPU (DX12 / Vulkan)
cargo test
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo deny check          # licences, advisories, sources  (cargo install cargo-deny)
cargo audit               # RustSec advisories             (cargo install cargo-audit)
cargo license             # list dependency licences       (cargo install cargo-license)
cargo about generate about.hbs > THIRD-PARTY-LICENSES.html   # full licence texts (cargo install cargo-about)
```
The Windows icon, manifest (per-monitor DPI, long paths, UTF-8) and version resource are embedded by `build.rs`
via `winresource` when the target is Windows. For the GNU target `windres` must be on `PATH`.

## Regenerating locale files
The four files in `locales/` are generated from a single table so keys can never drift:
`python3 tools/gen_locales.py`. A unit test also checks key and placeholder parity. You may instead edit the JSON
files directly. A `locales/` folder placed next to the executable overrides the embedded translations.

## Release package
CI (`.github/workflows/release.yml`) builds on tags `v*` and publishes
`OpenPhotosVZ-v1.2.0-windows-x64.zip` plus `SHA256SUMS.txt`. Contents:
`OpenPhotosVZ.exe`, `README.txt`, `LICENSE.txt`, `THIRD-PARTY-LICENSES.txt`, `CHANGELOG.txt`, `PRIVACY.txt`, `licenses/` (font licences).
