//! Plist patching — decrypt templates, replace placeholders with device info,
//! extract backup archive, orchestrate the full patch workflow.
//!
//! Ported from plist_patcher.py + crypto_utils.py placeholder logic.

use crate::crypto;
use crate::device::DeviceInfo;
use anyhow::{Context, Result};
use log::info;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use thiserror::Error;
use zip::ZipArchive;

// --------------------------------------------------------------------------
// embedded resources (compiled into binary)
// --------------------------------------------------------------------------

const RES_EXTENSION1: &[u8] = include_bytes!("../../resources/extension1.pdf");
const RES_EXTENSION2: &[u8] = include_bytes!("../../resources/extension2.pdf");
const RES_BACKUP_ARCHIVE: &[u8] = include_bytes!("../../resources/libiMobileeDevice.dylib");

const BACKUP_SUBDIR: &str = "MDMB";

// --------------------------------------------------------------------------
// placeholder strings (from Swift hex arrays)
// --------------------------------------------------------------------------

const PH_BUILD_VERSION: &str = "18C66";
const PH_PRODUCT_TYPE: &str = "iPhone12,8";
const PH_SERIAL: &str = "F17F4MLSPLK2";
const PH_UDID: &str = "00008030-001854E42E06402E";
const PH_IMEI: &str = "357145413514797";
const PH_IMEI_BLOCK: &str = "\t<key>IMEI</key>\n\t<string>357145413514797</string>\n";

// --------------------------------------------------------------------------
// errors
// --------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("resource decryption failed: {0}")]
    DecryptFailed(String),

    #[error("backup archive extraction failed: {0}")]
    ExtractFailed(String),

    #[error("MDMB directory not found in extracted archive")]
    MdmbNotFound,

    #[error("device info incomplete: missing {0}")]
    DeviceIncomplete(String),

    #[error("restore failed: {0}")]
    RestoreFailed(String),
}

// --------------------------------------------------------------------------
// plist patching
// --------------------------------------------------------------------------

/// Patch Info.plist — replace template placeholders with actual device info.
fn patch_info_plist(
    template: &str,
    build_version: &str,
    imei: &str,
    product_type: &str,
    serial: &str,
    udid: &str,
) -> String {
    let mut result = template.to_string();

    // BuildVersion
    result = result.replace(PH_BUILD_VERSION, build_version);

    // IMEI — remove block if empty (WiFi-only devices)
    if imei.is_empty() {
        result = result.replace(PH_IMEI_BLOCK, "");
    } else {
        result = result.replace(PH_IMEI, imei);
    }

    // ProductType
    result = result.replace(PH_PRODUCT_TYPE, product_type);

    // SerialNumber
    result = result.replace(PH_SERIAL, serial);

    // UDID (appears twice: TargetIdentifier + UniqueDeviceID)
    result = result.replace(PH_UDID, udid);

    result
}

/// Patch Manifest.plist — replace template placeholders with actual device info.
fn patch_manifest_plist(
    template: &str,
    build_version: &str,
    product_type: &str,
    serial: &str,
    udid: &str,
) -> String {
    let mut result = template.to_string();

    result = result.replace(PH_BUILD_VERSION, build_version);
    result = result.replace(PH_PRODUCT_TYPE, product_type);
    result = result.replace(PH_SERIAL, serial);
    result = result.replace(PH_UDID, udid);

    result
}

// --------------------------------------------------------------------------
// backup archive extraction
// --------------------------------------------------------------------------

/// Decrypt and extract the backup archive to a temp directory.
fn extract_backup_archive(output_dir: &Path) -> Result<PathBuf> {
    info!("decrypting backup archive...");

    let decrypted = crypto::decrypt_resource(RES_BACKUP_ARCHIVE)
        .map_err(|e| PatchError::DecryptFailed(e.to_string()))?;

    info!("extracting backup archive ({} bytes)...", decrypted.len());

    let cursor = Cursor::new(&decrypted);
    let mut archive = ZipArchive::new(cursor)
        .map_err(|e| PatchError::ExtractFailed(e.to_string()))?;

    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let name = file.name().to_string();

        // skip macOS resource fork junk
        if name.starts_with("__MACOSX/") || name.starts_with("._") {
            continue;
        }

        let out_path = output_dir.join(&name);

        if file.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out_file = fs::File::create(&out_path)?;
            std::io::copy(&mut file, &mut out_file)?;
        }
    }

    let mdmb_path = output_dir.join(BACKUP_SUBDIR);
    if !mdmb_path.is_dir() {
        return Err(PatchError::MdmbNotFound.into());
    }

    info!("backup extracted to: {:?}", mdmb_path);
    Ok(mdmb_path)
}

/// Decrypt a plist resource, patch it with device info, write to output path.
fn decrypt_and_patch_plist(
    resource: &[u8],
    device: &DeviceInfo,
    output_path: &Path,
    is_info_plist: bool,
) -> Result<()> {
    info!("patching plist -> {:?}", output_path);

    let decrypted = crypto::decrypt_resource(resource)
        .map_err(|e| PatchError::DecryptFailed(e.to_string()))?;

    let template = String::from_utf8(decrypted)
        .context("plist template is not valid UTF-8")?;

    let patched = if is_info_plist {
        patch_info_plist(
            &template,
            &device.build_version,
            &device.imei,
            &device.product_type,
            &device.serial_number,
            &device.udid,
        )
    } else {
        patch_manifest_plist(
            &template,
            &device.build_version,
            &device.product_type,
            &device.serial_number,
            &device.udid,
        )
    };

    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(output_path, patched)?;

    Ok(())
}

// --------------------------------------------------------------------------
// BackupPatcher — orchestrator
// --------------------------------------------------------------------------

/// Orchestrates the full MDM patching workflow:
/// 1. Decrypt + extract backup archive
/// 2. Decrypt + patch Info.plist with device info
/// 3. Decrypt + patch Manifest.plist with device info
/// 4. Prepare directory for restore (rename MDMB -> UDID)
pub struct BackupPatcher {
    device: DeviceInfo,
    temp_dir: Option<TempDir>,
    mdmb_path: Option<PathBuf>,
}

impl BackupPatcher {
    pub fn new(device: DeviceInfo) -> Result<Self> {
        // validate device info
        if device.udid.is_empty() {
            return Err(PatchError::DeviceIncomplete("UDID".into()).into());
        }
        if device.serial_number.is_empty() {
            return Err(PatchError::DeviceIncomplete("SerialNumber".into()).into());
        }
        if device.product_type.is_empty() {
            return Err(PatchError::DeviceIncomplete("ProductType".into()).into());
        }
        if device.build_version.is_empty() {
            return Err(PatchError::DeviceIncomplete("BuildVersion".into()).into());
        }

        Ok(Self {
            device,
            temp_dir: None,
            mdmb_path: None,
        })
    }

    /// Step 1-3: decrypt resources, create patched backup.
    /// Returns path to the prepared backup directory.
    pub fn prepare(&mut self, progress: &dyn Fn(&str)) -> Result<PathBuf> {
        progress("Creating temporary directory...");
        let temp_dir = TempDir::new().context("failed to create temp dir")?;
        let temp_path = temp_dir.path().to_path_buf();

        // step 1: decrypt + extract backup archive
        progress("Decrypting backup archive...");
        let mdmb_path = extract_backup_archive(&temp_path)?;

        // step 2: decrypt + patch Info.plist
        progress("Patching Info.plist...");
        let info_output = mdmb_path.join("Info.plist");
        decrypt_and_patch_plist(RES_EXTENSION1, &self.device, &info_output, true)?;

        // step 3: decrypt + patch Manifest.plist
        progress("Patching Manifest.plist...");
        let manifest_output = mdmb_path.join("Manifest.plist");
        decrypt_and_patch_plist(RES_EXTENSION2, &self.device, &manifest_output, false)?;

        // step 4: rename MDMB -> UDID for idevicebackup2
        progress("Preparing backup directory...");
        let udid_path = temp_path.join(&self.device.udid);
        fs::rename(&mdmb_path, &udid_path)
            .context("failed to rename MDMB -> UDID directory")?;

        info!("preparation complete: {:?}", udid_path);
        self.mdmb_path = Some(udid_path.clone());
        self.temp_dir = Some(temp_dir);

        Ok(temp_path)
    }

    /// Get the temp directory path (for restore command).
    pub fn temp_path(&self) -> Option<&Path> {
        self.temp_dir.as_ref().map(|d| d.path())
    }

    /// Get device UDID.
    pub fn udid(&self) -> &str {
        &self.device.udid
    }
}
