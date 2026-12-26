//! Pemuat dan cache thumbnail media asinkron murni Rust (`ureq` + `image` -> `egui::TextureHandle`).
//!
//! Seluruh unduhan & dekode gambar dijalankan pada thread worker Tokio tanpa memblokir
//! frame UI `egui`, dengan batas ukuran memori ketat (maksimal 64 tekstur tersimpan).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use egui::{pos2, ColorImage, Context, Rect, TextureFilter, TextureHandle, TextureOptions};

use crate::core::http::fetch_bytes_blocking;
use crate::ui::image_decode::decode_rgba_image;

const MAX_CACHED_TEXTURES: usize = 12;
const MAX_THUMBNAIL_BYTES: usize = 4 * 1024 * 1024;
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(12);
const THUMBNAIL_RETRY_COOLDOWN: Duration = Duration::from_secs(4);
const THUMBNAIL_MAX_RETRIES: u8 = 2;
/// Batas sisi terpanjang thumbnail tajam hemat memori (360 px):
/// potret 9:16 tetap `203×360` (> lebar kotak modal 166 px, super tajam tanpa buram) dan
/// lanskap 16:9 `360×203` (> 2× lebar kotak kartu 136 px), namun 4× lebih hemat RAM (`~285 KB` vs `1,11 MB`).
const THUMB_MAX_EDGE: u32 = 360;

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
    failed: HashMap<String, (Instant, u8)>,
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
            failed: HashMap::new(),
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
                    self.failed.remove(&url);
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
                    let prev_attempts = self.failed.get(&url).map_or(0, |(_, n)| *n);
                    self.failed
                        .insert(url, (Instant::now(), prev_attempts.saturating_add(1)));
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

        if self.in_flight.contains(trimmed) {
            return None;
        }

        if let Some((failed_at, attempts)) = self.failed.get(trimmed) {
            if *attempts > THUMBNAIL_MAX_RETRIES {
                return None;
            }
            let elapsed = failed_at.elapsed();
            if elapsed < THUMBNAIL_RETRY_COOLDOWN {
                ctx.request_repaint_after(THUMBNAIL_RETRY_COOLDOWN.saturating_sub(elapsed));
                return None;
            }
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

    /// Melepas tekstur thumbnail yang sudah tidak ditampilkan di layar (mis. setelah daftar dibersihkan).
    /// Mengembalikan `true` apabila ada tekstur yang dibuang agar loop UI memicu 1 frame flush.
    pub fn retain_urls(&mut self, keep: &HashSet<String>) -> bool {
        let before = self.textures.len();
        self.textures.retain(|url, _| keep.contains(url));
        self.order.retain(|url| keep.contains(url));
        self.failed.retain(|url, _| keep.contains(url));
        let evicted = self.textures.len() < before;
        if evicted {
            self.textures.shrink_to_fit();
            self.order.shrink_to_fit();
            self.failed.shrink_to_fit();
        }
        evicted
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
    let (width, height, rgba) = decode_rgba_image(&bytes, Some(THUMB_MAX_EDGE))?;
    Ok(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::image_decode::compute_thumbnail_dimensions;

    #[test]
    fn portrait_thumbnail_preserves_hd_width_instead_of_crushing_to_76px() {
        let (w, h) = compute_thumbnail_dimensions(576, 1024, THUMB_MAX_EDGE);
        assert_eq!(w, 203);
        assert_eq!(h, 360);
    }

    #[test]
    fn landscape_and_small_thumbnails_never_upscale_or_over_shrink() {
        assert_eq!(
            compute_thumbnail_dimensions(1280, 720, THUMB_MAX_EDGE),
            (360, 203)
        );
        assert_eq!(
            compute_thumbnail_dimensions(320, 240, THUMB_MAX_EDGE),
            (320, 240)
        );
    }

    #[tokio::test]
    #[ignore = "verifikasi langsung unduh & dekode thumbnail YouTube via WIC"]
    async fn live_verify_youtube_thumbnail_fetch_and_decode() {
        let raw = crate::core::engine::youtube_fast::fetch_youtube_metadata_fast(
            "kOsElFkZy1w",
            "https://youtu.be/kOsElFkZy1w",
            None,
        )
        .await
        .expect("youtube_fast wajib berhasil");
        let thumb_url = raw.thumbnail.expect("thumbnail URL wajib ada");
        eprintln!("THUMB URL: {thumb_url}");
        let img = fetch_and_decode_thumbnail(&thumb_url, None)
            .expect("fetch_and_decode_thumbnail wajib berhasil");
        eprintln!("DECODED THUMB: {}x{}", img.size[0], img.size[1]);
        assert!(img.size[0] > 0 && img.size[1] > 0);
    }
}
