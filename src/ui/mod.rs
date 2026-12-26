//! Antarmuka pengguna desktop murni Rust berbasis `egui` / `eframe`.

pub mod app;
pub mod components;
pub mod icons;
pub mod image_decode;
pub mod theme;
pub mod thumbnails;
#[cfg(windows)]
pub mod win_software;

pub use app::SimpanApp;
