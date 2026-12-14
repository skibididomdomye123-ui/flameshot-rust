# Flameshot Rust edition — v15.0.1

Patch release fixing the daemon window appearing as an empty black
window on Windows.

## Fix

- The daemon's hidden window could become visible as a blank black
  window: eframe's glow integration calls `set_visible(true)` after
  the first rendered frame, and the daemon's repaint polling made the
  hidden viewport render that frame. The daemon now re-asserts
  `Visible(false)` on every tray-mode logic cycle. Verified live:
  window stays hidden at idle, global hotkey (PrintScreen /
  Meta+Shift+X) opens the fullscreen editor, Esc hides it again.

Everything else is unchanged from v15.0.0 — see `docs/PARITY.md` for
the full feature/limitation matrix.

## Download

| Asset | Contents |
|---|---|
| `flameshot-15.0.1-windows-x64.zip` | `flameshot.exe` + `flameshot-cli.exe` — unzip anywhere and run |
| `flameshot-15.0.1-linux-x64.tar.gz` | binaries + desktop entry — unpack and put on `PATH` |
| `flameshot-15.0.1-macos-arm64.zip` | `Flameshot.app` bundle (Apple silicon) |

GPL-3.0-or-later, matching the original project.
