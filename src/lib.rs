//! Pustaka inti Simpan — Pengunduh video & audio publik multi-platform
//! berbasis Full Rust, `egui`, dan `yt-dlp` (Desktop) serta mesin murni Rust + `MediaMuxer` (Android).

pub mod core;
pub mod ui;

/// Titik masuk resmi Android `NativeActivity` saat `libsimpan.so` dimuat oleh OS Android.
#[cfg(target_os = "android")]
#[no_mangle]
pub fn android_main(app: android_activity::AndroidApp) {
    ui::android_software::run_android_app(app);
}
