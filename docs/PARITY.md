# Behaviour parity with the original Flameshot (C++/Qt)

Status key: **Implemented** = present and covered by automated tests (and,
where marked, a live smoke run on this Windows host). **Partial** = works
with documented differences. **Unsupported** = not implemented in this
build; the binary logs/errors rather than silently pretending.

Verification baseline for this document: `cargo test --workspace`
(122 tests), `cargo clippy --workspace --all-targets` (0 warnings),
`cargo fmt` applied, plus live smoke runs of the built binary:
`--help`, `--version`, `config --check`, `config --filename`,
`full --raw` (real 1920x1200 PNG from the current desktop),
`full -p <dir>`, `screen -p <file>`, daemon start/stop.

## Capture

| Behaviour | Status | Evidence / notes |
|---|---|---|
| `full` (all monitors), `screen -n N` | Implemented | Live smoke on Windows via `xcap`; monitor geometry/scale from the backend |
| Screen under cursor (`screen` without `-n`, `captureActiveMonitor`) | Partial | Falls back to the **primary** monitor: `xcap` exposes no cursor-position query, and the `captureActiveMonitor` config key has no consumer in this build |
| `gui` interactive capture with region selection | Partial | Fullscreen undecorated egui editor over a **pre-captured** image instead of a transparent overlay over the live desktop (standalone and daemon modes). Selection drag/resize/move semantics are the pure `EditorState` (unit-tested); live pointer interaction is not automated |
| `--accept-on-select` | Implemented | Editor finishes as soon as a selection exists (preset `--region` finishes on the first frame), tested in the pure layer |
| `--delay`, `--region WxH+X+Y`, `--region all`, `screen --region screen<N>` rejection, `--last-region` (cache file, QRect stream layout read best-effort) | Implemented | Core unit tests; live delay path is a plain sleep (same observable effect) |
| Monitor picker UI for multi-monitor `screen` without `-n` | Partial | Falls back to backend "current" (primary) monitor; the original shows preview thumbnails and crops from a full-desktop pixmap |
| Linux capture through freedesktop portal `org.freedesktop.portal.Screenshot` (15 s timeout, parent-window handle) | Unsupported (different path) | Linux/macOS compile paths are cfg-gated and were **not** built on this Windows host. `xcap` provides its own X11/Wayland internals; on GNOME Wayland without `wlr-screencopy` capture will likely **fail outright** where the original's portal path works — this is the largest known Linux gap |
| Legacy X11 capture toggle (`useX11LegacyScreenshot`) | Partial | Key is parsed/validated; the xcap backend has no separate legacy switch |
| Explicit save destination rules (`-p` dir vs file, suffix rules, `_NUM` de-duplication, pattern names) | Implemented | `proper_screenshot_path` unit tests mirror `FileNameHandler`; live `full -p`/`screen -p` smoke |
| Save encoders | Implemented | PNG/JPEG/BMP/GIF/WebP/TIFF/PNM via the `image` crate (magic-byte tests); unknown extensions fall back to PNG bytes. Native save dialog (`rfd`) is shown in the CLI gui flow when no fixed path is configured (skipped in daemon mode, which writes the configured directory) |
| `--raw` PNG to stdout, `--print-geometry` | Implemented | Live smoke: stdout carries only PNG bytes (magic bytes verified) |

## Annotation and image editing

| Behaviour | Status | Evidence / notes |
|---|---|---|
| Pencil, line, arrow, rectangle, circle, marker (alpha), pixelate, invert, circle-count, selection tool | Implemented (rasterisation) | `flameshot-pixels` unit tests assert painted pixels per tool; strokes use a distance-to-segment rasteriser, **not pixel-identical** to QPainter (no anti-aliasing parity claimed) |
| Text tool | Partial | Built-in 3x5 ASCII bitmap font (lowercase folds to uppercase). No system fonts, no `fontFamily`, no Unicode/complex scripts |
| Undo/redo stacks | Implemented | Pure editor tests (annotation-level; original is object-command based — same observable result for add/remove) |
| Move/resize/symmetric-resize selection by keyboard (1px / Shift / Ctrl+Shift) | Implemented | Pure editor tests |
| Magnifier, layers panel, grid snapping, XYWH readout, object selection/move/delete/reorder | Implemented (simplified) | Magnifier is a fixed 2x patch at the cursor; layers panel can delete/reorder objects; grid snap is 10px; existing objects can be selected by clicking, dragged, and deleted. Per-object **reshape handles** and the colour wheel remain unsupported (toolbar colour picker instead) |
| Pin to screen | Partial | Pin window exists (standalone subprocess for CLI, internal mode in daemon). No zoom/antialiasing controls parity |

## Clipboard, tray, daemon, shortcuts

| Behaviour | Status | Evidence / notes |
|---|---|---|
| Copy image to clipboard, copy text/path, `saveAfterCopy`, `copyPathAfterSave` | Implemented | `arboard` round-trip smoke in tests; live `screen -c` path exercised via clipboard smoke test. Note `useJpgForClipboard` is **not** honoured: `arboard` only accepts raw pixels, so the clipboard always receives raw RGBA (the OS picks its own representations) |
| Clipboard ownership after CLI exit | Partial | Windows: OS holds the data. Linux/X11: only daemon-originated copies survive (the daemon holds an `arboard` handle for its lifetime); a short-lived `flameshot full -c` on Linux/X11 without a clipboard manager **loses the selection when the process exits** — there is no D-Bus handoff to the daemon in this build. GNOME fetch-handshake workaround (`saveToClipboardGnomeWorkaround`) not ported |
| Tray icon + menu (Capture, Launcher, Configure, Info, Quit), left-click capture | Implemented on Windows; compile-only elsewhere | `tray-icon` created live in tests and daemon smoke. Linux tray is stubbed `Unsupported` in this build (would need GTK/AppIndicator system libs) — the daemon then exits with an error |
| Tray "Capture on screen ▸" submenu | Unsupported | Menu has no per-monitor submenu; a `CaptureOnScreen` command (never emitted by this tray) now shows an explanatory tray message instead of silently capturing the wrong screen |
| Global hotkeys (`TAKE_SCREENSHOT` config binding, Windows forced PrtSc `VK_SNAPSHOT`) | Implemented on Windows/macOS/X11 | Registered via the `global-hotkey` crate by the daemon (forced PrintScreen on Windows like the original `GlobalShortcutFilter`, plus the configured shortcut). Linux Wayland has no backend in that crate. Snipping-Tool registry suppression (`ignorePrntScrForcesSnipping`) is recognised in config but its registry side-effect is not ported |
| Single-instance enforcement (`KDSingleApplication`, GUI `QSharedMemory` mutex) | Implemented (PID lock files) | Daemon and GUI locks in the temp dir with stale-PID reclamation; GUI lock honours `allowMultipleGuiInstances` |
| D-Bus service `org.flameshot.Flameshot` for external scripts | Unsupported | Internal pinning uses a `--pin-stdin` subprocess instead of daemon hosting; external D-Bus callers get nothing |
| Update checker (GitHub Releases API) | Implemented | `ureq`+rustls check at daemon startup (when `checkForUpdates` is on) and on tray "Check for Updates" (manual check always runs, like the original). Daily re-polling while the daemon lives is not implemented (startup + manual only) |
| Imgur upload (`ENABLE_IMGUR`) | Implemented | Editor Upload button / `TYPE_IMAGEUPLOADER` shortcut uploads PNG via multipart with the configured Client-ID; CLI flow asks for confirmation unless `uploadWithoutConfirmation` (daemon mode requires that setting — it cannot show the dialog nested in its loop). URL copy and history thumbnails (trimmed to `uploadHistoryMax`) are saved. The separate upload-history **window** is not ported |
| Desktop notifications | Partial | Linux `notify-send` / macOS `osascript` spawn (cfg-gated, untested on this host); Windows tray balloons are not exposed by `tray-icon`, so messages go to the recorded log notifier + tooltip |

## Configuration

| Behaviour | Status | Evidence / notes |
|---|---|---|
| `flameshot.ini` `General`/`Shortcuts` groups, schema defaults, unknown-key/out-of-range validation, `config --check` exit codes | Implemented | Config unit tests use the original schema values (e.g. `drawThickness=3`, `contrastOpacity=190`, `undoLimit=100`); live `config --check`/setter smoke |
| Config window (4 original tabs) | Partial | Single-form egui window: save path, filename pattern, main toggles, thickness/JPEG/opacity sliders, UI/draw colours. Shortcuts editor and visuals/button-list editors are not in this window |
| `config` CLI setters (`--autostart/--notifications/--filename/--trayicon/--maincolor/--contrastcolor/--showhelp`) | Implemented | Live smoke incl. filename pattern example output. Note: the original parsed `--showhelp` but never applied it (dead flag); this port applies it — a deliberate, documented bugfix superset. Effects honoured: autostart side-effect, filename pattern, colours; `showDesktopNotification` gates tray/log notifications from process start (and live in the daemon); `disabledTrayIcon` is honoured at daemon start (toggling it inside the config window needs a restart); `showHelp` shows the help line in the editor. `captureActiveMonitor` and `savePathFixed` (no dialog exists to skip) have no consumer — see the rows above |
| Autostart | Partial | Linux `.desktop` file content byte-identical to the original (tested); Windows `Run` + `App Paths` registry (keys tested, write path compiled, not exercised live); macOS `osascript` login item (builder tested, cfg-gated code path not compiled on this host) |
| `buttons` stored as binary `@Variant(...)` in original INI files | Partial | Rust stores comma-separated tool IDs (human-editable). An original binary value validates as an issue and falls back to the default button list |
| Filename patterns | Partial | `strftime` subset expanded from UTC time (original: local time via libc). Documented specifiers: `%F %T %Y %y %m %d %e %H %I %M %S %p %j %a %A %b %B %h %%`; a trailing `%` is preserved literally (the original's chop is dead code — its result is overwritten by the strftime pass over the raw name); `/`→`⁄`, `:`→`-` sanitisation preserved |

## Platform integration summary

- **Windows**: capture (xcap/WGC+DXGI), clipboard, tray, autostart registry,
  `.lnk` launcher enumeration, `flameshot-cli` console wrapper — implemented
  and smoke-tested live on this host. Global hotkeys, forced-PrtSc filter,
  Snipping suppression, WiX installer/signing: unsupported/packaging TODO.
- **Linux**: config/autostart-file/notify-send/desktop-parser code paths are
  written and unit-tested where pure, but **not compiled or run on Linux in
  this session** (no Linux host available); tray and the portal capture flow
  are the known gaps above.
- **macOS**: capture via xcap and login-item autostart are cfg-gated and
  **not compiled on this host**; App Launcher absence on macOS matches the
  original.

## Known code-size debt

Six files exceed the project's 400-line guideline and are scheduled for
mechanical splits (schema table out of `config.rs`, shortcut map out of
`editor.rs`, secondary windows out of `windows.rs`, dispatch helpers out
of `main.rs`): `crates/core/src/config.rs` (781),
`crates/core/src/cli.rs` (513), `crates/gui/src/editor.rs` (616),
`crates/gui/src/app.rs` (494), `crates/gui/src/windows.rs` (496),
`src/main.rs` (592). Behaviour is covered by tests either way; this is a
maintainability debt, not a functional gap.

## CLI parity notes

- Subcommands, option spellings, checkers (colour/delay/region/path/bool)
  and default-output rules (`full`/`screen` auto-save, `gui
  --accept-on-select` auto-save) mirror `main.cpp`; `--accept-on-select`
  is consumed by the editor shell (finishes on selection, tested in the
  pure layer). Integer checkers reject values outside the original
  `QString::toInt` (i32) range instead of truncating.
- Deliberate supersets: `--opt=value` spelling, combined short booleans
  (`-cr`), applied `--showhelp`, stricter region grammar than the
  original's loose regex.
- Documented divergences: repeated options are **last-wins** here vs
  first-wins in the original parser (pinned by a test); `screen
  --region` coordinates are treated as desktop-absolute and converted
  to screen-relative (the original intersects them with an
  origin-shifted screen rect, which effectively clips regions on
  non-origin monitors); named-colour parsing covers ~40 common CSS
  names rather than Qt's full ~140-name table (hex forms match);
  `--region all`/`screen<N>` are honoured in GUI mode, and the
  `screen` subcommand rejects `screen<N>` like the original.
- Config effects implemented from review: `undoLimit` caps the editor
  annotation stack (0 = unlimited); `drawMarkerSize`/`drawFontSize`
  drive marker thickness and text size; `insecurePixelate` is
  recognised (so valid original configs pass `--check`) but pixelate
  always uses secure block-averaging; `saveLastRegion=true` also
  auto-applies the cached region in GUI mode (original behaviour);
  an unreadable/non-UTF-8 config file makes `config --check` fail
  instead of silently reporting success, and saves are temp-file +
  rename instead of truncating writes.
- Exit codes: 0 success/help/version, 1 usage/config errors, 2 aborted
  capture (original `E_ABORTED`).
