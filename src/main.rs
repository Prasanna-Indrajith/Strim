mod app;
mod command;
mod config;
mod engine;
mod icons;
mod model;
mod tools;

use app::M3u8FrontendApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    const APP_NAME: &str = env!("CARGO_PKG_NAME");
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 740.0])
            .with_min_inner_size([720.0, 520.0])
            .with_title(APP_NAME),
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        native_options,
        Box::new(|cc| Ok(Box::new(M3u8FrontendApp::new(cc)))),
    )
}
