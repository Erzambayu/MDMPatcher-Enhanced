//! Crypto module — RNCryptor v3 decryption + byte swap obfuscation

mod rncryptor;

pub use rncryptor::{calculate_password, decrypt_resource, swap_bytes};
