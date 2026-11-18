mod app;
mod command;
mod config;
mod engine;
mod icons;
mod model;

use app::M3u8FrontendApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 740.0])
            .with_min_inner_size([720.0, 520.0])
            .with_title("N_m3u8DL-RE Desktop Downloader"),
        ..Default::default()
    };

    eframe::run_native(
        "N_m3u8DL-RE Desktop Downloader",
        native_options,
        Box::new(|cc| Ok(Box::new(M3u8FrontendApp::new(cc)))),
    )
}
