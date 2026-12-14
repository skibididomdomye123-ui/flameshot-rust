# Flameshot Rust edition — v15.0.0-beta.1 (prerelease)

> **Beta release.** This is a pre-release build of the Rust port. It is
> not a stable replacement for the original Flameshot yet — see the
> parity document for exactly what works and what does not.

## Highlights

- Modular safe-Rust workspace (`flameshot-core`, `flameshot-pixels`,
  `flameshot-capture`, `flameshot-platform`, `flameshot-gui`) with
  `#![forbid(unsafe_code)]` in all first-party crates.
- Capture: `full` / `screen` / interactive `gui` editor, region
  selection (drag, `--region`, `--last-region`), delay, raw PNG to
  stdout, print-geometry, save with pattern names + `_NUM`
  de-duplication, clipboard copy, pin windows.
- Annotation: pencil, line, arrow, rectangle, ellipse (Circle tool),
  marker, pixelate, invert, circle-count, ASCII text; undo/redo with
  configured `undoLimit`; keyboard shortcuts from the original schema.
- Configuration: same `flameshot.ini` groups/defaults/validation as the
  original, `config --check`, CLI setters, autostart (Linux `.desktop`
  file / Windows registry).
- Tray + daemon on Windows (single hidden event loop hosting editor,
  config, launcher, pin and info windows), `flameshot-cli` console
  wrapper for the GUI binary.

## Verification

- `cargo test --workspace`: 114 tests pass
- `cargo clippy --workspace --all-targets`: 0 warnings
- `cargo fmt --all --check`: clean
- Live smoke on Windows: real desktop capture (`full --raw` produces a
  valid PNG), save-to-path, screen capture, config setters/check,
  daemon start

## Known limitations (see docs/PARITY.md for the full matrix)

- Editor is a windowed egui editor, not the original fullscreen overlay;
  magnifier/colour-wheel/layers/grid overlays are not included.
- Linux/macOS backends are written but were not compiled on this
  Windows development host; the Linux freedesktop Screenshot portal is
  not used (capture goes through `xcap`), and the Linux tray is stubbed.
- Unsupported in this beta: Imgur upload, update checker, global
  hotkeys, D-Bus service interface, single-instance enforcement,
  save dialog, full Unicode/system-font text rendering.

## Install

Build from source (no prebuilt installers are attached to this beta):

```bash
cargo build --release --workspace
./target/release/flameshot --help
```

GPL-3.0-or-later, matching the original project.
