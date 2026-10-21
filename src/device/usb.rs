//! USB device polling — detect iOS device connect/disconnect.

use super::info::{get_device_info, list_device_udids, DeviceInfo};
use crossbeam_channel::{Receiver, Sender};
use log::debug;
use std::thread;
use std::time::Duration;

// --------------------------------------------------------------------------
// events
// --------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub enum UsbEvent {
    Connected(DeviceInfo),
    Disconnected,
    Error(String),
}

// --------------------------------------------------------------------------
// USB detector
// --------------------------------------------------------------------------

pub struct UsbDetector {
    rx: Receiver<UsbEvent>,
    stop_tx: Sender<()>,
    handle: Option<thread::JoinHandle<()>>,
}

impl UsbDetector {
    /// Start polling for iOS devices. Returns a detector with an event receiver.
    pub fn start(poll_interval: Duration) -> Self {
        let (event_tx, event_rx) = crossbeam_channel::unbounded();
        let (stop_tx, stop_rx) = crossbeam_channel::bounded(1);

        let handle = thread::spawn(move || {
            let mut was_connected = false;
            let mut last_udid: Option<String> = None;

            loop {
                // check stop signal
                if stop_rx.try_recv().is_ok() {
                    break;
                }

                match list_device_udids().first().cloned() {
                    Some(udid) => {
                        let is_new = last_udid.as_ref() != Some(&udid) || !was_connected;

                        if is_new {
                            match get_device_info() {
                                Ok(Some(info)) if info.is_valid() => {
                                    last_udid = Some(udid);
                                    was_connected = true;
                                    let _ = event_tx.send(UsbEvent::Connected(info));
                                }
                                Ok(_) => {
                                    debug!("device detected but info incomplete");
                                }
                                Err(e) => {
                                    let _ = event_tx
                                        .send(UsbEvent::Error(format!("device info error: {}", e)));
                                }
                            }
                        }
                    }
                    None => {
                        if was_connected {
                            was_connected = false;
                            last_udid = None;
                            let _ = event_tx.send(UsbEvent::Disconnected);
                        }
                    }
                }

                thread::sleep(poll_interval);
            }
        });

        Self {
            rx: event_rx,
            stop_tx,
            handle: Some(handle),
        }
    }

    /// Get the event receiver (clone-safe).
    pub fn events(&self) -> &Receiver<UsbEvent> {
        &self.rx
    }

    /// Stop the polling thread.
    pub fn stop(&self) {
        let _ = self.stop_tx.send(());
    }
}

impl Drop for UsbDetector {
    fn drop(&mut self) {
        self.stop();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
