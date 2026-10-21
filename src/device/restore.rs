//! Backup restore — push patched backup to iOS device via idevicebackup2.

use anyhow::{Context, Result};
use log::{debug, error, info};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// --------------------------------------------------------------------------
// binary discovery (same pattern as info.rs)
// --------------------------------------------------------------------------

fn find_binary(name: &str) -> Option<PathBuf> {
    // next to executable
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            for sub in &["", "bin"] {
                let dir = if sub.is_empty() {
                    exe_dir.to_path_buf()
                } else {
                    exe_dir.join(sub)
                };

                let candidate = dir.join(if cfg!(windows) {
                    format!("{}.exe", name)
                } else {
                    name.to_string()
                });

                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    // PATH
    let ext = if cfg!(windows) { ".exe" } else { "" };
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(format!("{}{}", name, ext));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // Linux common
    #[cfg(not(windows))]
    for base in &["/usr/bin", "/usr/local/bin"] {
        let candidate = Path::new(base).join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

/// Check if idevicebackup2 is available.
pub fn is_restore_available() -> bool {
    find_binary("idevicebackup2").is_some()
}

// --------------------------------------------------------------------------
// restore execution
// --------------------------------------------------------------------------

/// Execute backup restore to iOS device.
///
/// `backup_dir` must contain `<udid>/Info.plist` and `<udid>/Manifest.plist`.
pub fn execute_restore(
    backup_dir: &Path,
    device_udid: &str,
    progress: &dyn Fn(&str),
) -> Result<()> {
    let binary = find_binary("idevicebackup2")
        .context(
            "idevicebackup2 not found.\n\n\
             Install one of:\n  \
             Windows: Install iTunes (provides Apple Mobile Device Support)\n  \
             Linux: sudo apt install libimobiledevice-utils\n\n\
             Or place idevicebackup2 next to this executable.",
        )?;

    info!("using idevicebackup2: {:?}", binary);

    let mut cmd = Command::new(&binary);
    cmd.args([
        "restore",
        "--system",   // restore system files
        "--settings", // restore settings (MDM config lives here)
    ]);

    // add UDID
    cmd.args(["--udid", device_udid]);

    // backup directory (parent dir containing <udid>/ subfolder)
    cmd.arg(backup_dir.as_os_str());

    // pipe stdout for progress
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());

    progress("Starting backup restore...");
    info!("running: {:?}", cmd);

    let mut child = cmd.spawn().context("failed to start idevicebackup2")?;

    // read stdout line by line for progress
    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            if let Ok(line) = line {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    debug!("idevicebackup2: {}", trimmed);
                    progress(trimmed);
                }
            }
        }
    }

    let status = child.wait().context("idevicebackup2 process failed")?;

    if status.success() {
        info!("restore completed successfully");
        progress("MDM patched successfully! Device will reboot.");
        Ok(())
    } else {
        // try to read stderr for error details
        let mut stderr_msg = format!("Restore failed with exit code {:?}", status.code());

        if let Some(mut stderr) = child.stderr.take() {
            let mut buf = String::new();
            let _ = std::io::Read::read_to_string(&mut stderr, &mut buf);
            if !buf.is_empty() {
                stderr_msg.push_str(&format!("\n{}", buf.trim()));
            }
        }

        error!("{}", stderr_msg);
        Err(anyhow::anyhow!("{}", stderr_msg))
    }
}
