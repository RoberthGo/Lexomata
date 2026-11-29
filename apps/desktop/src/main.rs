//! Lexomata nativo (egui/eframe): mismo motor y mismo editor que la web.
//!
//! Regla de paridad (specs/11): aquí NO hay lógica de dominio. La UI dibuja
//! `lexomata_editor::scene` y traduce eventos a `lexomata_editor::Action`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod clock;
mod files;
mod icons;
mod inspector;
mod simulation;
mod theme;
mod widgets;

/// Icono de la ventana (el mismo de `src-tauri/icons`, 256 px).
const WINDOW_ICON: &[u8] = include_bytes!("../../../src-tauri/icons/128x128@2x.png");

fn main() -> eframe::Result {
    let mut viewport = eframe::egui::ViewportBuilder::default();
    if let Ok(icon) = eframe::icon_data::from_png_bytes(WINDOW_ICON) {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title("Lexomata")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([800.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Lexomata",
        options,
        Box::new(|cc| Ok(Box::new(app::LexomataApp::new(cc)))),
    )
}
