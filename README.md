# Flameshot (Rust edition)

A safe-Rust reimplementation of [Flameshot](https://github.com/flameshot-org/flameshot)
(the C++/Qt screenshot tool in `../flameshot-original`, which is kept
untouched). It preserves the observable behaviour of the original —
capture modes, region selection, annotation tools, clipboard, keyboard
shortcuts, tray, configuration file and platform integrations — behind a
modular Cargo workspace. Anything that is only partial or unsupported is
listed honestly in [`docs/PARITY.md`](docs/PARITY.md); read that before
assuming feature parity.

## Download a prebuilt build

Prebuilt packages are attached to each
[GitHub release](https://github.com/skibididomdomye123-ui/flameshot-rust/releases):

- `flameshot-<version>-windows-x64.zip` — unzip anywhere; run
  `flameshot.exe` (daemon/tray) or `flameshot-cli.exe` from a terminal.
  On Windows the config is portable: `flameshot.ini` next to the exe.
- `flameshot-<version>-linux-x64.tar.gz` — unpack, put the directory
  (or its binaries) on your `PATH`; `flameshot.desktop` is the sample
  desktop entry.
- `flameshot-<version>-macos-arm64.zip` — `Flameshot.app`; move it to
  `/Applications` (unsigned build: right-click → Open on first launch).

## Build and run

Requires a stable Rust toolchain (developed against rustc 1.100; the
workspace declares `rust-version = "1.74"` but pinned dependencies may
require newer). On Linux the `xcap`/`winit` backends additionally need
the usual X11/Wayland and GL development libraries of your distribution
(e.g. `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev` on Debian) —
the Linux build was not exercised in the session that produced this
port (Windows host), so expect to install distro prerequisites there.

```bash
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
cargo fmt --all --check

# run the tool (after building)
./target/debug/flameshot --help
./target/debug/flameshot gui
./target/debug/flameshot full -p ~/Pictures/Screenshots
./target/debug/flameshot screen -n 0 -c
./target/debug/flameshot config        # settings window
./target/debug/flameshot config --check
./target/debug/flameshot               # daemon + tray
```

On Windows `flameshot-cli.exe` is a console wrapper around the
GUI-subsystem `flameshot.exe` (same role as the original
`windows-cli.cpp`), so `--help` and errors print to the terminal.

Configuration lives in `flameshot.ini` (portable next to the executable on
Windows builds; `~/.config/flameshot/flameshot.ini` on Linux;
`~/Library/Application Support/flameshot/flameshot.ini` on macOS), with the
same `General`/`Shortcuts` groups and defaults as the original.
`flameshot config --check` validates it.

## Workspace layout

| Crate | Contents |
|---|---|
| `flameshot-core` | Regions, capture requests, tool IDs, INI config + schema/defaults, filename patterns, CLI parser, history naming, logger routing. No dependencies. |
| `flameshot-pixels` | RGBA buffer and annotation rasterisation (pencil, line, arrow, rectangle, circle, marker, pixelate, invert, circle-count, ASCII text). Depends only on `image`. |
| `flameshot-capture` | `ScreenCapture` trait, deterministic mock backend, multi-monitor crop geometry, `xcap`-backed engine. |
| `flameshot-platform` | Clipboard (`arboard`), tray (`tray-icon`), autostart (`.desktop` file / Windows registry / macOS `osascript`), notifications. |
| `flameshot-gui` | Pure editor state machine (`EditorState`, keyboard map) plus egui shell, pin/config/launcher/info windows and the hidden-loop daemon app. |
| `flameshot` (bin) | CLI dispatch, export pipeline, daemon wiring, `flameshot-cli` wrapper. |

Every crate written for this port carries `#![forbid(unsafe_code)]`;
unsafe code exists only inside third-party platform backends (`xcap`,
`arboard`, `tray-icon`, `winreg`, egui/winit).

## Licence

GPL-3.0-or-later, matching the original project's main licence. This is a
clean-room behavioural port: semantics were reproduced from the original
sources in `../flameshot-original` and from its documentation.
