//! Single-instance locking via a PID lock file in the temp directory,
//! mirroring the original's `KDSingleApplication` daemon guard and the
//! GUI `QSharedMemory` mutex. The lock file contains the owner PID;
//! a stale file whose PID is no longer alive is reclaimed.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// RAII guard holding the lock file; removed on drop.
#[derive(Debug)]
pub struct InstanceGuard {
    path: PathBuf,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Acquire the named instance lock in the default temp location.
pub fn acquire_instance(name: &str) -> Result<InstanceGuard, String> {
    acquire_instance_in(&std::env::temp_dir().join("flameshot-rust"), name)
}

/// Acquire `name` lock under `dir` (testable location).
pub fn acquire_instance_in(dir: &Path, name: &str) -> Result<InstanceGuard, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.lock"));
    for _attempt in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let _ = writeln!(file, "{}", std::process::id());
                return Ok(InstanceGuard { path });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let pid = read_pid(&path);
                if let Some(pid) = pid {
                    if pid_alive(pid) {
                        return Err(format!(
                            "another flameshot instance is already running (pid {pid})"
                        ));
                    }
                }
                // Stale (or unreadable) lock: reclaim and retry once.
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => return Err(format!("cannot create lock {}: {e}", path.display())),
        }
    }
    Err(format!(
        "cannot acquire instance lock {} (still held)",
        path.display()
    ))
}

fn read_pid(path: &Path) -> Option<u32> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .read_to_string(&mut text)
        .ok()?;
    text.trim().parse::<u32>().ok()
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    if cfg!(windows) {
        // tasklist /FI "PID eq N" /NH prints a "No tasks" message when
        // the pid does not exist.
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .output();
        return match output {
            Ok(out) => {
                let text = String::from_utf8_lossy(&out.stdout);
                text.split_whitespace().any(|tok| tok == pid.to_string())
            }
            Err(_) => true, // cannot tell: assume alive (safe side)
        };
    }
    if cfg!(unix) {
        return std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_or(true, |s| s.success());
    }
    true
}
