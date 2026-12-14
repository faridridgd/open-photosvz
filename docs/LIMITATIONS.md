# Known limitations and planned features

## Limitations in 1.0.0
* **Beta, Windows runtime unverified** — see TESTED-PLATFORMS.md.
* **WebP export is lossless only** (the encoder in the `image` crate does not offer lossy WebP).
* **Metadata preservation** works for JPEG (EXIF/APP1) and PNG (eXIf) output only. EXIF orientation is reset to 1 because
  the pixels are already rotated. **ICC colour profiles are not carried over** on export. Other formats drop metadata.
* **Animated GIF/WebP** are played back, but the editor works on, and exports, the first frame only (a warning is shown).
* **Editing preview** runs on a proxy of at most 2048 px on the long side so sliders stay responsive; export renders at full resolution.
* **No colour management**: images are displayed as sRGB regardless of their embedded profile.
* **Safety limits**: files over 1 GiB, images over 32 768 px per side or 256 MP, and allocations over 2 GiB are refused (decompression-bomb protection).
* **Keyboard shortcuts** can be changed by editing `settings.json`; there is no in-app rebinding UI yet.
* **Rendering backend** changes take effect after restart.
* **Clear caches** clears in-memory caches only (there is no on-disk cache).
* The bundled CJK font is a GB2312 subset of Noto Sans CJK SC: very rare Chinese characters may show as boxes.
  Japanese/Korean UI languages are not provided.
* Dates are shown in local time.

## Planned (not implemented, not advertised in the app)
AVIF, HEIC/HEIF, SVG viewing, camera RAW, in-app shortcut editor, lossy WebP export, ICC-aware display and export,
animated image editing, batch operations, more translations.
