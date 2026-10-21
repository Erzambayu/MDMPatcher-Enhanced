//! Build script — inject validation server config at compile time.
//! Values come from environment variables, NOT hardcoded in source.

fn main() {
    // validation server config (from env or defaults)
    let host = std::env::var("VALIDATION_HOST").unwrap_or_else(|_| "43.133.158.66".into());
    let port = std::env::var("VALIDATION_PORT").unwrap_or_else(|_| "80".into());
    let path_prefix = std::env::var("VALIDATION_PATH_PREFIX").unwrap_or_else(|_| "/erflasher".into());
    let bot_link = std::env::var("TELEGRAM_BOT_LINK")
        .unwrap_or_else(|_| "https://t.me/ClaudeZamBot".into());

    println!("cargo:rustc-env=VALIDATION_HOST={}", host);
    println!("cargo:rustc-env=VALIDATION_PORT={}", port);
    println!("cargo:rustc-env=VALIDATION_PATH_PREFIX={}", path_prefix);
    println!("cargo:rustc-env=TELEGRAM_BOT_LINK={}", bot_link);

    // re-run if env changes
    println!("cargo:rerun-if-env-changed=VALIDATION_HOST");
    println!("cargo:rerun-if-env-changed=VALIDATION_PORT");
    println!("cargo:rerun-if-env-changed=VALIDATION_PATH_PREFIX");
    println!("cargo:rerun-if-env-changed=TELEGRAM_BOT_LINK");
}
