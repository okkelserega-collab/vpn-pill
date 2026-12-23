#![windows_subsystem = "windows"]

mod network;
mod ui;

use std::sync::{Arc, Mutex};

use eframe::egui;
use tokio::sync::mpsc;

use network::{spawn_monitor, NetworkState};
use ui::{VpnPillApp, PILL_HEIGHT, PILL_WIDTH};

fn main() -> eframe::Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("failed to initialize Tokio runtime");

    let state = Arc::new(Mutex::new(NetworkState::default()));
    let (refresh_tx, refresh_rx) = mpsc::unbounded_channel();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("VPN Pill")
            .with_inner_size([PILL_WIDTH, PILL_HEIGHT])
            .with_min_inner_size([PILL_WIDTH, PILL_HEIGHT])
            .with_max_inner_size([PILL_WIDTH, PILL_HEIGHT])
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_window_level(egui::WindowLevel::AlwaysOnTop)
            .with_has_shadow(false)
            .with_taskbar(false),
        ..Default::default()
    };

    let rt_handle = runtime.handle().clone();
    let app_state = Arc::clone(&state);

    let result = eframe::run_native(
        "VPN Pill",
        native_options,
        Box::new(move |cc| {
            spawn_monitor(&rt_handle, Arc::clone(&app_state), refresh_rx, cc.egui_ctx.clone());
            Ok(Box::new(VpnPillApp::new(cc, app_state, refresh_tx)))
        }),
    );

    drop(runtime);
    result
}
