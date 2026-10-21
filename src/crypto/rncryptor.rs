//! RNCryptor v3 decryption — ported from crypto_utils.py / ViewController.swift
//!
//! Format RNCryptor v3:
//!   byte 0      : version (3)
//!   byte 1      : options
//!   bytes 2-9   : encryptionSalt (8)
//!   bytes 10-17 : hmacSalt (8)
//!   bytes 18-33 : IV (16)
//!   bytes 34+   : ciphertext | HMAC-SHA256 (32 bytes trailing)

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use anyhow::{bail, ensure, Context, Result};
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use sha1::Sha1;
use sha2::Sha256;

type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;

// --------------------------------------------------------------------------
// constants
// --------------------------------------------------------------------------

const HEADER_SIZE: usize = 34; // 1 + 1 + 8 + 8 + 16
const HMAC_SIZE: usize = 32;
const PBKDF2_ITERATIONS: u32 = 10_000;
const AES_KEY_LEN: usize = 32;
const SALT_LEN: usize = 8;
const IV_LEN: usize = 16;

/// 6 byte-swap pairs (from original Swift deobfuscation)
const SWAP_PAIRS: [(usize, usize); 6] = [
    (3, 5),
    (8, 17),
    (128, 345),
    (15, 65),
    (33, 133),
    (16, 64),
];

// --------------------------------------------------------------------------
// password derivation — identical to Swift/Python
// --------------------------------------------------------------------------

pub fn calculate_password() -> String {
    let i: f64 = 4.0 * 2.0 * 4.0 * 6.0; // 192.0
    let i = i * 7.0 / 5.0 + 23.0; // 291.8
    let i = i - 546.0 * 5_464_564.0 * 64_635_645.0 * 4_536_454.0 * 462.0;

    let template = format!(
        "qepkwotkgpeqgpeokqgokgqoe{}fdlgkdlgfklsdöfdgsj{}gfdads23ji4jgi3vqewö",
        i, i
    );
    template.replace('q', "r")
}

// --------------------------------------------------------------------------
// byte swapping
// --------------------------------------------------------------------------

pub fn swap_bytes(data: &mut [u8]) -> Result<()> {
    let max_idx = SWAP_PAIRS.iter().map(|&(a, b)| a.max(b)).max().unwrap();
    ensure!(
        data.len() > max_idx,
        "data too short for swap: {} <= {}",
        data.len(),
        max_idx
    );

    for &(a, b) in &SWAP_PAIRS {
        data.swap(a, b);
    }
    Ok(())
}

// --------------------------------------------------------------------------
// RNCryptor v3 decrypt
// --------------------------------------------------------------------------

fn rncryptor_decrypt(data: &[u8], password: &str) -> Result<Vec<u8>> {
    ensure!(
        data.len() >= HEADER_SIZE + HMAC_SIZE + 16,
        "data too short for RNCryptor v3: {} bytes",
        data.len()
    );

    // parse header
    let version = data[0];
    ensure!(version == 3, "unsupported RNCryptor version: {}", version);

    let enc_salt = &data[2..2 + SALT_LEN];
    let hmac_salt = &data[10..10 + SALT_LEN];
    let iv = &data[18..18 + IV_LEN];

    // split ciphertext and hmac
    let ciphertext = &data[HEADER_SIZE..data.len() - HMAC_SIZE];
    let expected_hmac = &data[data.len() - HMAC_SIZE..];

    let pw_bytes = password.as_bytes();

    // derive keys via PBKDF2-HMAC-SHA1
    let mut encryption_key = [0u8; AES_KEY_LEN];
    pbkdf2_hmac::<Sha1>(pw_bytes, enc_salt, PBKDF2_ITERATIONS, &mut encryption_key);

    let mut hmac_key = [0u8; AES_KEY_LEN];
    pbkdf2_hmac::<Sha1>(pw_bytes, hmac_salt, PBKDF2_ITERATIONS, &mut hmac_key);

    // verify HMAC (over header + ciphertext)
    let hmac_data = &data[..HEADER_SIZE + ciphertext.len()];
    let mut mac = Hmac::<Sha256>::new_from_slice(&hmac_key)
        .context("HMAC key init failed")?;
    mac.update(hmac_data);
    mac.verify_slice(expected_hmac)
        .map_err(|_| anyhow::anyhow!("HMAC verification failed — wrong password or corrupted data"))?;

    // decrypt AES-256-CBC with PKCS7 unpadding
    let mut buf = ciphertext.to_vec();
    let decryptor = Aes256CbcDec::new_from_slices(&encryption_key, iv)
        .context("AES init failed")?;

    let plaintext = decryptor
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|e| anyhow::anyhow!("AES decrypt failed: {}", e))?;

    Ok(plaintext.to_vec())
}

// --------------------------------------------------------------------------
// full decrypt pipeline
// --------------------------------------------------------------------------

/// Full decrypt pipeline for resource files:
/// 1. byte swap (pre-decrypt)
/// 2. RNCryptor decrypt
/// 3. byte swap (post-decrypt)
pub fn decrypt_resource(data: &[u8]) -> Result<Vec<u8>> {
    let password = calculate_password();

    // pre-decrypt swap
    let mut swapped = data.to_vec();
    swap_bytes(&mut swapped)?;

    // RNCryptor decrypt
    let mut decrypted = rncryptor_decrypt(&swapped, &password)?;

    // post-decrypt swap
    swap_bytes(&mut decrypted)?;

    Ok(decrypted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_password_deterministic() {
        let p1 = calculate_password();
        let p2 = calculate_password();
        assert_eq!(p1, p2);
        assert!(!p1.contains('q')); // all q replaced with r
        assert!(p1.contains('r'));
    }

    #[test]
    fn test_swap_bytes_roundtrip() {
        let original = vec![0u8; 512];
        let mut data = original.clone();
        swap_bytes(&mut data).unwrap();
        swap_bytes(&mut data).unwrap(); // double swap = identity
        assert_eq!(data, original);
    }
}
