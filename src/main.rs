//! Titik masuk utama aplikasi desktop **Simpan** (Full Rust + `egui`).
//!
//! Menggunakan `eframe` dengan backend OpenGL (`glow`) agar ukuran biner sangat kecil,
//! startup instan, dan penggunaan RAM jauh lebih ringan dibanding aplikasi berbasis WebView.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use egui::{IconData, ViewportBuilder};
use simpan::ui::image_decode::decode_rgba_image;
use simpan::ui::SimpanApp;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon_window.png");

fn load_app_icon() -> Option<IconData> {
    let (width, height, rgba) = decode_rgba_image(APP_ICON_PNG, None).ok()?;
    Some(IconData {
        rgba,
        width,
        height,
    })
}

fn main() -> eframe::Result {
    let mut viewport = ViewportBuilder::default()
        .with_title("Simpan")
        .with_inner_size([720.0, 780.0])
        .with_min_inner_size([560.0, 520.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let result = eframe::run_native(
        "Simpan",
        options,
        Box::new(|cc| Ok(Box::new(SimpanApp::new(cc)))),
    );

    // Pastikan seluruh proses keluar tuntas dan bersih (kode 0) setelah `on_exit` & `Drop`
    // menyelesaikan pembatalan tugas, tanpa tertahan thread soket latar belakang OS.
    if result.is_ok() {
        std::process::exit(0);
    }
    result
}
