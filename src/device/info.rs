//! Device info retrieval via libimobiledevice CLI tools.
//!
//! Strategy:
//! 1. Check for bundled binaries (extracted from embedded resources)
//! 2. Check system PATH
//! 3. Check common install locations

use anyhow::{Context, Result};
use log::{debug, info, warn};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

// --------------------------------------------------------------------------
// DeviceInfo
// --------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub struct DeviceInfo {
    pub udid: String,
    pub serial_number: String,
    pub product_type: String,     // e.g. "iPhone12,8"
    pub build_version: String,    // e.g. "18C66"
    pub product_version: String,  // e.g. "15.0"
    pub imei: String,
    pub activation_state: String,
    pub device_name: String,
    pub hardware_model: String,
}

impl DeviceInfo {
    pub fn is_valid(&self) -> bool {
        !self.udid.is_empty() && !self.serial_number.is_empty()
    }

    pub fn firmware_display(&self) -> String {
        format!("{} ({})", self.product_version, self.build_version)
    }

    pub fn display_name(&self) -> String {
        if !self.device_name.is_empty() {
            self.device_name.clone()
        } else {
            self.product_type.clone()
        }
    }
}

// --------------------------------------------------------------------------
// binary discovery
// --------------------------------------------------------------------------

/// Find a CLI tool binary, checking bundled location first, then PATH.
fn find_binary(name: &str) -> Option<PathBuf> {
    // 1. check next to our executable
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let candidate = exe_dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }

            // check bin/ subdirectory
            let candidate = exe_dir.join("bin").join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // 2. check PATH
    let path_ext = if cfg!(windows) {
        vec![".exe", ".cmd", ".bat", ""]
    } else {
        vec![""]
    };

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for ext in &path_ext {
                let candidate = dir.join(format!("{}{}", name, ext));
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    // 3. common locations (Linux)
    #[cfg(not(windows))]
    {
        for base in &["/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
            let candidate = Path::new(base).join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

/// Check if ideviceinfo is available.
pub fn is_ideviceinfo_available() -> bool {
    find_binary("ideviceinfo").is_some()
}

// --------------------------------------------------------------------------
// device list
// --------------------------------------------------------------------------

/// Get list of connected device UDIDs via idevice_id -l
pub fn list_device_udids() -> Vec<String> {
    let names = ["idevice_id", "ideviceid"];

    for name in &names {
        if let Some(binary) = find_binary(name) {
            match Command::new(&binary).arg("-l").output() {
                Ok(output) if output.status.success() => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    return stdout
                        .lines()
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                }
                Ok(output) => {
                    debug!(
                        "{} failed: {}",
                        name,
                        String::from_utf8_lossy(&output.stderr)
                    );
                }
                Err(e) => {
                    debug!("{} error: {}", name, e);
                }
            }
        }
    }

    Vec::new()
}

// --------------------------------------------------------------------------
// device info retrieval
// --------------------------------------------------------------------------

/// Parse key-value output from ideviceinfo (non-XML mode).
fn parse_ideviceinfo_kv(output: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in output.lines() {
        if let Some((key, value)) = line.split_once(':') {
            map.insert(key.trim().to_string(), value.trim().to_string());
        }
    }
    map
}

/// Get device info from connected iOS device.
pub fn get_device_info() -> Result<Option<DeviceInfo>> {
    let binary = match find_binary("ideviceinfo") {
        Some(b) => b,
        None => {
            warn!("ideviceinfo not found");
            return Ok(None);
        }
    };

    // try simple key-value output first (more portable)
    let output = Command::new(&binary)
        .arg("-s") // simple domain
        .output()
        .context("failed to execute ideviceinfo")?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        debug!("ideviceinfo -s failed: {}", stderr);

        // device might not be connected
        if stderr.contains("No device found")
            || stderr.contains("Could not connect")
            || stderr.contains("lockdownd")
        {
            return Ok(None);
        }
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let kv = parse_ideviceinfo_kv(&stdout);

    // also try without -s for additional fields
    let full_output = Command::new(&binary).output();
    let full_kv = if let Ok(full) = full_output {
        if full.status.success() {
            parse_ideviceinfo_kv(&String::from_utf8_lossy(&full.stdout))
        } else {
            HashMap::new()
        }
    } else {
        HashMap::new()
    };

    // merge: full_kv as base, kv overrides
    let mut merged = full_kv;
    merged.extend(kv);

    if merged.is_empty() {
        return Ok(None);
    }

    let info = DeviceInfo {
        udid: merged
            .get("UniqueDeviceID")
            .cloned()
            .unwrap_or_default(),
        serial_number: merged
            .get("SerialNumber")
            .cloned()
            .unwrap_or_default(),
        product_type: merged
            .get("ProductType")
            .cloned()
            .unwrap_or_default(),
        build_version: merged
            .get("BuildVersion")
            .cloned()
            .unwrap_or_default(),
        product_version: merged
            .get("ProductVersion")
            .cloned()
            .unwrap_or_default(),
        imei: merged
            .get("InternationalMobileEquipmentIdentity")
            .cloned()
            .unwrap_or_default(),
        activation_state: merged
            .get("ActivationState")
            .cloned()
            .unwrap_or_default(),
        device_name: merged
            .get("DeviceName")
            .cloned()
            .unwrap_or_default(),
        hardware_model: merged
            .get("HardwareModel")
            .cloned()
            .unwrap_or_default(),
    };

    if info.is_valid() {
        info!(
            "device detected: {} ({})",
            info.display_name(),
            info.udid
        );
        Ok(Some(info))
    } else {
        debug!("device info incomplete: {:?}", info);
        Ok(None)
    }
}
