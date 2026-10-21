//! ErFlasher MDM Tools — main GUI application (egui)

use crate::device::{self, DeviceInfo, UsbDetector, UsbEvent};
use crate::patcher::BackupPatcher;
use crossbeam_channel::{Receiver, Sender};
use eframe::egui;
use log::{error, info};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

// --------------------------------------------------------------------------
// app state
// --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum AppState {
    WaitingForDevice,
    DeviceConnected,
    Patching,
    Success,
    Error(String),
}

#[derive(Debug, Clone)]
struct PatchProgress {
    message: String,
    done: bool,
    error: Option<String>,
}

// --------------------------------------------------------------------------
// ErFlasherApp
// --------------------------------------------------------------------------

pub struct ErFlasherApp {
    state: AppState,
    device_info: Option<DeviceInfo>,
    usb_detector: UsbDetector,
    progress: Arc<Mutex<PatchProgress>>,
    log_lines: Vec<String>,
    tools_available: bool,
}

impl ErFlasherApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let detector = UsbDetector::start(Duration::from_millis(1500));
        let tools_available = device::is_restore_available();

        Self {
            state: AppState::WaitingForDevice,
            device_info: None,
            usb_detector: detector,
            progress: Arc::new(Mutex::new(PatchProgress {
                message: String::new(),
                done: false,
                error: None,
            })),
            log_lines: vec!["ErFlasher MDM Tools v3.0 — Rust Edition".into()],
            tools_available,
        }
    }

    fn add_log(&mut self, msg: &str) {
        self.log_lines.push(msg.to_string());
        // keep last 100 lines
        if self.log_lines.len() > 100 {
            self.log_lines.drain(0..self.log_lines.len() - 100);
        }
    }

    fn start_patch(&mut self) {
        let device = match &self.device_info {
            Some(d) => d.clone(),
            None => return,
        };

        self.state = AppState::Patching;
        self.add_log("Starting MDM patch...");

        let progress = self.progress.clone();

        // reset progress
        {
            let mut p = progress.lock().unwrap();
            p.message = "Initializing...".into();
            p.done = false;
            p.error = None;
        }

        // run patching in background thread
        thread::spawn(move || {
            let update = |msg: &str| {
                let mut p = progress.lock().unwrap();
                p.message = msg.to_string();
                info!("[patch] {}", msg);
            };

            // step 1-3: prepare patched backup
            let mut patcher = match BackupPatcher::new(device.clone()) {
                Ok(p) => p,
                Err(e) => {
                    let mut p = progress.lock().unwrap();
                    p.error = Some(format!("Patcher init failed: {}", e));
                    p.done = true;
                    return;
                }
            };

            let backup_dir = match patcher.prepare(&update) {
                Ok(dir) => dir,
                Err(e) => {
                    let mut p = progress.lock().unwrap();
                    p.error = Some(format!("Preparation failed: {}", e));
                    p.done = true;
                    return;
                }
            };

            // step 4: restore to device
            update("Restoring patched backup to device...");

            match device::execute_restore(&backup_dir, &device.udid, &update) {
                Ok(()) => {
                    let mut p = progress.lock().unwrap();
                    p.message = "MDM patched successfully! Device will reboot.".into();
                    p.done = true;
                }
                Err(e) => {
                    let mut p = progress.lock().unwrap();
                    p.error = Some(format!("Restore failed: {}", e));
                    p.done = true;
                }
            }
        });
    }
}

impl eframe::App for ErFlasherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // poll USB events
        while let Ok(event) = self.usb_detector.events().try_recv() {
            match event {
                UsbEvent::Connected(info) => {
                    self.add_log(&format!(
                        "Device connected: {} ({})",
                        info.display_name(),
                        info.udid
                    ));
                    self.device_info = Some(info);
                    self.state = AppState::DeviceConnected;
                }
                UsbEvent::Disconnected => {
                    self.add_log("Device disconnected");
                    self.device_info = None;
                    if self.state != AppState::Patching {
                        self.state = AppState::WaitingForDevice;
                    }
                }
                UsbEvent::Error(e) => {
                    self.add_log(&format!("USB error: {}", e));
                }
            }
        }

        // check patch progress
        if self.state == AppState::Patching {
            let progress = self.progress.lock().unwrap().clone();
            if progress.done {
                if let Some(err) = progress.error {
                    self.add_log(&format!("FAILED: {}", err));
                    self.state = AppState::Error(err);
                } else {
                    self.add_log(&progress.message);
                    self.state = AppState::Success;
                }
            }
        }

        // request repaint while patching
        if self.state == AppState::Patching {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        // ----- dark theme -----
        ctx.set_visuals(egui::Visuals::dark());

        // ----- UI layout -----
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // header
            ui.vertical_centered(|ui| {
                ui.heading("🔧 ErFlasher MDM Tools v3.0");
                ui.label("Cross-platform MDM patcher for iOS devices");
                ui.separator();
            });

            // tools status
            if !self.tools_available {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("⚠").color(egui::Color32::YELLOW));
                    ui.label(
                        egui::RichText::new(
                            "idevicebackup2 not found. Install iTunes (Windows) or libimobiledevice (Linux)."
                        )
                        .color(egui::Color32::YELLOW)
                        .small(),
                    );
                });
                ui.separator();
            }

            // device info panel
            ui.group(|ui| {
                ui.label(
                    egui::RichText::new("📱 Device Information")
                        .strong()
                        .size(16.0),
                );
                ui.separator();

                if let Some(device) = &self.device_info {
                    egui::Grid::new("device_info_grid")
                        .num_columns(2)
                        .spacing([20.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("Device:");
                            ui.label(&device.display_name());
                            ui.end_row();

                            ui.label("Model:");
                            ui.label(&device.product_type);
                            ui.end_row();

                            ui.label("Serial:");
                            ui.label(&device.serial_number);
                            ui.end_row();

                            ui.label("UDID:");
                            ui.label(
                                egui::RichText::new(&device.udid)
                                    .monospace()
                                    .small(),
                            );
                            ui.end_row();

                            ui.label("Firmware:");
                            ui.label(device.firmware_display());
                            ui.end_row();

                            if !device.imei.is_empty() {
                                ui.label("IMEI:");
                                ui.label(&device.imei);
                                ui.end_row();
                            }

                            ui.label("Status:");
                            ui.label(&device.activation_state);
                            ui.end_row();
                        });
                } else {
                    ui.vertical_centered(|ui| {
                        ui.add_space(20.0);
                        ui.label(
                            egui::RichText::new("⏳ Waiting for device...")
                                .size(18.0)
                                .color(egui::Color32::GRAY),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Connect iOS device via USB and tap \"Trust This Computer\"",
                            )
                            .small()
                            .color(egui::Color32::DARK_GRAY),
                        );
                        ui.add_space(20.0);
                    });
                }
            });

            ui.add_space(8.0);

            // action buttons
            ui.vertical_centered(|ui| {
                match &self.state {
                    AppState::WaitingForDevice => {
                        let btn = egui::Button::new(
                            egui::RichText::new("🔧 PATCH MDM").size(20.0),
                        )
                        .min_size(egui::vec2(250.0, 50.0));
                        ui.add_enabled(false, btn);
                    }

                    AppState::DeviceConnected => {
                        let btn = egui::Button::new(
                            egui::RichText::new("🔧 PATCH MDM").size(20.0),
                        )
                        .min_size(egui::vec2(250.0, 50.0))
                        .fill(egui::Color32::from_rgb(0, 120, 60));

                        if ui.add(btn).clicked() {
                            self.start_patch();
                        }
                    }

                    AppState::Patching => {
                        ui.spinner();
                        let progress = self.progress.lock().unwrap();
                        ui.label(
                            egui::RichText::new(&progress.message)
                                .color(egui::Color32::LIGHT_BLUE),
                        );
                    }

                    AppState::Success => {
                        ui.label(
                            egui::RichText::new("✅ MDM PATCHED SUCCESSFULLY!")
                                .size(20.0)
                                .strong()
                                .color(egui::Color32::GREEN),
                        );
                        ui.label("Device will reboot. Continue iOS setup normally.");
                        ui.label(
                            egui::RichText::new(
                                "⚠ Do NOT factory reset from Settings — patch will be lost.",
                            )
                            .small()
                            .color(egui::Color32::YELLOW),
                        );
                    }

                    AppState::Error(err) => {
                        ui.label(
                            egui::RichText::new("❌ PATCH FAILED")
                                .size(20.0)
                                .strong()
                                .color(egui::Color32::RED),
                        );
                        ui.label(
                            egui::RichText::new(err)
                                .monospace()
                                .small()
                                .color(egui::Color32::LIGHT_RED),
                        );

                        if ui.button("Retry").clicked() {
                            self.state = AppState::DeviceConnected;
                        }
                    }
                }
            });

            ui.add_space(8.0);

            // log panel
            ui.group(|ui| {
                ui.label(egui::RichText::new("📋 Log").strong());
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(150.0)
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for line in &self.log_lines {
                            ui.label(
                                egui::RichText::new(line)
                                    .monospace()
                                    .small()
                                    .color(egui::Color32::LIGHT_GRAY),
                            );
                        }
                    });
            });

            // footer
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new("Built by Erzambayu — github.com/Erzambayu/ErFlasher-MDM-Tools")
                        .small()
                        .color(egui::Color32::DARK_GRAY),
                );
            });
        });
    }
}
