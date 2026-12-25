#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod command;
mod config;
mod engine;
mod icons;
mod model;
mod tools;

use app::StrimApp;
use eframe::egui;

/// Embedded Strim App Icon PNG (compiled directly into the binary).
pub const STRIM_APP_ICON_PNG: &[u8] = include_bytes!("../assets/brand/strim-app-icon.png");

fn main() -> eframe::Result<()> {
    const APP_NAME: &str = env!("CARGO_PKG_NAME");
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([980.0, 740.0])
        .with_min_inner_size([720.0, 520.0])
        .with_app_id("strim")
        .with_title(APP_NAME);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(STRIM_APP_ICON_PNG) {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        native_options,
        Box::new(|cc| Ok(Box::new(StrimApp::new(cc)))),
    )
}
