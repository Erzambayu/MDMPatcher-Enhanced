//! ErFlasher MDM Tools — main GUI application (egui)
//! Now with license validation gate before main tool access.

use crate::device::{self, DeviceInfo, UsbDetector, UsbEvent};
use crate::patcher::BackupPatcher;
use crate::validation;
use eframe::egui;
use log::info;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

// --------------------------------------------------------------------------
// app state
// --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum AppScreen {
    Activation,   // license key input
    Validating,   // checking key with server
    Main,         // main tool (device detection + patch)
}

#[derive(Debug, Clone, PartialEq)]
enum PatchState {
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
    // activation
    screen: AppScreen,
    key_input: String,
    activation_error: String,
    licensed_user: String,
    validation_result: Arc<Mutex<Option<validation::ValidationResult>>>,

    // main tool
    patch_state: PatchState,
    device_info: Option<DeviceInfo>,
    usb_detector: Option<UsbDetector>,
    progress: Arc<Mutex<PatchProgress>>,
    log_lines: Vec<String>,
    tools_available: bool,
}

impl ErFlasherApp {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        // check for saved key
        let (screen, key_input) = if let Some(saved_key) = validation::load_saved_key() {
            (AppScreen::Activation, saved_key)
        } else {
            (AppScreen::Activation, String::new())
        };

        Self {
            screen,
            key_input,
            activation_error: String::new(),
            licensed_user: String::new(),
            validation_result: Arc::new(Mutex::new(None)),

            patch_state: PatchState::WaitingForDevice,
            device_info: None,
            usb_detector: None,
            progress: Arc::new(Mutex::new(PatchProgress {
                message: String::new(),
                done: false,
                error: None,
            })),
            log_lines: vec!["ErFlasher MDM Tools v3.0 — Rust Edition".into()],
            tools_available: false,
        }
    }

    fn start_validation(&mut self) {
        let key = self.key_input.trim().to_string();
        if key.is_empty() {
            self.activation_error = "Please enter a license key.".into();
            return;
        }

        self.screen = AppScreen::Validating;
        self.activation_error.clear();

        let result_ref = self.validation_result.clone();
        thread::spawn(move || {
            let result = validation::validate_key(&key);
            *result_ref.lock().unwrap() = Some(result);
        });
    }

    fn enter_main_screen(&mut self) {
        self.screen = AppScreen::Main;
        self.usb_detector = Some(UsbDetector::start(Duration::from_millis(1500)));
        self.tools_available = device::is_restore_available();
        self.add_log("License validated. Tool ready.");
    }

    fn add_log(&mut self, msg: &str) {
        self.log_lines.push(msg.to_string());
        if self.log_lines.len() > 100 {
            self.log_lines.drain(0..self.log_lines.len() - 100);
        }
    }

    fn start_patch(&mut self) {
        let device = match &self.device_info {
            Some(d) => d.clone(),
            None => return,
        };

        self.patch_state = PatchState::Patching;
        self.add_log("Starting MDM patch...");

        let progress = self.progress.clone();
        {
            let mut p = progress.lock().unwrap();
            p.message = "Initializing...".into();
            p.done = false;
            p.error = None;
        }

        thread::spawn(move || {
            let update = |msg: &str| {
                let mut p = progress.lock().unwrap();
                p.message = msg.to_string();
                info!("[patch] {}", msg);
            };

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

    // ----- UI screens -----

    fn ui_activation(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;

            ui.add_space(40.0);

            ui.vertical_centered(|ui| {
                ui.heading(
                    egui::RichText::new("🔧 ErFlasher MDM Tools v3.0")
                        .size(24.0),
                );
                ui.add_space(4.0);
                ui.label("Cross-platform MDM patcher for iOS devices");
                ui.add_space(20.0);
                ui.separator();
                ui.add_space(20.0);

                // activation box
                ui.group(|ui| {
                    ui.set_max_width(400.0);

                    ui.label(
                        egui::RichText::new("🔑 License Activation")
                            .strong()
                            .size(18.0),
                    );
                    ui.add_space(8.0);

                    ui.label("Enter your license key to continue:");
                    ui.add_space(4.0);

                    let input = egui::TextEdit::singleline(&mut self.key_input)
                        .desired_width(350.0)
                        .hint_text("EF-XXXX-XXXX-XXXX-XXXX")
                        .font(egui::TextStyle::Monospace);
                    let response = ui.add(input);

                    // enter key triggers validation
                    if response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                    {
                        self.start_validation();
                        return;
                    }

                    ui.add_space(8.0);

                    let btn = egui::Button::new(
                        egui::RichText::new("✅ Activate").size(16.0),
                    )
                    .min_size(egui::vec2(200.0, 40.0))
                    .fill(egui::Color32::from_rgb(0, 120, 60));

                    if ui.add(btn).clicked() {
                        self.start_validation();
                    }

                    // error message
                    if !self.activation_error.is_empty() {
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(&self.activation_error)
                                .color(egui::Color32::RED)
                                .small(),
                        );
                    }
                });

                ui.add_space(20.0);

                // telegram bot link
                ui.group(|ui| {
                    ui.set_max_width(400.0);

                    ui.label(
                        egui::RichText::new("📲 Get Your License Key")
                            .strong()
                            .size(14.0),
                    );
                    ui.add_space(4.0);
                    ui.label("1. Open the Telegram bot below");
                    ui.label("2. Send /start to get your key");
                    ui.label("3. Copy-paste the key above");
                    ui.add_space(8.0);

                    let bot_link = validation::bot_link();
                    if ui.link(
                        egui::RichText::new(format!("🤖 {}", bot_link))
                            .size(14.0)
                            .color(egui::Color32::LIGHT_BLUE),
                    ).clicked() {
                        let _ = open::that(bot_link);
                    }
                });
            });

            // footer
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(
                        "Built by Erzambayu — github.com/Erzambayu/ErFlasher-MDM-Tools",
                    )
                    .small()
                    .color(egui::Color32::DARK_GRAY),
                );
            });
        });
    }

    fn ui_validating(&mut self, ctx: &egui::Context) {
        // check result
        let result = self.validation_result.lock().unwrap().take();
        if let Some(result) = result {
            if result.valid {
                // save key
                let _ = validation::save_key(self.key_input.trim());
                self.licensed_user = result.username.clone();
                self.enter_main_screen();
                return;
            } else {
                let err = if result.error.is_empty() {
                    "Invalid or revoked license key.".to_string()
                } else {
                    result.error
                };
                self.activation_error = err;
                self.screen = AppScreen::Activation;
                return;
            }
        }

        ctx.request_repaint_after(Duration::from_millis(200));

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(100.0);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.add_space(16.0);
                ui.label(
                    egui::RichText::new("Validating license key...")
                        .size(18.0)
                        .color(egui::Color32::LIGHT_BLUE),
                );
            });
        });
    }

    fn ui_main(&mut self, ctx: &egui::Context) {
        // poll USB events — collect first to avoid borrow conflict
        let events: Vec<_> = self
            .usb_detector
            .as_ref()
            .map(|d| d.events().try_iter().collect())
            .unwrap_or_default();

        for event in events {
            match event {
                UsbEvent::Connected(info) => {
                    self.add_log(&format!(
                        "Device connected: {} ({})",
                        info.display_name(),
                        info.udid
                    ));
                    self.device_info = Some(info);
                    self.patch_state = PatchState::DeviceConnected;
                }
                UsbEvent::Disconnected => {
                    self.add_log("Device disconnected");
                    self.device_info = None;
                    if self.patch_state != PatchState::Patching {
                        self.patch_state = PatchState::WaitingForDevice;
                    }
                }
                UsbEvent::Error(e) => {
                    self.add_log(&format!("USB error: {}", e));
                }
            }
        }

        // check patch progress
        if self.patch_state == PatchState::Patching {
            let progress = self.progress.lock().unwrap().clone();
            if progress.done {
                if let Some(err) = progress.error {
                    self.add_log(&format!("FAILED: {}", err));
                    self.patch_state = PatchState::Error(err);
                } else {
                    self.add_log(&progress.message);
                    self.patch_state = PatchState::Success;
                }
            }
        }

        if self.patch_state == PatchState::Patching {
            ctx.request_repaint_after(Duration::from_millis(200));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            // header
            ui.vertical_centered(|ui| {
                ui.heading("🔧 ErFlasher MDM Tools v3.0");
                if !self.licensed_user.is_empty() {
                    ui.label(
                        egui::RichText::new(format!("Licensed to: @{}", self.licensed_user))
                            .small()
                            .color(egui::Color32::GREEN),
                    );
                }
                ui.separator();
            });

            // tools status warning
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
                match &self.patch_state {
                    PatchState::WaitingForDevice => {
                        let btn = egui::Button::new(
                            egui::RichText::new("🔧 PATCH MDM").size(20.0),
                        )
                        .min_size(egui::vec2(250.0, 50.0));
                        ui.add_enabled(false, btn);
                    }

                    PatchState::DeviceConnected => {
                        let btn = egui::Button::new(
                            egui::RichText::new("🔧 PATCH MDM").size(20.0),
                        )
                        .min_size(egui::vec2(250.0, 50.0))
                        .fill(egui::Color32::from_rgb(0, 120, 60));

                        if ui.add(btn).clicked() {
                            self.start_patch();
                        }
                    }

                    PatchState::Patching => {
                        ui.spinner();
                        let progress = self.progress.lock().unwrap();
                        ui.label(
                            egui::RichText::new(&progress.message)
                                .color(egui::Color32::LIGHT_BLUE),
                        );
                    }

                    PatchState::Success => {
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

                    PatchState::Error(err) => {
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
                            self.patch_state = PatchState::DeviceConnected;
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
                    egui::RichText::new(
                        "Built by Erzambayu — github.com/Erzambayu/ErFlasher-MDM-Tools",
                    )
                    .small()
                    .color(egui::Color32::DARK_GRAY),
                );
            });
        });
    }
}

impl eframe::App for ErFlasherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.set_visuals(egui::Visuals::dark());

        match self.screen.clone() {
            AppScreen::Activation => self.ui_activation(ctx),
            AppScreen::Validating => self.ui_validating(ctx),
            AppScreen::Main => self.ui_main(ctx),
        }
    }
}
