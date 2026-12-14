# Flameshot Rust Rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task in this session. Steps use checkbox (`- [ ]`) syntax for tracking. The user directed "begin rewriting now", which supplies the execution method (native, in-session) and waives a pre-build design-approval pause per brainstorming skill exception for explicit build instructions.

**Goal:** Reimplement Flameshot (C++/Qt, in `../flameshot-original`, untouched) as a modular, safe Rust workspace preserving capture, region selection, annotation, image editing, clipboard, shortcuts, tray, configuration and platform integrations, with tests for every migrated feature and unsupported features documented rather than claimed.

**Architecture:** Pure core types/config/CLI (`flameshot-core`, no GUI deps) → pixel buffer + drawing primitives (`flameshot-pixels`, on the `image` crate) → capture engine trait with mock + real Windows backend (`flameshot-capture`, `xcap`) → OS integration traits (clipboard/tray/autostart/notifier, `flameshot-platform`) → egui editor whose state machine is pure and headless-testable (`flameshot-gui`) → thin binary (`flameshot` + `flameshot-cli` Windows wrapper). Every crate authored by this project has `#![forbid(unsafe_code)]`; unsafe lives only inside third-party crates (xcap/arboard/tray backends).

**Tech Stack:** Rust 1.100 (local toolchain), `image`, `arboard`, `xcap` (Windows target), `tray-icon`/`muda` (Windows target), `winreg` (Windows target), `eframe`/`egui` with glow backend.

**Spec:** `../flameshot-architecture-report-vi.md` (technical architecture report) + user requirements of 2026-12-14 (preserve functionality list, modular workspace, tests per feature, `cargo test/clippy/fmt`, separate directory, no completion claim until verified).

## Global Constraints

- Original repository `../flameshot-original` is read-only for this work; the Rust workspace is `../flameshot-rust`.
- Safe Rust in authored code: `#![forbid(unsafe_code)]` in every crate of this workspace.
- Files target ≤ 400 LOC each; split modules by responsibility.
- Avoid unnecessary dependencies: core has **zero** dependencies; pixels depends only on `image`; platform backends are cfg-gated per OS.
- Preserve original observable semantics where documented/probed: CLI subcommands/options/checkers, `CaptureRequest` task bitmask values, `CaptureTool::Type` numeric IDs (including the skipped 7 kept for config compatibility), config keys + defaults + INI groups (`General`/`Shortcuts`), filename pattern/auto-numerate behaviour, region format `WxH+X+Y`, region parse rules (`all`, `screen<N>`), exit-code meanings.
- Every migrated feature gets at least one automated test; GUI/OS glue that cannot run headlessly gets pure-logic tests plus explicit unsupported notes in `docs/PARITY.md`.
- No completion claim until `cargo test`, `cargo clippy`, `cargo fmt` have actually run green on this machine; anything not verified is listed as unsupported/partial.

## Approaches considered (brainstorming, decided by directive to build now)

1. **egui/eframe + trait backends (chosen).** Immediate-mode GUI suits a screenshot overlay/editor, pure-Rust backends compile on this Windows host without system GUI libraries, and the editor state machine can be extracted pure for headless tests.
2. **Iced.** Nice widget model but larger compile/runtime surface and a steeper custom-canvas story for annotation; rejected for this port.
3. **GTK4 / Qt-style native bindings.** Closest widget parity but needs system libraries not present/appropriate on this Windows host; rejected.
4. **Tauri/WebView.** Heavy runtime (system WebView), screenshot overlay semantics awkward; rejected.

## Review Focus

- Multi-monitor + mixed-DPI: crop math must not return an off-by-scale region (tested via pure `crop_to_monitor` cases mirroring `screengrabber.cpp`).
- Clipboard-with-quit: after this process exits, copied image must still be available on Windows (arboard provides owning X11-style semantics on Linux; on Windows clipboard data is copied by the OS — test is trait-level + manual note).
- CLI task defaults: `full`/`screen` with no output flag must auto-save (original behaviour in `main.cpp`); `gui --accept-on-select` likewise.
- Config file written by the original app must load in Rust and vice versa for the `General` keys (INI round-trip test against `flameshot.example.ini` shapes).
- Exit paths: `--raw` must emit only PNG bytes on stdout (no logs), because scripts pipe it (original `tests/action_options.sh` relies on this).

## File Structure

```text
flameshot-rust/
├── Cargo.toml                      workspace, edition 2021, lints
├── README.md, docs/PARITY.md       build/run + parity & unsupported matrix
├── crates/
│   ├── core/        (types, region, capture request, tool ids, config INI/schema/defaults,
│   │                 filename/strftime, shortcuts, CLI parser, history names, logger)
│   ├── pixels/      (RGBA buffer on image.rs, drawing primitives, mini bitmap text, colour parsing)
│   ├── capture/     (ScreenCapture trait, MonitorInfo, mock backend, xcap Windows backend, crop math)
│   ├── platform/    (Clipboard/Tray/Autostart/Notifier traits; arboard, tray-icon, winreg impls cfg-gated)
│   └── gui/         (pure EditorState + Annotation, egui application shell)
└── src/
    ├── main.rs                     flameshot binary: daemon/gui/full/screen/launcher/config dispatch
    └── bin/flameshot-cli.rs        Windows console wrapper spawning sibling flameshot.exe
```

### Task 1: Workspace scaffold + flameshot-core types

**Files:** create workspace `Cargo.toml`, `crates/core/{Cargo.toml,src/lib.rs,src/region.rs,src/capture.rs,src/tool.rs}`
**Test:** `crates/core/tests/region.rs`, `crates/core/tests/tool_ids.rs`

- [ ] Write failing tests: parse `800x600+10+20`, reject malformed, `all`/`screen2` sentinel handling; normalize negative origin; tool id round-trip for every original Type value (0..=6, 8..=24, skip 7) and `button_order()` equals original priority list.
- [ ] Run `cargo test -p flameshot-core` — verify RED (module missing).
- [ ] Implement `Region`, `CaptureMode`, `ExportTask` bitflags with original bit values, `CaptureRequest` builder, `ToolType::from_id/to_id`.
- [ ] Run `cargo test -p flameshot-core` — GREEN.

### Task 2: flameshot-core config, filename, shortcuts, CLI, history, logger

**Files:** `crates/core/src/{config.rs,filename.rs,shortcuts.rs,cli.rs,history.rs,logger.rs}`
**Test:** `crates/core/tests/{config,filename,cli,history}.rs`

- [ ] Write failing tests: INI round-trip incl. unknown-key detection, defaults (`drawThickness=3`, `contrastOpacity=190`, `undoLimit=100`), range validation; strftime `%F_%H-%M` expansion, auto-numerate `_1` on collision via injected predicate; CLI parse matrix for the 5 subcommands incl. checkers (bad colour/delay/region/path/bool rejected, `-n` meaning differs per subcommand, `full` without task gets SAVE default); history pack/unpack; logger target routing to memory sink.
- [ ] Run tests — RED.
- [ ] Implement modules to GREEN. Config defaults table must match `confighandler.cpp:75-216` read in the architecture report.

### Task 3: flameshot-pixels drawing engine

**Files:** `crates/pixels/{Cargo.toml,src/lib.rs,src/buffer.rs,src/draw.rs,src/text.rs,src/color.rs}`
**Test:** `crates/pixels/tests/draw.rs`, `crates/pixels/tests/color.rs`

- [ ] Write failing tests on a solid buffer: pencil path paints its colour, line endpoints, rect outline border-only, circle outline, arrow head pixels, marker alpha-blends (result between bg and fg), pixelate makes block uniform, invert flips RGB not alpha, circlecount draws disc+digit, text "HI" paints pixels, crop bounds clamping, PNG encode/decode round-trip.
- [ ] Run tests — RED.
- [ ] Implement with `image` crate only (`RgbaImage`), own thick-stroke rasteriser (distance-to-segment), own 3x5 bitmap font for ASCII.
- [ ] Run tests — GREEN.

### Task 4: flameshot-capture engine

**Files:** `crates/capture/{Cargo.toml,src/lib.rs,src/mock.rs,src/crop.rs,src/xcap_backend.rs (cfg windows),src/lib.rs trait}`
**Test:** `crates/capture/tests/capture.rs`

- [ ] Write failing tests: mock backend returns deterministic pattern per monitor size; `crop_to_monitor` math (logical→physical scale, DPR rescale, intersecting bounds) on synthetic multi-monitor layouts incl. negative origins; screen index out of range errors.
- [ ] Run tests — RED.
- [ ] Implement trait + mock + pure crop; Windows backend via `xcap` (Monitor::all/current, capture_image); non-Windows backend returns `CaptureError::UnsupportedPlatform` (portal integration documented as pending in PARITY).
- [ ] Run tests — GREEN (xcap code compiles; live capture exercised in Task 7 smoke test).

### Task 5: flameshot-platform OS integration

**Files:** `crates/platform/{Cargo.toml,src/lib.rs,src/clipboard.rs,src/tray.rs,src/autostart.rs,src/notify.rs}`
**Test:** `crates/platform/tests/platform.rs`

- [ ] Write failing tests: in-memory clipboard set/get image+text semantics (daemon-hosting contract); autostart file content builder (Linux `.desktop` exact format from original), Windows registry key path builder + macOS `osascript` command builder as pure strings; notify command args builder (Linux `notify-send` argv shape).
- [ ] Run tests — RED.
- [ ] Implement traits; real clipboard via `arboard`; tray via `tray-icon` on Windows (stub `Unsupported` elsewhere); autostart writes file (Linux) / registry `winreg` (Windows) / spawns `osascript` (macOS, cfg-gated code, builder tested everywhere); notifier logs always + spawns `notify-send` on Linux.
- [ ] Run tests — GREEN.

### Task 6: flameshot-gui editor (pure state + egui shell)

**Files:** `crates/gui/{Cargo.toml,src/lib.rs,src/annotation.rs,src/editor.rs,src/app.rs,src/shortcuts.rs}`
**Test:** `crates/gui/tests/editor.rs`

- [ ] Write failing tests for the pure state machine: drag creates selection region normalized; tool draw start/move/end creates annotation and renders expected pixels via pixels crate; undo/redo stacks; resize/move selection by 1px steps; keyboard map matches original defaults (P/D/A/S/R/C/M/T/B, Ctrl+Z/Y, Ctrl+C/S/Q/O, Esc, arrows, Space panel toggle action); commit produces cropped annotated image; cancel produces `None`.
- [ ] Run tests — RED.
- [ ] Implement `EditorState` + `Annotation` rendering on `flameshot-pixels`; egui shell (eframe, glow): texture display, drag selection, pointer drawing per active tool, toolbar, keyboard handling through the tested map, returns `EditorOutcome { image, tasks }` via channel/callback; windowed editor (fullscreen overlay differs from original — documented).
- [ ] Run tests — GREEN; `cargo check -p flameshot-gui` compiles the shell.

### Task 7: Binary wiring (main + flameshot-cli), daemon, launcher, config GUI entry

**Files:** `src/main.rs`, `src/bin/flameshot-cli.rs`
**Test:** `crates/core/tests/cli.rs` (already), binary smoke checks run manually below

- [ ] Wire dispatch: no args → daemon loop (tray events polled; Quit from tray menu); `gui`/`screen -e` → capture + editor + export tasks; `full`/`screen` → capture + tasks (auto-save default); `--raw` writes PNG only to stdout; `--print-geometry`; config flags mutate INI, `--check` validates and sets exit code, bare `config` opens editor-style settings window (reuse gui shell settings panel); `launcher` → list apps via platform enumeration (`.desktop` parser in core for Linux; Windows Start Menu names, launch via `Command`) in a simple egui list, documented simplification.
- [ ] Smoke-run the built binary headlessly: `--help`, `--version`, `config --check` on a temp config, `full --raw` produces a valid PNG file, `full -p <tmpdir>` writes a PNG with pattern name. Record outputs as parity evidence.
- [ ] `flameshot-cli`: spawn sibling `flameshot` with inherited stdio via `std::process::Command`, forward exit code; no-args returns immediately (daemon spawn, detached).

### Task 8: Parity docs + full verification crucible

**Files:** `docs/PARITY.md`, `README.md`

- [ ] Write parity matrix: each original feature → Rust status (Implemented/Partial/Unsupported) with the test or smoke evidence; unsupported list must include at minimum: Linux portal capture (pending zbus/portal backend), macOS capture backend, fullscreen-overlay editor chrome, GNOME clipboard fetch handshake, pixel-perfect QPainter rendering, full Unicode text tool font, KWin/GNOME-specific adapters, Imgur upload (compile-time feature parity decision), autostart on macOS via official API.
- [ ] Run `cargo fmt`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` (max 5 self-healing iterations, log failures honestly); re-run smoke checks after any fix.
- [ ] Re-verify original untouched: file count/content listing of `../flameshot-original` unchanged (507 files).

## Self-review

- Every user requirement maps to a task: capture behaviour (T4+T7), region selection (T1,T6), annotation/image editing (T3,T6), clipboard (T5,T7), shortcuts (T2,T6), tray (T5,T7), config (T2,T7), platform integrations (T4,T5 + PARITY), modular workspace (file structure), tests per feature (each task), compare-with-original (PARITY + smoke), unsupported documented (T8), fmt/clippy/test (T8), original untouched (T8 check).
- Known unavoidable gaps are declared in Global Constraints/Task 8 rather than hidden: Linux/macOS live capture backends, fullscreen overlay, exact QPainter pixel parity.

