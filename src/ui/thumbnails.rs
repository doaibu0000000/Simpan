//! Pemuat dan cache thumbnail media asinkron murni Rust (`ureq` + `image` -> `egui::TextureHandle`).
//!
//! Seluruh unduhan & dekode gambar dijalankan pada thread worker Tokio tanpa memblokir
//! frame UI `egui`, dengan batas ukuran memori ketat (maksimal 64 tekstur tersimpan).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::Duration;

use egui::{pos2, ColorImage, Context, Rect, TextureFilter, TextureHandle, TextureOptions};
use image::imageops::FilterType;
use image::DynamicImage;

use crate::core::http::fetch_bytes_blocking;

const MAX_CACHED_TEXTURES: usize = 64;
const MAX_THUMBNAIL_BYTES: usize = 4 * 1024 * 1024;
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(8);
/// Batas sisi terpanjang thumbnail HD (720 px): menjaga gambar potret 9:16 (TikTok/Reels/Shorts)
/// tetap super tajam di `405×720` dan lanskap 16:9 di `720×405` tanpa menggelembungkan VRAM.
const THUMB_MAX_EDGE: u32 = 720;

/// Menghitung koordinat UV center-crop (`UniformToFill`) agar thumbnail potret (9:16) maupun
/// lanskap (16:9) mengisi kotak target secara utuh tanpa distorsi gepeng/melar.
pub fn cover_uv_rect(tex_size: [usize; 2], target_w: f32, target_h: f32) -> Rect {
    let tw = tex_size[0].max(1) as f32;
    let th = tex_size[1].max(1) as f32;
    let tex_aspect = tw / th;
    let box_aspect = target_w / target_h;

    if (tex_aspect - box_aspect).abs() < 0.01 {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
    } else if tex_aspect > box_aspect {
        let visible_u = box_aspect / tex_aspect;
        let margin = (1.0 - visible_u) * 0.5;
        Rect::from_min_max(pos2(margin, 0.0), pos2(1.0 - margin, 1.0))
    } else {
        let visible_v = tex_aspect / box_aspect;
        let margin = (1.0 - visible_v) * 0.5;
        Rect::from_min_max(pos2(0.0, margin), pos2(1.0, 1.0 - margin))
    }
}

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
                    let tex_opts = TextureOptions {
                        mipmap_mode: Some(TextureFilter::Linear),
                        ..TextureOptions::LINEAR
                    };
                    let handle = ctx.load_texture(format!("thumb:{url}"), image, tex_opts);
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

/// Menyesuaikan resolusi thumbnail secara proporsional hanya jika sisi terpanjang melebihi
/// `THUMB_MAX_EDGE` (720 px) dengan filter `Lanczos3` agar gambar potret maupun lanskap
/// selalu tampil super tajam tanpa buram.
fn resize_thumbnail_preserving_sharpness(decoded: DynamicImage) -> DynamicImage {
    if decoded.width() <= THUMB_MAX_EDGE && decoded.height() <= THUMB_MAX_EDGE {
        decoded
    } else {
        decoded.resize(THUMB_MAX_EDGE, THUMB_MAX_EDGE, FilterType::Lanczos3)
    }
}

fn fetch_and_decode_thumbnail(url: &str, proxy_url: Option<&str>) -> Result<ColorImage, String> {
    let bytes = fetch_bytes_blocking(url, proxy_url, THUMBNAIL_TIMEOUT, MAX_THUMBNAIL_BYTES)?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|err| format!("Gagal mendekode gambar thumbnail: {err}"))?;
    let resized = resize_thumbnail_preserving_sharpness(decoded);
    let rgba = resized.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbaImage;

    #[test]
    fn portrait_thumbnail_preserves_hd_width_instead_of_crushing_to_76px() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(576, 1024));
        let resized = resize_thumbnail_preserving_sharpness(img);
        assert_eq!(resized.width(), 405);
        assert_eq!(resized.height(), 720);
    }

    #[test]
    fn landscape_and_small_thumbnails_never_upscale_or_over_shrink() {
        let hd = DynamicImage::ImageRgba8(RgbaImage::new(1280, 720));
        let resized_hd = resize_thumbnail_preserving_sharpness(hd);
        assert_eq!(resized_hd.width(), 720);
        assert_eq!(resized_hd.height(), 405);

        let medium = DynamicImage::ImageRgba8(RgbaImage::new(480, 360));
        let resized_medium = resize_thumbnail_preserving_sharpness(medium);
        assert_eq!(resized_medium.width(), 480);
        assert_eq!(resized_medium.height(), 360);
    }
}
