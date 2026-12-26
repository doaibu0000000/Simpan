//! Antarmuka pengguna desktop & Android murni Rust berbasis `egui`.

#[cfg(target_os = "android")]
pub mod android_software;
#[cfg(any(target_os = "android", test))]
pub mod android_ui;
pub mod app;
pub mod components;
pub mod icons;
pub mod image_decode;
#[cfg(any(windows, target_os = "android", test))]
pub(crate) mod software_renderer;
pub mod theme;
pub mod thumbnails;
#[cfg(windows)]
pub mod win_software;

pub use app::SimpanApp;
