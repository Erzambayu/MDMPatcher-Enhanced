//! License validation — check key against remote validation server.

use anyhow::{Context, Result};
use log::{debug, info, warn};
use std::io::Read;
use std::net::TcpStream;
use std::time::Duration;

const VALIDATION_HOST: &str = env!("VALIDATION_HOST");
const VALIDATION_PORT: &str = env!("VALIDATION_PORT");
const VALIDATION_PATH_PREFIX: &str = env!("VALIDATION_PATH_PREFIX");
const TELEGRAM_BOT_LINK: &str = env!("TELEGRAM_BOT_LINK");

#[derive(Debug, Clone)]
pub struct ValidationResult {
    pub valid: bool,
    pub username: String,
    pub error: String,
}

/// Validate a license key against the remote server.
pub fn validate_key(key: &str) -> ValidationResult {
    let addr = format!("{}:{}", VALIDATION_HOST, VALIDATION_PORT);
    let path = format!("{}/api/validate?key={}", VALIDATION_PATH_PREFIX, url_encode(key));

    let request = format!(
        "GET {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
        path, VALIDATION_HOST
    );

    match do_http_request(&addr, &request) {
        Ok(body) => parse_validation_response(&body),
        Err(e) => {
            warn!("validation request failed: {}", e);
            ValidationResult {
                valid: false,
                username: String::new(),
                error: format!("Connection failed: {}", e),
            }
        }
    }
}

fn do_http_request(addr: &str, request: &str) -> Result<String> {
    let mut stream = TcpStream::connect_timeout(
        &addr.parse().context("invalid address")?,
        Duration::from_secs(10),
    )
    .context("connection failed")?;

    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok();

    std::io::Write::write_all(&mut stream, request.as_bytes())
        .context("write failed")?;

    let mut response = String::new();
    stream
        .read_to_string(&mut response)
        .context("read failed")?;

    // extract body (after \r\n\r\n)
    if let Some(idx) = response.find("\r\n\r\n") {
        Ok(response[idx + 4..].to_string())
    } else {
        Ok(response)
    }
}

fn parse_validation_response(body: &str) -> ValidationResult {
    // minimal JSON parsing without serde_json dependency
    let valid = body.contains("\"valid\":true") || body.contains("\"valid\": true");
    let username = extract_json_string(body, "username");
    let error = extract_json_string(body, "error");

    ValidationResult {
        valid,
        username,
        error,
    }
}

fn extract_json_string(json: &str, key: &str) -> String {
    let pattern = format!("\"{}\":\"", key);
    let alt_pattern = format!("\"{}\": \"", key);

    let start = json
        .find(&pattern)
        .map(|i| i + pattern.len())
        .or_else(|| json.find(&alt_pattern).map(|i| i + alt_pattern.len()));

    if let Some(start) = start {
        if let Some(end) = json[start..].find('"') {
            return json[start..start + end].to_string();
        }
    }
    String::new()
}

fn url_encode(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => c.to_string(),
            _ => format!("%{:02X}", c as u8),
        })
        .collect()
}

/// Get the Telegram bot link for activation.
pub fn bot_link() -> &'static str {
    TELEGRAM_BOT_LINK
}

/// Load saved license key from config file.
pub fn load_saved_key() -> Option<String> {
    let config_path = config_file_path();
    if config_path.is_file() {
        if let Ok(content) = std::fs::read_to_string(&config_path) {
            let key = content.trim().to_string();
            if !key.is_empty() {
                return Some(key);
            }
        }
    }
    None
}

/// Save license key to config file.
pub fn save_key(key: &str) -> Result<()> {
    let config_path = config_file_path();
    if let Some(parent) = config_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&config_path, key)?;
    info!("license key saved to {:?}", config_path);
    Ok(())
}

fn config_file_path() -> std::path::PathBuf {
    let mut path = dirs_fallback();
    path.push(".erflasher");
    path.push("license.key");
    path
}

fn dirs_fallback() -> std::path::PathBuf {
    // home dir without extra dependency
    if cfg!(windows) {
        std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOMEPATH"))
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("C:\\"))
    } else {
        std::env::var("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| std::path::PathBuf::from("/tmp"))
    }
}
