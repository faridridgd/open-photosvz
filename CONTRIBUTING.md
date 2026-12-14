# Contributing

Thanks for helping! Bug reports, translations and pull requests are welcome.

1. Fork, create a branch, make focused changes.
2. Before pushing run: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo deny check`.
3. **No new network code, telemetry or non-permissive dependencies.** New dependencies must be MIT/Apache/BSD/ISC/Zlib-style (see `deny.toml`).
4. **No hard-coded UI text:** add keys to `tools/gen_locales.py` (all four languages) and run it; tests check parity.
5. Add tests for new logic (`tests/` for end-to-end, `#[cfg(test)]` modules for units).
6. Don't claim a feature in the UI or docs unless it works. Planned features belong in `docs/LIMITATIONS.md`.

Architecture overview: `viewer/` (decode, zoom, transform, async loader), `editor/` (non-destructive edit state, history, crop,
adjustments), `export/`, `metadata/`, `gallery/`, `config`, `localization`, `platform/` (Windows integration), `ui/` (egui),
`app.rs` (application state and event loop).
