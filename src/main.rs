#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod browser;
mod config;
mod i18n;
mod installer;
mod jsonc;
mod mod_tools;
mod models;
mod nexus_api;
mod scanner;
mod themes;
mod version;

use eframe::egui;

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/app.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Stardew Mod Güncelleyici")
        .with_inner_size([940.0, 660.0])
        .with_min_inner_size([740.0, 520.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Stardew Mod Updater",
        options,
        Box::new(|cc| Ok(Box::new(app::StardewApp::new(cc)))),
    )
}
