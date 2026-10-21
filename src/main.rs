//! ErFlasher MDM Tools v3.0 — Rust Edition
//! Cross-platform MDM patcher for iOS devices (Windows & Linux)
//!
//! Built by Erzambayu
//! Based on MDMPatcher-Enhanced by fled-dev

mod crypto;
mod device;
mod gui;
mod patcher;
mod validation;

use anyhow::Result;
use log::info;

fn main() -> Result<()> {
    // init logging
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .format_timestamp_secs()
        .init();

    info!("ErFlasher MDM Tools v3.0.0 starting");
    info!("platform: {}", std::env::consts::OS);

    // hide console window on Windows release builds
    #[cfg(all(windows, not(debug_assertions)))]
    {
        unsafe {
            winapi::um::wincon::FreeConsole();
        }
    }

    // launch GUI
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([720.0, 580.0])
            .with_min_inner_size([600.0, 480.0])
            .with_title("ErFlasher MDM Tools v3.0"),
        ..Default::default()
    };

    eframe::run_native(
        "ErFlasher MDM Tools",
        native_options,
        Box::new(|cc| Ok(Box::new(gui::ErFlasherApp::new(cc)))),
    )
    .map_err(|e| anyhow::anyhow!("GUI error: {}", e))
}
