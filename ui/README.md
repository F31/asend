# asend UI source

Shared, platform-neutral UI source and per-platform UI entrypoints live here.
Rust crates embed these files at compile time; no JavaScript framework or bundler
is required.

## Layout

- `shared/js/`: platform-neutral DOM/dialog helpers and, as platforms are added,
  shared API/state/component modules.
- `shared/styles/`: design tokens, reset/base styles and shared components.
- `desktop/js/`: desktop application composition in ordered source partials.
- `desktop/styles/`: desktop layout/page styles.
- `desktop/index.html`: desktop HTML shell.
- `manifest.txt`: single ordered asset manifest consumed by `loader.mjs` and the
  desktop crate build script (`crates/asend-desktop/build.rs`).
- `loader.mjs`: test/build helper that resolves and concatenates manifest entries.

The Rust desktop composition root generates `ui_assets.rs` at compile time and
serves one composed `/app.js` and one `/style.css` route while keeping source files
split by responsibility. New platforms should add their own `apps/` shell and reuse
`shared/` modules; do not add platform assets to Rust crate directories. Platform HTTP
transport and auth belong in a platform adapter (`desktop/js/01-http-client.js` is
the current desktop loopback adapter).
