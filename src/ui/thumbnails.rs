//! Pemuat dan cache thumbnail media asinkron murni Rust (`ureq` + `image` -> `egui::TextureHandle`).
//!
//! Seluruh unduhan & dekode gambar dijalankan pada thread worker Tokio tanpa memblokir
//! frame UI `egui`, dengan batas ukuran memori ketat (maksimal 64 tekstur tersimpan).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::Duration;

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::imageops::FilterType;

use crate::core::http::fetch_bytes_blocking;

const MAX_CACHED_TEXTURES: usize = 64;
const MAX_THUMBNAIL_BYTES: usize = 3 * 1024 * 1024;
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(8);
const THUMB_MAX_WIDTH: u32 = 240;
const THUMB_MAX_HEIGHT: u32 = 136;

enum ThumbnailResult {
    Loaded { url: String, image: ColorImage },
    Failed { url: String },
}

/// Cache tekstur thumbnail ringan yang aman dipanggil setiap frame `egui`.
pub struct ThumbnailCache {
    textures: HashMap<String, TextureHandle>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    tx: mpsc::Sender<ThumbnailResult>,
    rx: mpsc::Receiver<ThumbnailResult>,
}

impl Default for ThumbnailCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ThumbnailCache {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            textures: HashMap::new(),
            order: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            tx,
            rx,
        }
    }

    /// Memproses hasil unduhan thumbnail yang sudah selesai dari thread latar belakang.
    pub fn poll(&mut self, ctx: &Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                ThumbnailResult::Loaded { url, image } => {
                    self.in_flight.remove(&url);
                    let handle =
                        ctx.load_texture(format!("thumb:{url}"), image, TextureOptions::LINEAR);
                    if !self.textures.contains_key(&url) {
                        self.order.push_back(url.clone());
                    }
                    self.textures.insert(url, handle);
                    self.evict_if_needed();
                }
                ThumbnailResult::Failed { url } => {
                    self.in_flight.remove(&url);
                    self.failed.insert(url);
                }
            }
        }
    }

    /// Mengembalikan `TextureHandle` bila sudah siap, atau memicu unduhan latar belakang satu kali.
    pub fn get_or_request(
        &mut self,
        url: &str,
        proxy_url: Option<&str>,
        runtime: &tokio::runtime::Handle,
        ctx: &Context,
    ) -> Option<&TextureHandle> {
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return None;
        }

        if self.textures.contains_key(trimmed) {
            return self.textures.get(trimmed);
        }

        if self.in_flight.contains(trimmed) || self.failed.contains(trimmed) {
            return None;
        }

        self.in_flight.insert(trimmed.to_string());
        let url_owned = trimmed.to_string();
        let proxy_owned = proxy_url.map(str::to_string);
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        runtime.spawn_blocking(move || {
            let outcome = match fetch_and_decode_thumbnail(&url_owned, proxy_owned.as_deref()) {
                Ok(image) => ThumbnailResult::Loaded {
                    url: url_owned,
                    image,
                },
                Err(_) => ThumbnailResult::Failed { url: url_owned },
            };
            let _ = tx.send(outcome);
            ctx_clone.request_repaint();
        });

        None
    }

    fn evict_if_needed(&mut self) {
        while self.textures.len() > MAX_CACHED_TEXTURES {
            if let Some(oldest) = self.order.pop_front() {
                self.textures.remove(&oldest);
            } else {
                break;
            }
        }
    }
}

fn fetch_and_decode_thumbnail(url: &str, proxy_url: Option<&str>) -> Result<ColorImage, String> {
    let bytes = fetch_bytes_blocking(url, proxy_url, THUMBNAIL_TIMEOUT, MAX_THUMBNAIL_BYTES)?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|err| format!("Gagal mendekode gambar thumbnail: {err}"))?;
    let resized = decoded.resize(THUMB_MAX_WIDTH, THUMB_MAX_HEIGHT, FilterType::Triangle);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
