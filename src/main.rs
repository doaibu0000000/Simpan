//! Titik masuk utama aplikasi desktop **Simpan** (Full Rust + `egui`).
//!
//! - **Windows:** Memakai backend CPU Win32 GDI murni (`win_software`) sehingga tidak pernah
//!   memuat driver GPU 3D desktop (`nvoglv64.dll` / `nvgpucomp64.dll`), menghasilkan pemakaian
//!   RAM super kecil di Task Manager serta ukuran biner makin ramping.
//! - **macOS & Linux:** Memakai `eframe` dengan backend OpenGL (`glow`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon_window.png");

#[cfg(windows)]
fn main() {
    if let Err(err) = simpan::ui::win_software::run_windows_app(APP_ICON_PNG) {
        eprintln!("{err}");
        std::process::exit(1);
    }
    // Pastikan seluruh proses keluar tuntas dan bersih (kode 0) setelah shutdown selesai.
    std::process::exit(0);
}

#[cfg(target_os = "android")]
fn main() {}

#[cfg(all(not(windows), not(target_os = "android")))]
fn main() -> eframe::Result {
    use std::sync::Arc;

    use egui::{IconData, ViewportBuilder};
    use simpan::ui::image_decode::decode_rgba_image;
    use simpan::ui::SimpanApp;

    let mut viewport = ViewportBuilder::default()
        .with_title("Simpan")
        .with_inner_size([720.0, 780.0])
        .with_min_inner_size([560.0, 520.0]);

    if let Ok((width, height, rgba)) = decode_rgba_image(APP_ICON_PNG, None) {
        viewport = viewport.with_icon(Arc::new(IconData {
            rgba,
            width,
            height,
        }));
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

    if result.is_ok() {
        std::process::exit(0);
    }
    result
}
