//! Console wrapper for the GUI-subsystem `flameshot` binary, mirroring
//! `windows-cli.cpp`: `flameshot.exe` is built without a console on
//! Windows, so its `--help`/error output would be lost when run from a
//! terminal. This wrapper spawns the sibling `flameshot` executable with
//! inherited stdio (safe `std::process` API instead of the original's
//! `CreateProcessW` pipe relay), waits when arguments are present, and
//! forwards the exit code. With no arguments it spawns the daemon and
//! returns immediately, like the original.

#![forbid(unsafe_code)]

use std::process::Command;

fn main() {
    let args: Vec<String> = match flameshot_core::os_args_to_strings(std::env::args_os().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("flameshot-cli: error: {}", e.message);
            std::process::exit(1);
        }
    };
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("flameshot-cli: cannot locate own executable: {e}");
            std::process::exit(1);
        }
    };
    let dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    // The GUI binary is named `flameshot` (flameshot.exe on Windows).
    let gui_name = if cfg!(windows) {
        "flameshot.exe"
    } else {
        "flameshot"
    };
    let target = dir.join(gui_name);

    let mut cmd = Command::new(&target);
    cmd.args(&args);

    if args.is_empty() {
        println!("Starting flameshot in daemon mode");
        match cmd.spawn() {
            Ok(_) => std::process::exit(0),
            Err(e) => {
                eprintln!("flameshot-cli: cannot start {}: {e}", target.display());
                std::process::exit(1);
            }
        }
    }

    match cmd.status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("flameshot-cli: cannot start {}: {e}", target.display());
            std::process::exit(1);
        }
    }
}
