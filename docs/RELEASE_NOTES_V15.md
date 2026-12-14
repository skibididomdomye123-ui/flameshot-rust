# Flameshot Rust edition — v15.0.0

First stable release of the safe-Rust rewrite of Flameshot.

## Download

| Asset | Contents |
|---|---|
| `flameshot-15.0.0-windows-x64.zip` | `flameshot.exe` + `flameshot-cli.exe` — unzip anywhere, run `flameshot.exe` (daemon) or `flameshot-cli.exe` from a terminal |
| `flameshot-15.0.0-linux-x64.tar.gz` | `flameshot` + `flameshot-cli` + `flameshot.desktop` — unpack, put the binaries on your `PATH` |
| `flameshot-15.0.0-macos-arm64.zip` | `Flameshot.app` bundle (Apple silicon) — move to `/Applications` |

Build from source instead: `cargo build --release --workspace`.

## Highlights

- Modular safe-Rust workspace (`flameshot-core`, `flameshot-pixels`,
  `flameshot-capture`, `flameshot-platform`, `flameshot-gui`) with
  `#![forbid(unsafe_code)]` in all first-party crates.
- Capture: `full` / `screen` / interactive fullscreen `gui` editor,
  region selection (drag, `--region`, `--last-region`, `--accept-on-select`),
  delay, raw PNG to stdout, print-geometry, save with pattern names +
  `_NUM` de-duplication and a native save dialog, clipboard copy, pin
  windows.
- Annotation: pencil, line, arrow, rectangle, ellipse, marker,
  pixelate, invert, circle-count, text; object selection/move/delete,
  layers panel, grid snap, magnifier patch, XYWH readout, undo/redo
  with configured `undoLimit`.
- Platform: Windows forced-`PrintScreen` and configurable global
  hotkeys, tray + daemon, autostart, sort-of-single-instance locking,
  notifications; clipboard with daemon hosting semantics.
- Imgur upload from the editor (with confirmation), upload history,
  copy-URL-after-upload; GitHub update checker (startup + tray manual
  check).
- Configuration compatible with the original `flameshot.ini`
  (same groups/defaults/validation), `config --check`, CLI setters.

## Verification

- `cargo test --workspace`: 122 tests pass
- `cargo clippy --workspace --all-targets`: 0 warnings
- `cargo fmt --all --check`: clean
- Live smoke on Windows: real desktop capture (`full --raw` valid PNG),
  save-to-path, screen capture, config setters/check, daemon +
  hotkeys start, tray creation

## Known limitations (see docs/PARITY.md for the full matrix)

- The editor is a fullscreen window over a **pre-captured** image, not
  the original transparent overlay over the live desktop; colour
  wheel, per-object reshape handles and the monitor-picker thumbnails
  are not included.
- Linux capture does not use the freedesktop Screenshot portal
  (`xcap` internals instead — GNOME Wayland without `wlr-screencopy`
  may fail where the original works); the Linux tray is stubbed.
  macOS/Linux builds are produced by CI but were developed on Windows.
- Text rendering is a built-in ASCII bitmap font (no system fonts or
  Unicode shaping yet); stroke rasterisation is not pixel-identical
  to QPainter.
- The config `buttons` key is stored as comma-separated tool IDs in
  this edition (original binary `@Variant` values fall back to
  defaults).

GPL-3.0-or-later, matching the original project.
