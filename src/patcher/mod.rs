//! Patcher module — plist patching + backup orchestration

mod plist;

pub use plist::{BackupPatcher, PatchError};
