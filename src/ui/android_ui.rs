//! Antarmuka pengguna khusus Android (`Simpan`) bergaya tenang & presisi:
//! - Latar belakang pola doodle gelap (`chat_wallpaper.zbin` 23 KB dari aplikasi `See`, di-tile
//!   mulus penuh tepi-ke-tepi, sekaligus mendukung mode Terang yang kontras penuh).
//! - Animasi orbit 7 kelopak gradien berputar di tengah layar saat kosong atau memeriksa tautan
//!   (porting 1:1 `render_ai_orbit` dari `See`, ketuk ikon untuk jeda/lanjut, 0% CPU saat tersembunyi).
//! - Bilah input mengambang di bawah layar dengan 4 tombol ikon bundar (Tempel cepat, Riwayat,
//!   Unduh Massal, Pengaturan) yang mengembang rapi saat diketik dan otomatis naik di atas keyboard.
//! - Kartu unduhan ringkas proporsional dengan target sentuh minimum 44x44 dp (memperbaiki bug
//!   kartu melar vertikal pada layar ponsel).

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

use egui::epaint::RectShape;
use egui::scroll_area::{ScrollBarVisibility, ScrollSource};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    pos2, vec2, Align, Align2, Area, Color32, ColorImage, Context, CornerRadius, FontId, Frame, Id,
    Key, LayerId, Layout, Margin, Order, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, TextEdit, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode, Ui,
};
use flate2::read::ZlibDecoder;

use crate::core::engine::audio::is_audio_preset;
use crate::core::formatters::{
    format_bytes, format_duration, format_eta, format_percent, format_speed,
};
use crate::core::models::{
    DownloadQualityPreset, DownloadStatus, DownloadTask, MediaKind, Platform,
};
use crate::core::platform::ParsedPlatformUrl;
use crate::ui::components::download_list::DownloadRowAction;
use crate::ui::components::save_bar::SaveBarAction;
use crate::ui::components::status_pills::PrefetchBadgeState;
use crate::ui::components::toolbar::{has_multiple_url_lines, ToolbarAction};
use crate::ui::icons::{paint_icon, paint_refresh_icon, IconKind};
use crate::ui::theme::{SimpanPalette, ThemeMode};
use crate::ui::thumbnails::{cover_uv_rect, ThumbnailCache};

/// Dimensi ubin latar belakang doodle 1-bit terkompresi zlib dari aplikasi `See`.
const WALLPAPER_W: usize = 380;
const WALLPAPER_H: usize = 690;
const WALLPAPER_ROW_BYTES: usize = WALLPAPER_W.div_ceil(8);
const WALLPAPER_RAW_LEN: usize = WALLPAPER_ROW_BYTES * WALLPAPER_H;

/// Data ubin pola doodle gelap (`chat_wallpaper.zbin`, 23 KB).
static WALLPAPER_ZBIN: &[u8] = include_bytes!("../../assets/chat_wallpaper.zbin");

/// Atlas 7 logo brand resmi resolusi tinggi (`448x64` RGBA, 7 slot `64x64`:
/// TikTok, YouTube, Facebook, Instagram, Threads, X, Pinterest).
static PLATFORM_LOGOS_PNG: &[u8] = include_bytes!("../../assets/platform_logos.png");
const PLATFORM_LOGO_SLOTS: usize = 7;

/// Ukuran buffer animasi orbit 7 kelopak (`186x186` px = 1.5x dari ukuran tampil `124x124` dp).
const ORBIT_TEX_DIM: usize = 186;
const ORBIT_DISPLAY_DP: f32 = 124.0;

/// Token warna terverifikasi WCAG AA (teks >= 4.5:1, batas kontrol >= 3.0:1) untuk Android.
#[derive(Debug, Clone, Copy)]
pub struct AndroidColors {
    pub canvas_bg: Color32,
    pub composer_bg: Color32,
    pub composer_border: Color32,
    pub composer_border_focus: Color32,
    pub chip_bg: Color32,
    pub chip_border: Color32,
    pub chip_fg: Color32,
    pub chip_active_bg: Color32,
    pub chip_active_border: Color32,
    pub chip_active_fg: Color32,
    pub circle_bg: Color32,
    pub circle_pressed: Color32,
    pub circle_active_ring: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub card_divider: Color32,
    pub badge_bg: Color32,
    pub badge_fg: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub placeholder: Color32,
    pub accent: Color32,
    pub accent_active: Color32,
    pub accent_fg: Color32,
    pub accent_text: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub progress_track: Color32,
}

impl AndroidColors {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self {
                canvas_bg: Color32::from_rgb(0x0B, 0x14, 0x1A),
                composer_bg: Color32::from_rgb(0x20, 0x1F, 0x21),
                composer_border: Color32::from_rgb(0x66, 0x65, 0x6C),
                composer_border_focus: Color32::from_rgb(0x78, 0x77, 0x80),
                chip_bg: Color32::from_rgb(0x16, 0x1A, 0x20),
                chip_border: Color32::from_rgb(0x5E, 0x65, 0x73),
                chip_fg: Color32::from_rgb(0xC6, 0xCD, 0xD6),
                chip_active_bg: Color32::from_rgb(0x20, 0x22, 0x3A),
                chip_active_border: Color32::from_rgb(0x7C, 0x66, 0xFF),
                chip_active_fg: Color32::WHITE,
                circle_bg: Color32::from_rgb(0x32, 0x31, 0x32),
                circle_pressed: Color32::from_rgb(0x48, 0x47, 0x49),
                circle_active_ring: Color32::from_rgb(0x00, 0xC1, 0xCD),
                card_bg: Color32::from_rgb(0x19, 0x1C, 0x22),
                card_border: Color32::from_rgb(0x6E, 0x74, 0x80),
                card_divider: Color32::from_rgb(0x2E, 0x33, 0x3E),
                badge_bg: Color32::from_rgb(0x27, 0x2C, 0x36),
                badge_fg: Color32::from_rgb(0xE2, 0xE6, 0xED),
                text_primary: Color32::from_rgb(0xF3, 0xF1, 0xEC),
                text_secondary: Color32::from_rgb(0xAE, 0xB6, 0xBE),
                placeholder: Color32::from_rgb(0xA8, 0xA6, 0xA1),
                accent: Color32::from_rgb(0x00, 0xC1, 0xCD),
                accent_active: Color32::from_rgb(0x00, 0xA5, 0xB0),
                accent_fg: Color32::from_rgb(0x07, 0x15, 0x18),
                accent_text: Color32::from_rgb(0x00, 0xD4, 0xE0),
                success: Color32::from_rgb(0x4A, 0xDE, 0x80),
                success_soft: Color32::from_rgba_unmultiplied(0x4A, 0xDE, 0x80, 42),
                danger: Color32::from_rgb(0xFB, 0x71, 0x85),
                danger_soft: Color32::from_rgba_unmultiplied(0xFB, 0x71, 0x85, 42),
                progress_track: Color32::from_rgb(0x2D, 0x33, 0x3F),
            },
            ThemeMode::Light => Self {
                canvas_bg: Color32::from_rgb(0xEC, 0xE5, 0xDD),
                composer_bg: Color32::WHITE,
                composer_border: Color32::from_rgb(0x71, 0x71, 0x7A),
                composer_border_focus: Color32::from_rgb(0x00, 0x7A, 0x82),
                chip_bg: Color32::WHITE,
                chip_border: Color32::from_rgb(0x71, 0x71, 0x7A),
                chip_fg: Color32::from_rgb(0x27, 0x27, 0x2A),
                chip_active_bg: Color32::from_rgb(0xE2, 0xF4, 0xF6),
                chip_active_border: Color32::from_rgb(0x00, 0x7A, 0x82),
                chip_active_fg: Color32::from_rgb(0x00, 0x5A, 0x60),
                circle_bg: Color32::from_rgb(0xE8, 0xE6, 0xE1),
                circle_pressed: Color32::from_rgb(0xD6, 0xD3, 0xCD),
                circle_active_ring: Color32::from_rgb(0x00, 0x7A, 0x82),
                card_bg: Color32::WHITE,
                card_border: Color32::from_rgb(0x71, 0x71, 0x7A),
                card_divider: Color32::from_rgb(0xE4, 0xE4, 0xE7),
                badge_bg: Color32::from_rgb(0xF1, 0xF3, 0xF5),
                badge_fg: Color32::from_rgb(0x27, 0x27, 0x2A),
                text_primary: Color32::from_rgb(0x18, 0x18, 0x1B),
                text_secondary: Color32::from_rgb(0x4B, 0x4E, 0x57),
                placeholder: Color32::from_rgb(0x52, 0x52, 0x5B),
                accent: Color32::from_rgb(0x00, 0x7A, 0x82),
                accent_active: Color32::from_rgb(0x00, 0x62, 0x69),
                accent_fg: Color32::WHITE,
                accent_text: Color32::from_rgb(0x00, 0x7A, 0x82),
                success: Color32::from_rgb(0x15, 0x80, 0x3D),
                success_soft: Color32::from_rgb(0xDC, 0xFC, 0xE7),
                danger: Color32::from_rgb(0xC8, 0x1E, 0x26),
                danger_soft: Color32::from_rgb(0xFE, 0xE2, 0xE2),
                progress_track: Color32::from_rgb(0xE4, 0xE4, 0xE7),
            },
        }
    }
}

/// Warna latar kanvas Android untuk clear framebuffer awal sebelum lapisan wallpaper digambar.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_canvas_rgb(mode: ThemeMode) -> [u8; 3] {
    let c = AndroidColors::for_mode(mode).canvas_bg;
    [c.r(), c.g(), c.b()]
}

/// State visual & tekstur ringan khusus layar Android (disimpan di `SimpanApp`).
pub struct AndroidVisualState {
    wallpaper_tex: Option<TextureHandle>,
    wallpaper_theme: Option<ThemeMode>,
    platform_logos_tex: Option<TextureHandle>,
    orbit_tex: Option<TextureHandle>,
    orbit_pixels: Vec<Color32>,
    orbit_started_at: Instant,
    orbit_paused: bool,
    orbit_paused_secs: f64,
    url_input_id: Option<Id>,
    selected_platform: Option<Platform>,
    edge_dock_open: bool,
    edge_dock_progress: f32,
    edge_dock_last_tick: Instant,
    edge_dock_dragging: bool,
}

impl Default for AndroidVisualState {
    fn default() -> Self {
        Self {
            wallpaper_tex: None,
            wallpaper_theme: None,
            platform_logos_tex: None,
            orbit_tex: None,
            orbit_pixels: Vec::new(),
            orbit_started_at: Instant::now(),
            orbit_paused: false,
            orbit_paused_secs: 0.0,
            url_input_id: None,
            selected_platform: None,
            edge_dock_open: false,
            edge_dock_progress: 0.0,
            edge_dock_last_tick: Instant::now(),
            edge_dock_dragging: false,
        }
    }
}

impl AndroidVisualState {
    /// Menutup bilah geser tepi kanan jika sedang terbuka (dipakai tombol Back Android).
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn dismiss_top_menu(&mut self) -> bool {
        if self.edge_dock_open || self.edge_dock_progress > 0.05 {
            self.edge_dock_open = false;
            self.edge_dock_dragging = false;
            true
        } else {
            false
        }
    }

    /// Melepas buffer tekstur sementara orbit saat aplikasi sedang diam di latar belakang.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn trim_idle_buffers(&mut self) {
        self.orbit_pixels = Vec::new();
    }

    fn ensure_wallpaper(&mut self, ctx: &Context, mode: ThemeMode) -> &TextureHandle {
        if self.wallpaper_tex.is_none() || self.wallpaper_theme != Some(mode) {
            let img = decode_doodle_wallpaper(mode);
            let opts = TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: TextureWrapMode::Repeat,
                mipmap_mode: None,
            };
            self.wallpaper_tex = Some(ctx.load_texture("simpan_android_doodle_wp", img, opts));
            self.wallpaper_theme = Some(mode);
        }
        self.wallpaper_tex
            .as_ref()
            .expect("tekstur wallpaper selalu terinisialisasi")
    }

    fn ensure_platform_logos(&mut self, ctx: &Context) -> egui::TextureId {
        if self.platform_logos_tex.is_none() {
            let img = decode_platform_logos_atlas();
            let opts = TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: TextureWrapMode::ClampToEdge,
                mipmap_mode: Some(TextureFilter::Linear),
            };
            self.platform_logos_tex =
                Some(ctx.load_texture("simpan_android_platform_logos", img, opts));
        }
        self.platform_logos_tex
            .as_ref()
            .expect("atlas logo platform selalu terinisialisasi")
            .id()
    }

    fn current_orbit_time(&self) -> f32 {
        if self.orbit_paused {
            self.orbit_paused_secs as f32
        } else {
            self.orbit_started_at.elapsed().as_secs_f64() as f32
        }
    }

    fn toggle_orbit_pause(&mut self) {
        if self.orbit_paused {
            let resumed_offset = Duration::from_secs_f64(self.orbit_paused_secs.max(0.0));
            self.orbit_started_at = Instant::now()
                .checked_sub(resumed_offset)
                .unwrap_or_else(Instant::now);
            self.orbit_paused = false;
        } else {
            self.orbit_paused_secs = self.orbit_started_at.elapsed().as_secs_f64();
            self.orbit_paused = true;
        }
    }

    fn update_and_get_orbit(&mut self, ctx: &Context, busy: bool) -> &TextureHandle {
        let should_rerender = self.orbit_tex.is_none() || !self.orbit_paused;

        if should_rerender {
            let t_sec = self.current_orbit_time();
            if self.orbit_pixels.len() != ORBIT_TEX_DIM * ORBIT_TEX_DIM {
                self.orbit_pixels = vec![Color32::TRANSPARENT; ORBIT_TEX_DIM * ORBIT_TEX_DIM];
            }
            render_orbit_pixels(t_sec, busy, &mut self.orbit_pixels);
            let img = ColorImage {
                size: [ORBIT_TEX_DIM, ORBIT_TEX_DIM],
                source_size: vec2(ORBIT_TEX_DIM as f32, ORBIT_TEX_DIM as f32),
                pixels: self.orbit_pixels.clone(),
            };
            let opts = TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: TextureWrapMode::ClampToEdge,
                mipmap_mode: None,
            };
            if let Some(handle) = self.orbit_tex.as_mut() {
                handle.set(img, opts);
            } else {
                self.orbit_tex = Some(ctx.load_texture("simpan_android_orbit", img, opts));
            }
        }

        if !self.orbit_paused {
            // Minta repaint sinkron dengan hardware VSync (AChoreographer) tanpa jeda buatan
            ctx.request_repaint();
        }

        self.orbit_tex
            .as_ref()
            .expect("tekstur orbit selalu terinisialisasi")
    }
}

/// Mendekode ubin pola doodle 1-bit (`chat_wallpaper.zbin`) dari aplikasi `See` menjadi
/// `ColorImage` 380x690 halus (filter antialias 5-tap persis `See`) untuk mode Gelap maupun Terang.
pub fn decode_doodle_wallpaper(mode: ThemeMode) -> ColorImage {
    let base_rgb: [u8; 3] = match mode {
        ThemeMode::Dark => [11, 20, 26],
        ThemeMode::Light => [236, 229, 221],
    };

    let mut bits = Vec::with_capacity(WALLPAPER_RAW_LEN);
    let mut decoder = ZlibDecoder::new(WALLPAPER_ZBIN);
    let decoded_ok = decoder.read_to_end(&mut bits).is_ok() && bits.len() >= WALLPAPER_RAW_LEN;

    let mut pixels =
        vec![Color32::from_rgb(base_rgb[0], base_rgb[1], base_rgb[2]); WALLPAPER_W * WALLPAPER_H];
    if !decoded_ok {
        return ColorImage {
            size: [WALLPAPER_W, WALLPAPER_H],
            source_size: vec2(WALLPAPER_W as f32, WALLPAPER_H as f32),
            pixels,
        };
    }

    let bit =
        |x: usize, y: usize| -> u8 { (bits[y * WALLPAPER_ROW_BYTES + (x >> 3)] >> (x & 7)) & 1 };
    for y in 0..WALLPAPER_H {
        let ym = y.saturating_sub(1);
        let yp = (y + 1).min(WALLPAPER_H - 1);
        let row = y * WALLPAPER_W;
        for x in 0..WALLPAPER_W {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(WALLPAPER_W - 1);
            let cov = (bit(x, y) << 2) + bit(xm, y) + bit(xp, y) + bit(x, ym) + bit(x, yp);
            pixels[row + x] = match mode {
                ThemeMode::Dark => {
                    let d = ((cov as u16 * 15 + 4) >> 3) as u8;
                    Color32::from_rgb(base_rgb[0] + d, base_rgb[1] + d, base_rgb[2] + d)
                }
                ThemeMode::Light => {
                    let d = ((cov as u16 * 14 + 4) >> 3) as u8;
                    Color32::from_rgb(
                        base_rgb[0].saturating_sub(d),
                        base_rgb[1].saturating_sub(d),
                        base_rgb[2].saturating_sub(d),
                    )
                }
            };
        }
    }

    ColorImage {
        size: [WALLPAPER_W, WALLPAPER_H],
        source_size: vec2(WALLPAPER_W as f32, WALLPAPER_H as f32),
        pixels,
    }
}

/// Gradien 4-titik khas orbit 7 kelopak `See` (`#4B8DFF` -> `#7C66FF` -> `#C452FF` -> `#F55CE8`).
#[inline]
fn sample_see_orbit_gradient(t: f32) -> (u8, u8, u8) {
    let t = t.clamp(0.0, 1.0);
    let (r0, g0, b0, r1, g1, b1, f) = if t < 0.36 {
        (
            75.0_f32,
            141.0_f32,
            255.0_f32,
            124.0_f32,
            102.0_f32,
            255.0_f32,
            t / 0.36,
        )
    } else if t < 0.70 {
        (124.0, 102.0, 255.0, 196.0, 82.0, 255.0, (t - 0.36) / 0.34)
    } else {
        (196.0, 82.0, 255.0, 245.0, 92.0, 232.0, (t - 0.70) / 0.30)
    };
    (
        (r0 + (r1 - r0) * f + 0.5) as u8,
        (g0 + (g1 - g0) * f + 0.5) as u8,
        (b0 + (b1 - b0) * f + 0.5) as u8,
    )
}

/// Merender 1 frame animasi orbit 7 kelopak SDF anti-aliased identik 1:1 dengan `See`
/// (`idle`: putaran tenang 26 deg/dtk + gelombang halus; `busy`: kejaran komet cepat 210 deg/dtk).
pub fn render_orbit_pixels(t_sec: f32, busy: bool, out: &mut [Color32]) {
    const N: usize = ORBIT_TEX_DIM;
    const S: f32 = 1.5;
    const C: f32 = 62.0 * S;
    const DEG: f32 = std::f32::consts::PI / 180.0;
    const STEP: f32 = std::f32::consts::TAU / 7.0;

    if out.len() < N * N {
        return;
    }
    out[..N * N].fill(Color32::TRANSPARENT);

    let spin = t_sec * (if busy { 210.0 } else { 26.0 }) * DEG;
    let cycle = t_sec * 72.0 * DEG;
    let sweep = t_sec * (if busy { 480.0 } else { 108.0 }) * DEG;
    let grad_ang = (t_sec * (if busy { 260.0 } else { 72.0 }) + 90.0) * DEG;
    let gx = grad_ang.sin();
    let gy = -grad_ang.cos();
    let inv_span = 1.0 / (N as f32 * (gx.abs() + gy.abs()).max(1.0));

    let s_pos = cycle.sin().max(0.0);
    let burst_env = s_pos * s_pos * s_pos * s_pos;
    let breathe = if busy { (t_sec * 5.2).sin() } else { 0.0 };

    for i in 0..7 {
        let offset = i as f32 * STEP;
        let theta = spin + offset;
        let (dip, petal_alpha) = if busy {
            let behind = (sweep - offset).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            let lead = 1.0 - behind;
            let tail_alpha = 0.14 + 0.86 * (lead * lead);
            (lead * lead, tail_alpha)
        } else {
            let wave_focus = 0.5 + 0.5 * (sweep - offset).cos();
            (burst_env * wave_focus * wave_focus, 1.0)
        };

        let orbit_r = (33.5
            + if busy {
                2.0 * breathe + 2.2 * dip
            } else {
                3.2 * dip
            })
            * S;
        let a = (15.2 + if busy { 2.6 * dip } else { 2.4 * dip }) * S;
        let b = (8.8 - if busy { 2.4 * (1.0 - dip) } else { 6.0 * dip }) * S;
        let inv_a = 1.0 / a;
        let inv_b = 1.0 / b;

        let phi = theta - 40.0 * DEG;
        let cx = C + orbit_r * theta.cos();
        let cy = C + orbit_r * theta.sin();
        let ux = phi.cos();
        let uy = phi.sin();
        let vx = -uy;
        let vy = ux;

        let ext_x = (a * ux * a * ux + b * vx * b * vx).sqrt() + 1.5;
        let ext_y = (a * uy * a * uy + b * vy * b * vy).sqrt() + 1.5;
        let x0 = ((cx - ext_x).floor() as isize).clamp(0, (N - 1) as isize) as usize;
        let x1 = ((cx + ext_x).ceil() as isize).clamp(0, (N - 1) as isize) as usize;
        let y0 = ((cy - ext_y).floor() as isize).clamp(0, (N - 1) as isize) as usize;
        let y1 = ((cy + ext_y).ceil() as isize).clamp(0, (N - 1) as isize) as usize;

        let alpha_scale = petal_alpha * 255.0;
        let start_dx = x0 as f32 + 0.5 - cx;
        let start_gx = (x0 as f32 + 0.5 - C) * gx;

        for py in y0..=y1 {
            let dy = py as f32 + 0.5 - cy;
            let gy_term = (py as f32 + 0.5 - C) * gy;
            let row = py * N;
            let mut rx = start_dx * ux + dy * uy;
            let mut ry = start_dx * vx + dy * vy;
            let mut gx_term = start_gx;
            for px in x0..=x1 {
                let nx = rx * inv_a;
                let ny = ry * inv_b;
                let d2 = nx * nx + ny * ny;
                if d2 <= 1.35 {
                    let d = d2.sqrt();
                    let gx_n = nx * inv_a;
                    let gy_n = ny * inv_b;
                    let grad_len = (gx_n * gx_n + gy_n * gy_n).sqrt().max(1e-4);
                    let signed_px = (1.0 - d) / grad_len;
                    let alpha = (signed_px + 0.5).clamp(0.0, 1.0);
                    if alpha > 0.002 {
                        let gt = 0.5 + (gx_term + gy_term) * inv_span;
                        let (r, g, bl) = sample_see_orbit_gradient(gt);
                        let a8 = (alpha * alpha_scale + 0.5) as u8;
                        let dst = &mut out[row + px];
                        if a8 >= dst.a() {
                            *dst = Color32::from_rgba_unmultiplied(r, g, bl, a8);
                        }
                    }
                }
                rx += ux;
                ry += vx;
                gx_term += gx;
            }
        }
    }
}

/// Properti antarmuka utama Android yang diteruskan dari `SimpanApp::render_ui`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub struct AndroidStageProps<'a> {
    pub palette: &'a SimpanPalette,
    pub theme_mode: ThemeMode,
    pub safe_insets: [f32; 4],
    pub url_text: &'a mut String,
    pub url_error: Option<&'a str>,
    pub is_inspecting: bool,
    pub finished_count: usize,
    pub history_open: bool,
    pub modal_blocking_orbit: bool,
    pub live_detected: Option<&'a ParsedPlatformUrl>,
    pub prefetch_state: PrefetchBadgeState,
    pub playlist_preview_count: Option<usize>,
    pub tasks: &'a [DownloadTask],
    pub postprocessors: &'a HashMap<String, String>,
    pub thumbnails: &'a mut ThumbnailCache,
    pub proxy_url: Option<&'a str>,
    pub runtime: &'a tokio::runtime::Handle,
}

/// Gabungan hasil aksi antarmuka utama Android pada satu frame.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub struct AndroidStageOutput {
    pub toolbar_action: ToolbarAction,
    pub row_action: DownloadRowAction,
    pub save_bar_action: SaveBarAction,
}

const ANDROID_REOPEN_IME_KEY: &str = "simpan_android_reopen_ime";

/// Mengambil dan mereset permintaan buka-ulang keyboard saat input teks diketuk ulang di Android.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn take_android_reopen_ime_request(ctx: &Context) -> bool {
    ctx.data_mut(|d| {
        let id = Id::new(ANDROID_REOPEN_IME_KEY);
        let requested = d.get_temp::<bool>(id).unwrap_or(false);
        if requested {
            d.insert_temp(id, false);
        }
        requested
    })
}

/// Status internal mesin scroll kinetik eksponensial 60 FPS khusus sentuhan Android.
#[derive(Clone, Copy)]
struct SmoothScrollState {
    offset: f32,
    vel: f32,
    max_offset: f32,
    viewport_rect: Rect,
    tracking_press: bool,
    dragging: bool,
    start_pos: Pos2,
    last_pos: Pos2,
    last_move_time: f64,
    last_frame_time: f64,
    indicator_alpha: f32,
    indicator_hold_until: f64,
}

impl Default for SmoothScrollState {
    fn default() -> Self {
        Self {
            offset: 0.0,
            vel: 0.0,
            max_offset: 0.0,
            viewport_rect: Rect::NOTHING,
            tracking_press: false,
            dragging: false,
            start_pos: Pos2::ZERO,
            last_pos: Pos2::ZERO,
            last_move_time: 0.0,
            last_frame_time: 0.0,
            indicator_alpha: 0.0,
            indicator_hold_until: 0.0,
        }
    }
}

/// Melangkahkan fisika luncuran eksponensial halus (mirip Android OverScroller / iOS)
/// satu frame `dt` tanpa rem mendadak linear.
pub fn step_kinetic_scroll(offset: f32, vel: f32, max_offset: f32, dt_secs: f32) -> (f32, f32) {
    if vel.abs() < 12.0 || max_offset <= 0.0 {
        return (offset.clamp(0.0, max_offset.max(0.0)), 0.0);
    }
    const DECEL_RATE: f32 = 3.4;
    let dt = dt_secs.clamp(0.001, 0.05);
    let decay = (-dt * DECEL_RATE).exp();
    let delta = vel * (1.0 - decay) / DECEL_RATE;
    let next = (offset + delta).clamp(0.0, max_offset);
    if (next <= 0.0 && vel < 0.0) || (next >= max_offset && vel > 0.0) {
        (next, 0.0)
    } else {
        let next_vel = vel * decay;
        if next_vel.abs() < 12.0 {
            (next, 0.0)
        } else {
            (next, next_vel)
        }
    }
}

fn update_smooth_scroll_physics(
    ctx: &Context,
    layer_id: LayerId,
    state: &mut SmoothScrollState,
    is_vertical: bool,
) {
    let (now, dt, pressed, down, press_origin, cur_pos) = ctx.input(|i| {
        let p = &i.pointer;
        (
            i.time,
            i.stable_dt.clamp(0.001, 0.05),
            p.any_pressed(),
            p.primary_down(),
            p.press_origin().or_else(|| p.latest_pos()),
            p.latest_pos().or_else(|| p.interact_pos()),
        )
    });

    // Jika kontainer sempat tidak aktif > 0,35 detik, bersihkan status drag & inersia lama
    if state.last_frame_time > 0.0 && (now - state.last_frame_time) > 0.35 {
        state.tracking_press = false;
        state.dragging = false;
        state.vel = 0.0;
        state.indicator_alpha = 0.0;
    }
    state.last_frame_time = now;

    if pressed {
        if let Some(origin) = press_origin {
            let on_top_layer = ctx.layer_id_at(origin).is_none_or(|top| top == layer_id);
            if on_top_layer && state.viewport_rect.contains(origin) {
                // Tangkap luncuran inersia seketika saat jari menyentuh layar
                state.vel = 0.0;
                state.tracking_press = true;
                state.dragging = false;
                state.start_pos = origin;
                state.last_pos = origin;
                state.last_move_time = now;
            }
        }
    }

    if state.tracking_press && down {
        if let Some(pos) = cur_pos {
            let total = pos - state.start_pos;
            let step_vec = pos - state.last_pos;
            let (primary_total, cross_total, step) = if is_vertical {
                (total.y, total.x, step_vec.y)
            } else {
                (total.x, total.y, step_vec.x)
            };

            if !state.dragging {
                if primary_total.abs() >= 6.5 && primary_total.abs() >= cross_total.abs() * 0.95 {
                    state.dragging = true;
                } else if cross_total.abs() >= 8.0 && cross_total.abs() > primary_total.abs() * 1.25
                {
                    // Lepas pelacakan agar scroll sumbu silang (nested horizontal/vertikal) mulus
                    state.tracking_press = false;
                }
            }

            if state.dragging {
                state.offset = (state.offset - step).clamp(0.0, state.max_offset);
                if step.abs() > 0.05 {
                    let inst_vel = (-step / dt).clamp(-3800.0, 3800.0);
                    state.vel = state.vel * 0.45 + inst_vel * 0.55;
                    state.last_move_time = now;
                } else if now - state.last_move_time > 0.055 {
                    state.vel *= 0.35;
                }
                state.indicator_hold_until = now + 0.45;
                ctx.request_repaint();
            }

            state.last_pos = pos;
        }
    } else if state.tracking_press && !down {
        state.tracking_press = false;
        if state.dragging {
            state.dragging = false;
            if (now - state.last_move_time) > 0.085 || state.vel.abs() < 65.0 {
                state.vel = 0.0;
            } else {
                state.indicator_hold_until = now + 0.55;
                ctx.request_repaint();
            }
        }
    }

    if !state.dragging && state.vel.abs() > 0.0 {
        let (next_offset, next_vel) =
            step_kinetic_scroll(state.offset, state.vel, state.max_offset, dt);
        state.offset = next_offset;
        state.vel = next_vel;
        if state.vel.abs() > 0.0 {
            state.indicator_hold_until = now + 0.45;
            ctx.request_repaint();
        }
    }

    let want_indicator = is_vertical
        && state.max_offset > 1.0
        && (state.dragging || state.vel.abs() > 0.0 || now < state.indicator_hold_until);
    let target_alpha = if want_indicator { 1.0 } else { 0.0 };
    let alpha_diff = target_alpha - state.indicator_alpha;
    if alpha_diff.abs() <= 0.01 {
        state.indicator_alpha = target_alpha;
    } else {
        let rate = if want_indicator { 16.0 } else { 9.0 };
        state.indicator_alpha =
            (state.indicator_alpha + alpha_diff * (1.0 - (-dt * rate).exp())).clamp(0.0, 1.0);
        ctx.request_repaint();
    }
}

/// Kontainer gulir vertikal modern khusus Android: 1:1 mengikuti jari di atas tombol/kartu,
/// momentum kinetik eksponensial 60 FPS tanpa rem kaku, dan indikator pil tipis 3 dp yang
/// memudar otomatis tanpa rel scrollbar desktop jadul.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_smooth_scroll_vertical<R>(
    ui: &mut Ui,
    id_salt: &str,
    max_height: Option<f32>,
    auto_shrink: [bool; 2],
    opaque_bg: Option<Color32>,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let state_id = ui.make_persistent_id(format!("{id_salt}_smooth_v"));
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<SmoothScrollState>(state_id))
        .unwrap_or_default();

    update_smooth_scroll_physics(ui.ctx(), ui.layer_id(), &mut state, true);

    let mut area = ScrollArea::vertical()
        .id_salt(id_salt)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource {
            scroll_bar: false,
            drag: false,
            mouse_wheel: true,
        })
        .auto_shrink(auto_shrink)
        .vertical_scroll_offset(state.offset);
    if let Some(mh) = max_height {
        area = area.max_height(mh);
    }

    let out = area.show(ui, |ui| {
        if let Some(bg) = opaque_bg {
            // Kunci clip rect tepat ke lebar konten dan emit quad 4-vertex/6-indeks tanpa
            // feathering (+4 dp di luar clip) agar `last_opaque_quad_covering_region` selalu
            // cocok 100% meski kotak kotor diberi bantalan +-2 px, melewati wallpaper/scrim/sheet.
            let clip = ui.clip_rect();
            let max_r = ui.max_rect();
            let inner_clip = Rect::from_min_max(
                pos2(max_r.min.x.max(clip.min.x), clip.min.y),
                pos2(max_r.max.x.min(clip.max.x), clip.max.y),
            );
            ui.set_clip_rect(inner_clip);
            let r = inner_clip.expand(4.0);
            let m = egui::epaint::Mesh {
                vertices: vec![
                    egui::epaint::Vertex {
                        pos: r.left_top(),
                        uv: pos2(0.0, 0.0),
                        color: bg,
                    },
                    egui::epaint::Vertex {
                        pos: r.right_top(),
                        uv: pos2(0.0, 0.0),
                        color: bg,
                    },
                    egui::epaint::Vertex {
                        pos: r.left_bottom(),
                        uv: pos2(0.0, 0.0),
                        color: bg,
                    },
                    egui::epaint::Vertex {
                        pos: r.right_bottom(),
                        uv: pos2(0.0, 0.0),
                        color: bg,
                    },
                ],
                indices: vec![0, 1, 2, 1, 3, 2],
                ..Default::default()
            };
            ui.painter().add(egui::Shape::mesh(m));
        }
        add_contents(ui)
    });
    let viewport_h = out.inner_rect.height().max(1.0);
    let content_h = out.content_size.y.max(viewport_h);
    state.viewport_rect = out.inner_rect;
    state.max_offset = (content_h - viewport_h).max(0.0);
    state.offset = out.state.offset.y.clamp(0.0, state.max_offset);

    // Gambar indikator gulir pil tipis modern 3 dp di clip rect terisolasi agar pergerakan pil
    // tidak pernah menodai primitif bingkai Bottom Sheet induk.
    if state.max_offset > 1.0 && state.indicator_alpha > 0.02 {
        let track_pad = 6.0_f32;
        let track_top = out.inner_rect.top() + track_pad;
        let track_h = (viewport_h - track_pad * 2.0).max(24.0);
        let thumb_h = ((viewport_h / content_h) * track_h).clamp(28.0, track_h);
        let frac = (state.offset / state.max_offset).clamp(0.0, 1.0);
        let thumb_y = track_top + (track_h - thumb_h) * frac;
        let pill_rect = Rect::from_min_size(
            pos2(out.inner_rect.right() - 5.5, thumb_y),
            vec2(3.0, thumb_h),
        );
        let pill_clip = Rect::from_min_max(
            pos2(out.inner_rect.right() - 8.0, out.inner_rect.top()),
            pos2(out.inner_rect.right(), out.inner_rect.bottom()),
        );
        let alpha = (118.0 * state.indicator_alpha).round() as u8;
        ui.painter().with_clip_rect(pill_clip).rect_filled(
            pill_rect,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(0xC8, 0xD1, 0xE0, alpha),
        );
    }

    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
    out.inner
}

/// Kontainer gulir horizontal modern khusus Android (chip platform, kecepatan, bahasa subtitle):
/// mengunci sumbu horizontal dengan momentum kinetik eksponensial 60 FPS tanpa bentrok scroll vertikal.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_smooth_scroll_horizontal<R>(
    ui: &mut Ui,
    id_salt: &str,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let state_id = ui.make_persistent_id(format!("{id_salt}_smooth_h"));
    let mut state = ui
        .ctx()
        .data_mut(|d| d.get_temp::<SmoothScrollState>(state_id))
        .unwrap_or_default();

    update_smooth_scroll_physics(ui.ctx(), ui.layer_id(), &mut state, false);

    let out = ScrollArea::horizontal()
        .id_salt(id_salt)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .scroll_source(ScrollSource {
            scroll_bar: false,
            drag: false,
            mouse_wheel: true,
        })
        .horizontal_scroll_offset(state.offset)
        .show(ui, add_contents);

    let viewport_w = out.inner_rect.width().max(1.0);
    let content_w = out.content_size.x.max(viewport_w);
    state.viewport_rect = out.inner_rect;
    state.max_offset = (content_w - viewport_w).max(0.0);
    state.offset = out.state.offset.x.clamp(0.0, state.max_offset);

    ui.ctx().data_mut(|d| d.insert_temp(state_id, state));
    out.inner
}

/// Membaca tinggi inset bawah Android terakhir (navigasi sistem atau keyboard IME)
/// agar seluruh Bottom Sheet modal selalu terangkat rapi tepat di atas navigasi/Gboard.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn android_safe_bottom(ctx: &Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(Id::new("simpan_android_safe_bottom")))
        .unwrap_or(24.0)
}

/// Merender seluruh layar utama Android: latar doodle penuh, stage tengah (orbit berputar
/// atau daftar kartu unduhan ringkas), dan bilah input mengambang di bagian bawah.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn show_android_stage(
    ctx: &Context,
    visual: &mut AndroidVisualState,
    props: AndroidStageProps<'_>,
) -> AndroidStageOutput {
    let colors = AndroidColors::for_mode(props.theme_mode);
    let [safe_top, safe_bottom, safe_left, safe_right] = props.safe_insets;
    ctx.data_mut(|d| d.insert_temp(Id::new("simpan_android_safe_bottom"), safe_bottom));
    let screen = ctx.content_rect();

    // 1. Lapisan 0: Latar belakang pola doodle tepi-ke-tepi (persis aplikasi `See`)
    let wp_id = visual.ensure_wallpaper(ctx, props.theme_mode).id();
    let uv = Rect::from_min_max(
        pos2(0.0, 0.0),
        pos2(
            (screen.width() / WALLPAPER_W as f32).max(0.01),
            (screen.height() / WALLPAPER_H as f32).max(0.01),
        ),
    );
    ctx.layer_painter(LayerId::background())
        .add(egui::Shape::Rect(
            RectShape::filled(screen, CornerRadius::ZERO, Color32::WHITE).with_texture(wp_id, uv),
        ));

    if props.modal_blocking_orbit
        || (visual.edge_dock_open && ctx.input(|i| i.key_pressed(Key::Escape)))
    {
        visual.edge_dock_open = false;
        visual.edge_dock_dragging = false;
        if props.modal_blocking_orbit {
            visual.edge_dock_progress = 0.0;
        }
    }

    let pad_l = (12.0 + safe_left).round().clamp(10.0, 64.0) as i8;
    let pad_r = (12.0 + safe_right).round().clamp(10.0, 64.0) as i8;

    let mut toolbar_action = ToolbarAction::None;
    let mut row_action = DownloadRowAction::None;
    let mut save_bar_action = SaveBarAction::None;

    // 2. Panel bawah mengambang: Banner error / status + Chip Platform + Kartu Input Bersih
    //    Menggunakan `add_space(safe_bottom + 14.0)` (f32 tanpa clamp 96 dp!) agar saat keyboard
    //    lunak Android terbuka, bilah input naik mulus tepat di atas keyboard tanpa pernah tertutup.
    let bottom_panel_resp = egui::TopBottomPanel::bottom("simpan_android_bottom_composer")
        .frame(Frame::NONE.fill(Color32::TRANSPARENT).inner_margin(Margin {
            left: pad_l,
            right: pad_r,
            top: 4,
            bottom: 0,
        }))
        .show_separator_line(false)
        .show(ctx, |ui| {
            let panel_w = (screen.width() - f32::from(pad_l) - f32::from(pad_r)).max(200.0);
            ui.set_width(panel_w);
            ui.set_max_width(panel_w);
            ui.spacing_mut().item_spacing.y = 8.0;

            // Banner kesalahan (jika ada) mengambang rapi di atas bilah input
            if let Some(err_text) = props.url_error {
                show_android_error_banner(ui, &colors, panel_w, err_text, &mut toolbar_action);
            }

            // Indikator loading jelas saat memeriksa tautan sementara daftar unduhan sedang tampil
            if props.is_inspecting && !props.tasks.is_empty() {
                show_android_loading_banner(ui, &colors);
            }

            // Bilah Composer utama selalu terbuka tetap (bersih: input + Tempel + Unduh)
            show_persistent_composer(
                ui,
                &colors,
                visual,
                props.url_text,
                props.is_inspecting,
                props.live_detected,
                props.prefetch_state,
                props.playlist_preview_count,
                &mut toolbar_action,
            );

            // Jarak aman bawah dinamis (navigasi sistem ATAU tinggi keyboard Android penuh)
            let bottom_clearance = (safe_bottom + 14.0).max(20.0);
            ui.add_space(bottom_clearance);
        });

    let composer_top_y = bottom_panel_resp.response.rect.top();

    // 3. Stage tengah: Orbit 7 kelopak berputar (saat kosong) ATAU Daftar Kartu Unduhan ringkas
    let top_inset_pad = (safe_top + 8.0).round().clamp(12.0, 96.0) as i8;
    egui::CentralPanel::default()
        .frame(Frame::NONE.fill(Color32::TRANSPARENT).inner_margin(Margin {
            left: pad_l,
            right: pad_r,
            top: top_inset_pad,
            bottom: 4,
        }))
        .show(ctx, |ui| {
            if props.tasks.is_empty() {
                show_android_empty_orbit_stage(
                    ui,
                    ctx,
                    visual,
                    &colors,
                    props.is_inspecting,
                    props.modal_blocking_orbit || visual.edge_dock_open,
                );
            } else {
                show_android_downloads_stage(
                    ui,
                    &colors,
                    props.palette,
                    props.tasks,
                    props.finished_count,
                    &mut visual.selected_platform,
                    props.postprocessors,
                    props.thumbnails,
                    props.proxy_url,
                    props.runtime,
                    &mut row_action,
                    &mut toolbar_action,
                    &mut save_bar_action,
                );
            }
        });

    // 4. Bilah geser tepi kanan bergaya `See` (pegangan tipis saat tertutup, meluncur keluar
    //    menampilkan kapsul vertikal Riwayat, Unduh massal, dan Pengaturan, serta tombol
    //    Bersihkan terpisah di atasnya saat ada unduhan selesai).
    if !props.modal_blocking_orbit {
        show_android_right_edge_dock(
            ctx,
            screen,
            safe_top,
            safe_right,
            composer_top_y,
            &colors,
            visual,
            props.history_open,
            props.finished_count,
            &mut toolbar_action,
        );
    }

    AndroidStageOutput {
        toolbar_action,
        row_action,
        save_bar_action,
    }
}

/// Bilah geser tepi kanan bergaya `See`:
/// - Tertutup: pegangan pil vertikal tipis transparan di tepi kanan di atas chip platform.
/// - Digeser ke kiri (atau diketuk): kapsul mengambang gelap meluncur halus 60 FPS berisi
///   `Riwayat`, `Unduh massal`, pemisah tipis, dan `Pengaturan` di bawah (tanpa duplikasi
///   `Folder` yang sudah ada di Pengaturan), ditambah tombol bulat `Bersihkan` terpisah di
///   atas kapsul bila ada unduhan selesai.
#[allow(clippy::too_many_arguments)]
fn show_android_right_edge_dock(
    ctx: &Context,
    screen: Rect,
    safe_top: f32,
    safe_right: f32,
    composer_top_y: f32,
    colors: &AndroidColors,
    visual: &mut AndroidVisualState,
    history_open: bool,
    finished_count: usize,
    toolbar_action: &mut ToolbarAction,
) {
    let now = Instant::now();
    let dt = now
        .saturating_duration_since(visual.edge_dock_last_tick)
        .as_secs_f32()
        .clamp(0.001, 0.05);
    visual.edge_dock_last_tick = now;

    if !visual.edge_dock_dragging {
        let target = if visual.edge_dock_open { 1.0 } else { 0.0 };
        let diff = target - visual.edge_dock_progress;
        if diff.abs() <= 0.006 {
            visual.edge_dock_progress = target;
        } else {
            let alpha = 1.0 - (-dt * 24.0).exp();
            visual.edge_dock_progress = (visual.edge_dock_progress + diff * alpha).clamp(0.0, 1.0);
            ctx.request_repaint();
        }
    }

    let progress = visual.edge_dock_progress;
    let dock_bottom_y = (composer_top_y - 12.0)
        .max(safe_top + 260.0)
        .min(screen.bottom() - 160.0);

    // 1. Lapisan ketuk/geser-tutup latar belakang saat bilah terbuka
    if progress > 0.05 {
        let scrim_alpha = (38.0 * progress).round() as u8;
        Area::new(Id::new("simpan_android_edge_dock_scrim"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(scrim_alpha),
                );
                if resp.drag_started() {
                    visual.edge_dock_dragging = true;
                }
                if resp.dragged() {
                    let dx = resp.drag_delta().x;
                    if dx > 0.0 || visual.edge_dock_progress < 0.99 {
                        visual.edge_dock_progress =
                            (visual.edge_dock_progress - dx / 64.0).clamp(0.0, 1.0);
                        ctx.request_repaint();
                    }
                }
                if resp.drag_stopped() {
                    visual.edge_dock_dragging = false;
                    visual.edge_dock_open = visual.edge_dock_progress >= 0.72;
                    ctx.request_repaint();
                } else if resp.clicked() {
                    visual.edge_dock_open = false;
                    visual.edge_dock_dragging = false;
                    ctx.request_repaint();
                }
            });
    }

    // 2. Pegangan pil tipis di tepi kanan (tampil halus saat bilah tertutup / hampir tertutup)
    if progress < 0.85 {
        let handle_zone_w = 34.0_f32;
        let handle_zone_h = 160.0_f32;
        let handle_center_y = (dock_bottom_y - 96.0).clamp(
            safe_top + 110.0,
            (screen.bottom() - 190.0).max(safe_top + 110.0),
        );
        let zone_pos = pos2(
            screen.right() - handle_zone_w,
            handle_center_y - handle_zone_h * 0.5,
        );

        Area::new(Id::new("simpan_android_edge_handle"))
            .order(Order::Foreground)
            .fixed_pos(zone_pos)
            .show(ctx, |ui| {
                let (zone_rect, resp) = ui.allocate_exact_size(
                    vec2(handle_zone_w, handle_zone_h),
                    Sense::click_and_drag(),
                );

                if resp.drag_started() {
                    visual.edge_dock_dragging = true;
                    if let Some(input_id) = visual.url_input_id {
                        ctx.memory_mut(|m| m.surrender_focus(input_id));
                    }
                }
                if resp.dragged() {
                    let dx = resp.drag_delta().x;
                    visual.edge_dock_progress =
                        (visual.edge_dock_progress - dx / 64.0).clamp(0.0, 1.0);
                    ctx.request_repaint();
                }
                if resp.drag_stopped() {
                    visual.edge_dock_dragging = false;
                    visual.edge_dock_open = visual.edge_dock_progress >= 0.22;
                    ctx.request_repaint();
                } else if resp.clicked() {
                    visual.edge_dock_dragging = false;
                    visual.edge_dock_open = true;
                    if let Some(input_id) = visual.url_input_id {
                        ctx.memory_mut(|m| m.surrender_focus(input_id));
                    }
                    ctx.request_repaint();
                }

                // Gambar pil tipis vertikal di tepi kanan persis gaya `See`
                let fade = (1.0 - progress * 1.4).clamp(0.0, 1.0);
                if fade > 0.02 {
                    let pill_w = 4.5_f32;
                    let pill_h = 72.0_f32;
                    let pill_rect = Rect::from_center_size(
                        pos2(zone_rect.right() - 6.0, zone_rect.center().y),
                        vec2(pill_w, pill_h),
                    );
                    let base_alpha = if resp.is_pointer_button_down_on() || resp.dragged() {
                        215.0
                    } else {
                        128.0
                    };
                    let pill_col = Color32::from_rgba_unmultiplied(
                        0xC4,
                        0xCC,
                        0xDA,
                        (base_alpha * fade).round() as u8,
                    );
                    ui.painter()
                        .rect_filled(pill_rect, CornerRadius::same(3), pill_col);
                }
            });
    }

    // 3. Kapsul vertikal mengambang tepi kanan (meluncur mulus dari kanan saat digeser)
    if progress > 0.01 {
        let dock_w = 54.0_f32;
        let has_clear = finished_count > 0;
        let capsule_h = 174.0_f32;
        let top_btn_extra = if has_clear { 60.0 } else { 0.0 };
        let total_h = capsule_h + top_btn_extra;

        let x_shown = screen.right() - (10.0 + safe_right) - dock_w;
        let x_hidden = screen.right() + 6.0;
        let dock_x = x_hidden + (x_shown - x_hidden) * progress;
        let dock_y = (dock_bottom_y - total_h).max(safe_top + 14.0);
        let dock_rect = Rect::from_min_size(pos2(dock_x, dock_y), vec2(dock_w, total_h));

        // Pelacakan geser kanan pasif pada seluruh kotak kapsul (mencakup sela antar tombol & pinggir)
        let (ptr_pressed, ptr_down, ptr_origin, ptr_delta_x) = ctx.input(|i| {
            (
                i.pointer.any_pressed(),
                i.pointer.primary_down(),
                i.pointer.press_origin().or_else(|| i.pointer.latest_pos()),
                i.pointer.delta().x,
            )
        });
        let press_in_dock = ptr_origin.is_some_and(|o| dock_rect.expand(6.0).contains(o));
        if ptr_pressed && press_in_dock {
            visual.edge_dock_dragging = false;
        }
        if ptr_down && press_in_dock && ptr_delta_x > 0.5 {
            visual.edge_dock_dragging = true;
            visual.edge_dock_progress =
                (visual.edge_dock_progress - ptr_delta_x / 64.0).clamp(0.0, 1.0);
            ctx.request_repaint();
        } else if !ptr_down && visual.edge_dock_dragging && press_in_dock {
            visual.edge_dock_dragging = false;
            visual.edge_dock_open = visual.edge_dock_progress >= 0.72;
            ctx.request_repaint();
        }

        Area::new(Id::new("simpan_android_edge_dock_panel"))
            .order(Order::Foreground)
            .fixed_pos(pos2(dock_x, dock_y))
            .show(ctx, |ui| {
                ui.set_width(dock_w);
                ui.spacing_mut().item_spacing.y = 8.0;

                // Tombol bulat terpisah di atas kapsul: `Bersihkan` (muncul saat ada unduhan selesai)
                let mut dock_drag_started = false;
                let mut dock_drag_dx = 0.0_f32;
                let mut dock_drag_stopped = false;
                if has_clear {
                    let (outer_rect, clear_resp) =
                        ui.allocate_exact_size(vec2(dock_w, 52.0), Sense::click_and_drag());
                    dock_drag_started |= clear_resp.drag_started();
                    if clear_resp.dragged() {
                        dock_drag_dx += clear_resp.drag_delta().x;
                    }
                    dock_drag_stopped |= clear_resp.drag_stopped();
                    if ui.is_rect_visible(outer_rect) {
                        let center = outer_rect.center();
                        ui.painter().circle(
                            center,
                            25.0,
                            Color32::from_rgb(0x16, 0x1A, 0x22),
                            Stroke::new(1.0_f32, Color32::from_rgb(0x2F, 0x36, 0x45)),
                        );
                        let inner_fill = if clear_resp.is_pointer_button_down_on() {
                            Color32::from_rgb(0x34, 0x3C, 0x4C)
                        } else {
                            Color32::from_rgb(0x23, 0x28, 0x33)
                        };
                        ui.painter().circle_filled(center, 19.0, inner_fill);
                        paint_icon(
                            ui.painter(),
                            Rect::from_center_size(center, vec2(18.0, 18.0)),
                            IconKind::Trash,
                            Color32::from_rgb(0xFB, 0x71, 0x85),
                        );
                    }
                    if clear_resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Bersihkan unduhan selesai")
                        .clicked()
                    {
                        visual.edge_dock_open = false;
                        *toolbar_action = ToolbarAction::ClearFinished;
                    }
                }

                // Kapsul utama vertikal gelap bergaya `See`
                Frame::NONE
                    .fill(Color32::from_rgb(0x16, 0x1A, 0x22))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x2F, 0x36, 0x45)))
                    .corner_radius(CornerRadius::same(27))
                    .inner_margin(Margin::symmetric(5, 8))
                    .show(ui, |ui| {
                        ui.set_width(dock_w - 10.0);
                        ui.spacing_mut().item_spacing.y = 6.0;

                        let r = android_dock_circle_btn(
                            ui,
                            colors,
                            IconKind::History,
                            "Riwayat unduhan",
                            history_open,
                        );
                        dock_drag_started |= r.drag_started();
                        if r.dragged() {
                            dock_drag_dx += r.drag_delta().x;
                        }
                        dock_drag_stopped |= r.drag_stopped();
                        if r.clicked() {
                            visual.edge_dock_open = false;
                            *toolbar_action = ToolbarAction::ToggleHistory;
                        }

                        let r = android_dock_circle_btn(
                            ui,
                            colors,
                            IconKind::BatchList,
                            "Unduh massal",
                            false,
                        );
                        dock_drag_started |= r.drag_started();
                        if r.dragged() {
                            dock_drag_dx += r.drag_delta().x;
                        }
                        dock_drag_stopped |= r.drag_stopped();
                        if r.clicked() {
                            visual.edge_dock_open = false;
                            *toolbar_action = ToolbarAction::OpenBatch;
                        }

                        // Garis pemisah tipis persis kapsul `See` sebelum tombol Pengaturan
                        let (div_rect, div_resp) =
                            ui.allocate_exact_size(vec2(dock_w - 10.0, 4.0), Sense::drag());
                        dock_drag_started |= div_resp.drag_started();
                        if div_resp.dragged() {
                            dock_drag_dx += div_resp.drag_delta().x;
                        }
                        dock_drag_stopped |= div_resp.drag_stopped();
                        ui.painter().line_segment(
                            [
                                pos2(div_rect.left() + 8.0, div_rect.center().y),
                                pos2(div_rect.right() - 8.0, div_rect.center().y),
                            ],
                            Stroke::new(1.0_f32, Color32::from_rgb(0x2C, 0x33, 0x42)),
                        );

                        let r = android_dock_circle_btn(
                            ui,
                            colors,
                            IconKind::Settings,
                            "Pengaturan",
                            false,
                        );
                        dock_drag_started |= r.drag_started();
                        if r.dragged() {
                            dock_drag_dx += r.drag_delta().x;
                        }
                        dock_drag_stopped |= r.drag_stopped();
                        if r.clicked() {
                            visual.edge_dock_open = false;
                            *toolbar_action = ToolbarAction::OpenSettings {
                                expand_advanced: false,
                            };
                        }
                    });

                if dock_drag_started {
                    visual.edge_dock_dragging = true;
                }
                if dock_drag_dx.abs() > 0.0 {
                    visual.edge_dock_progress =
                        (visual.edge_dock_progress - dock_drag_dx / 64.0).clamp(0.0, 1.0);
                    ctx.request_repaint();
                }
                if dock_drag_stopped {
                    visual.edge_dock_dragging = false;
                    visual.edge_dock_open = visual.edge_dock_progress >= 0.72;
                    ctx.request_repaint();
                }
            });
    }
}

/// Tombol ikon bundar 44x44 dp di dalam kapsul geser tepi kanan bergaya `See`.
fn android_dock_circle_btn(
    ui: &mut Ui,
    colors: &AndroidColors,
    icon: IconKind,
    tooltip: &str,
    active: bool,
) -> egui::Response {
    let (hit_rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::click_and_drag());
    if ui.is_rect_visible(hit_rect) {
        let center = hit_rect.center();
        let radius = 19.0_f32;
        let fill = if resp.is_pointer_button_down_on() {
            Color32::from_rgb(0x34, 0x3C, 0x4C)
        } else if active {
            colors.chip_active_bg
        } else {
            Color32::from_rgb(0x23, 0x28, 0x33)
        };
        ui.painter().circle_filled(center, radius, fill);
        if active {
            ui.painter().circle_stroke(
                center,
                radius,
                Stroke::new(1.4_f32, colors.chip_active_border),
            );
        }
        let icon_fg = if active {
            colors.chip_active_fg
        } else {
            colors.text_primary
        };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(center, vec2(18.0, 18.0)),
            icon,
            icon_fg,
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tooltip)
}

/// Tombol ikon bundar 36 dp dengan kotak sentuh penuh `44x44 dp` (ramah ibu jari, WCAG R-03).
#[allow(clippy::too_many_arguments)]
fn android_circle_button(
    ui: &mut Ui,
    colors: &AndroidColors,
    icon: IconKind,
    tooltip: &str,
    active: bool,
    enabled: bool,
    accent_fill: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (hit_rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), sense);

    if ui.is_rect_visible(hit_rect) {
        let center = hit_rect.center();
        let radius = 18.0;
        let fill = if accent_fill {
            if !enabled {
                colors.accent.gamma_multiply(0.55)
            } else if resp.is_pointer_button_down_on() {
                colors.accent_active
            } else {
                colors.accent
            }
        } else if resp.is_pointer_button_down_on() && enabled {
            colors.circle_pressed
        } else {
            colors.circle_bg
        };

        ui.painter().circle_filled(center, radius, fill);
        if active && !accent_fill {
            ui.painter().circle_stroke(
                center,
                radius,
                Stroke::new(1.5_f32, colors.circle_active_ring),
            );
        }

        let icon_color = if accent_fill {
            colors.accent_fg
        } else if !enabled {
            colors.text_secondary.gamma_multiply(0.45)
        } else {
            colors.text_primary
        };
        let icon_rect = Rect::from_center_size(center, vec2(18.0, 18.0));
        paint_icon(ui.painter(), icon_rect, icon, icon_color);
    }

    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.on_hover_text(tooltip)
}

/// Daftar chip platform berurutan mengikuti referensi pengguna (`Auto` + 7 platform publik Simpan).
const PLATFORM_CHIPS: [(Option<Platform>, &str); 8] = [
    (None, "Auto"),
    (Some(Platform::TikTok), "TikTok"),
    (Some(Platform::YouTube), "YouTube"),
    (Some(Platform::Facebook), "Facebook"),
    (Some(Platform::Instagram), "Instagram"),
    (Some(Platform::Threads), "Threads"),
    (Some(Platform::X), "X"),
    (Some(Platform::Pinterest), "Pinterest"),
];

/// Menentukan placeholder kolom tautan sesuai chip platform yang aktif.
pub fn platform_placeholder(selected: Option<Platform>) -> &'static str {
    match selected {
        None => "Tempel tautan video di sini...",
        Some(Platform::TikTok) => "Tempel tautan TikTok di sini...",
        Some(Platform::YouTube) => "Tempel tautan YouTube di sini...",
        Some(Platform::Facebook) => "Tempel tautan Facebook di sini...",
        Some(Platform::Instagram) => "Tempel tautan Instagram di sini...",
        Some(Platform::Threads) => "Tempel tautan Threads di sini...",
        Some(Platform::X) => "Tempel tautan X di sini...",
        Some(Platform::Pinterest) => "Tempel tautan Pinterest di sini...",
    }
}

/// Memeriksa apakah satu tugas unduhan cocok dengan filter platform aktif (`None` = semua).
pub fn task_matches_platform_filter(task_platform: Platform, filter: Option<Platform>) -> bool {
    filter.is_none_or(|p| p == task_platform)
}

/// Menggambar ikon rantai tautan di sisi kiri kotak input URL.
fn paint_link_icon(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let stroke = Stroke::new((s * 0.115).clamp(1.3, 1.8), color);
    let p = |nx: f32, ny: f32| {
        pos2(
            rect.left() + nx * rect.width(),
            rect.top() + ny * rect.height(),
        )
    };
    // Dua lengkungan kapsul miring 45 derajat + penghubung tengah
    let left_loop = vec![
        p(0.46, 0.72),
        p(0.32, 0.86),
        p(0.20, 0.86),
        p(0.14, 0.80),
        p(0.14, 0.68),
        p(0.28, 0.54),
    ];
    let right_loop = vec![
        p(0.54, 0.28),
        p(0.68, 0.14),
        p(0.80, 0.14),
        p(0.86, 0.20),
        p(0.86, 0.32),
        p(0.72, 0.46),
    ];
    painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
        left_loop, stroke,
    )));
    painter.add(egui::Shape::Path(egui::epaint::PathShape::line(
        right_loop, stroke,
    )));
    painter.line_segment([p(0.36, 0.64), p(0.64, 0.36)], stroke);
}

/// Mendekode atlas PNG 7 logo resmi brand (`448x64`) menjadi `ColorImage` premultiplied
/// tajam untuk bilah chip platform Android.
pub fn decode_platform_logos_atlas() -> ColorImage {
    match crate::ui::image_decode::decode_rgba_image(PLATFORM_LOGOS_PNG, None) {
        Ok((w, h, rgba)) => ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba),
        Err(_) => ColorImage::filled([PLATFORM_LOGO_SLOTS, 1], Color32::TRANSPARENT),
    }
}

/// Indeks slot atlas (`0..7`) pada `assets/platform_logos.png` untuk tiap platform.
const fn platform_logo_slot(platform: Platform) -> usize {
    match platform {
        Platform::TikTok => 0,
        Platform::YouTube => 1,
        Platform::Facebook => 2,
        Platform::Instagram => 3,
        Platform::Threads => 4,
        Platform::X => 5,
        Platform::Pinterest => 6,
    }
}

/// Menggambar ikon petir geometris khusus chip `Auto`.
fn paint_auto_bolt_icon(painter: &Painter, rect: Rect, color: Color32) {
    let p = |nx: f32, ny: f32| {
        pos2(
            rect.left() + nx * rect.width(),
            rect.top() + ny * rect.height(),
        )
    };
    let upper = vec![p(0.58, 0.08), p(0.20, 0.54), p(0.52, 0.54)];
    let lower = vec![p(0.48, 0.46), p(0.80, 0.46), p(0.42, 0.92)];
    painter.add(egui::Shape::convex_polygon(upper, color, Stroke::NONE));
    painter.add(egui::Shape::convex_polygon(lower, color, Stroke::NONE));
}

/// Bilah gulir horizontal pemilih platform (`Auto` + 7 logo resmi berwarna asli)
/// dengan target sentuh 44 dp tinggi.
fn show_platform_chip_strip(
    ui: &mut Ui,
    colors: &AndroidColors,
    logos_tex_id: egui::TextureId,
    selected_platform: &mut Option<Platform>,
    live_detected: Option<&ParsedPlatformUrl>,
) {
    let active_display = live_detected
        .map(|d| Some(d.platform))
        .unwrap_or(*selected_platform);

    android_smooth_scroll_horizontal(ui, "simpan_android_platform_chips", |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (platform_opt, label) in PLATFORM_CHIPS {
                let is_active = active_display == platform_opt;
                let font = FontId::proportional(13.0);
                let fg = if is_active {
                    colors.chip_active_fg
                } else {
                    colors.chip_fg
                };
                let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
                let icon_dim = if platform_opt.is_some() { 16.0 } else { 14.0 };
                let pill_w = 11.0 + icon_dim + 6.0 + galley.size().x + 12.0;

                // Target sentuh 44 dp penuh secara vertikal, pil visual ramping 36 dp di tengah
                let (hit_rect, resp) = ui.allocate_exact_size(vec2(pill_w, 44.0), Sense::click());
                if ui.is_rect_visible(hit_rect) {
                    let pill_rect = Rect::from_center_size(hit_rect.center(), vec2(pill_w, 36.0));
                    let fill = if is_active {
                        colors.chip_active_bg
                    } else if resp.is_pointer_button_down_on() {
                        colors.circle_pressed
                    } else {
                        colors.chip_bg
                    };
                    let border = if is_active {
                        Stroke::new(1.3_f32, colors.chip_active_border)
                    } else {
                        Stroke::new(1.0_f32, colors.chip_border)
                    };
                    ui.painter().rect(
                        pill_rect,
                        CornerRadius::same(11),
                        fill,
                        border,
                        StrokeKind::Inside,
                    );

                    let icon_rect = Rect::from_center_size(
                        pos2(
                            pill_rect.left() + 11.0 + icon_dim * 0.5,
                            pill_rect.center().y,
                        ),
                        vec2(icon_dim, icon_dim),
                    );
                    match platform_opt {
                        None => paint_auto_bolt_icon(ui.painter(), icon_rect, fg),
                        Some(platform) => {
                            let slot = platform_logo_slot(platform) as f32;
                            let step = 1.0 / PLATFORM_LOGO_SLOTS as f32;
                            let pad_u = 0.0015;
                            let uv = Rect::from_min_max(
                                pos2(slot * step + pad_u, 0.0),
                                pos2((slot + 1.0) * step - pad_u, 1.0),
                            );
                            ui.painter().add(egui::Shape::Rect(
                                RectShape::filled(icon_rect, CornerRadius::ZERO, Color32::WHITE)
                                    .with_texture(logos_tex_id, uv),
                            ));
                        }
                    }

                    let text_pos = pos2(
                        icon_rect.right() + 6.0,
                        pill_rect.center().y - galley.size().y * 0.5,
                    );
                    ui.painter().galley(text_pos, galley.clone(), fg);
                    if is_active {
                        // Tebalkan tipis untuk penanda pilihan aktif non-warna
                        ui.painter()
                            .galley(pos2(text_pos.x + 0.35, text_pos.y), galley, fg);
                    }
                }

                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(match platform_opt {
                        None => "Deteksi otomatis semua platform",
                        Some(p) => p.display_name(),
                    })
                    .clicked()
                {
                    *selected_platform = platform_opt;
                }
            }
        });
    });
}

/// Bilah input bawah permanen dengan dua blok terpisah:
/// 1) Baris chip pemilih platform (`Auto`, `TikTok`, `YouTube`, `Facebook`, `Instagram`,
///    `Threads`, `X`, `Pinterest`) mengambang lepas di atas latar doodle.
/// 2) Kartu kotak input permanen bersih di bawahnya (ikon tautan + input `16 px` +
///    tombol `Tempel` di kiri dan tombol aksi utama `Unduh` di kanan).
#[allow(clippy::too_many_arguments)]
fn show_persistent_composer(
    ui: &mut Ui,
    colors: &AndroidColors,
    visual: &mut AndroidVisualState,
    url_text: &mut String,
    is_inspecting: bool,
    live_detected: Option<&ParsedPlatformUrl>,
    prefetch_state: PrefetchBadgeState,
    playlist_preview_count: Option<usize>,
    toolbar_action: &mut ToolbarAction,
) {
    // 1. Bilah chip pemilih platform terpisah mengambang di atas kotak input
    let logos_tex_id = visual.ensure_platform_logos(ui.ctx());
    show_platform_chip_strip(
        ui,
        colors,
        logos_tex_id,
        &mut visual.selected_platform,
        live_detected,
    );

    let input_focused = visual
        .url_input_id
        .is_some_and(|id| ui.ctx().memory(|m| m.has_focus(id)));
    let border_stroke = if input_focused {
        Stroke::new(1.3_f32, colors.composer_border_focus)
    } else {
        Stroke::new(1.0_f32, colors.composer_border)
    };

    // 2. Kartu composer permanen terpisah di bawah chip platform
    Frame::NONE
        .fill(colors.composer_bg)
        .stroke(border_stroke)
        .corner_radius(CornerRadius::same(22))
        .inner_margin(Margin {
            left: 14,
            right: 10,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 8.0;

            // Baris 1 kartu: Ikon rantai + input tautan (font 16 px) + tombol bersihkan `x` 44x44
            let hint_str = platform_placeholder(visual.selected_platform);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (link_rect, _) = ui.allocate_exact_size(vec2(18.0, 44.0), Sense::hover());
                paint_link_icon(
                    ui.painter(),
                    Rect::from_center_size(link_rect.center(), vec2(16.0, 16.0)),
                    colors.placeholder,
                );

                let clear_reserve = if url_text.is_empty() { 4.0 } else { 50.0 };
                let edit_w = (ui.available_width() - clear_reserve).max(110.0);
                let resp = ui.add(
                    TextEdit::singleline(url_text)
                        .id_salt("simpan_android_url_input")
                        .font(FontId::proportional(16.0))
                        .text_color(colors.text_primary)
                        .hint_text(RichText::new(hint_str).size(16.0).color(colors.placeholder))
                        .frame(false)
                        .vertical_align(Align::Center)
                        .min_size(vec2(edit_w, 44.0))
                        .desired_width(edit_w),
                );
                visual.url_input_id = Some(resp.id);

                if resp.clicked() || resp.gained_focus() {
                    ui.ctx()
                        .data_mut(|d| d.insert_temp(Id::new(ANDROID_REOPEN_IME_KEY), true));
                }

                if resp.changed() && has_multiple_url_lines(url_text) {
                    let captured = std::mem::take(url_text);
                    *toolbar_action = ToolbarAction::OpenBatchWithText(captured);
                }

                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !is_inspecting {
                    *toolbar_action = ToolbarAction::InspectUrl;
                }

                if !url_text.is_empty()
                    && android_circle_button(
                        ui,
                        colors,
                        IconKind::Close,
                        "Bersihkan tautan",
                        false,
                        true,
                        false,
                    )
                    .clicked()
                {
                    *toolbar_action = ToolbarAction::ClearUrl;
                }
            });

            // Info platform terdeteksi langsung (jika tautan valid)
            if let Some(parsed) = live_detected {
                let status_suffix = match prefetch_state {
                    PrefetchBadgeState::Ready => {
                        if parsed.kind_hint == MediaKind::Playlist {
                            match playlist_preview_count {
                                Some(n) => format!("Playlist ({n} video) · Siap"),
                                None => "Playlist · Siap".to_string(),
                            }
                        } else {
                            "Siap instan".to_string()
                        }
                    }
                    PrefetchBadgeState::Loading => "Menyiapkan...".to_string(),
                    PrefetchBadgeState::Idle => {
                        if parsed.kind_hint == MediaKind::Playlist {
                            "Playlist".to_string()
                        } else {
                            "Video publik".to_string()
                        }
                    }
                };
                ui.label(
                    RichText::new(format!(
                        "{} · {status_suffix}",
                        parsed.platform.display_name()
                    ))
                    .size(12.5)
                    .strong()
                    .color(colors.accent_text),
                );
            }

            // Baris 2: Bersih & lega (Tempel di kiri, tombol primer Unduh Cyan di kanan)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;

                // Tombol Tempel 1-ketuk (tinggi 44 dp)
                let paste_btn = egui::Button::new(
                    RichText::new("Tempel")
                        .size(14.0)
                        .strong()
                        .color(colors.text_primary),
                )
                .fill(colors.circle_bg)
                .stroke(Stroke::new(1.0_f32, colors.composer_border))
                .corner_radius(CornerRadius::same(18))
                .min_size(vec2(86.0, 44.0));
                if ui
                    .add(paste_btn)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Tempel tautan dari clipboard")
                    .clicked()
                {
                    *toolbar_action = ToolbarAction::PasteClipboard;
                }

                ui.allocate_ui_with_layout(
                    vec2(ui.available_width(), 44.0),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        // Tombol primer Unduh (aksen Cyan saat siap)
                        let enabled = !is_inspecting && !url_text.trim().is_empty();
                        let label = if is_inspecting {
                            "Memeriksa..."
                        } else {
                            "Unduh"
                        };
                        let btn_w = if is_inspecting { 126.0 } else { 104.0 };
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(btn_w, 44.0),
                            if enabled {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        if ui.is_rect_visible(rect) {
                            let fill = if !enabled {
                                colors.circle_bg
                            } else if resp.is_pointer_button_down_on() {
                                colors.accent_active
                            } else {
                                colors.accent
                            };
                            let fg = if enabled {
                                colors.accent_fg
                            } else {
                                colors.placeholder
                            };
                            ui.painter().rect_filled(rect, CornerRadius::same(18), fill);

                            let text_galley = ui.painter().layout_no_wrap(
                                label.to_string(),
                                FontId::proportional(14.0),
                                fg,
                            );
                            let content_w = 15.0 + 6.0 + text_galley.size().x;
                            let start_x = rect.center().x - content_w * 0.5;
                            let icon_rect = Rect::from_center_size(
                                pos2(start_x + 7.5, rect.center().y),
                                vec2(15.0, 15.0),
                            );
                            if is_inspecting {
                                let angle = (ui.ctx().input(|i| i.time) * 5.0) as f32;
                                paint_refresh_icon(ui.painter(), icon_rect, fg, angle);
                                ui.ctx().request_repaint();
                            } else {
                                paint_icon(ui.painter(), icon_rect, IconKind::DownloadTray, fg);
                            }
                            ui.painter().text(
                                pos2(start_x + 21.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                FontId::proportional(14.0),
                                fg,
                            );
                        }
                        if enabled
                            && resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                        {
                            *toolbar_action = ToolbarAction::InspectUrl;
                        }
                    },
                );
            });
        });
}

/// Banner kesalahan terstruktur dengan ikon + teks kontras tinggi + tombol tutup 44x44 dp.
fn show_android_error_banner(
    ui: &mut Ui,
    colors: &AndroidColors,
    panel_w: f32,
    err_text: &str,
    toolbar_action: &mut ToolbarAction,
) {
    let inner_w = (panel_w - 20.0).max(160.0);
    Frame::NONE
        .fill(colors.card_bg)
        .stroke(Stroke::new(1.2_f32, colors.danger))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin {
            left: 12,
            right: 6,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                paint_icon(
                    ui.painter(),
                    icon_rect,
                    IconKind::AlertTriangle,
                    colors.danger,
                );

                let text_w = (inner_w - 18.0 - 44.0 - 18.0).max(100.0);
                ui.allocate_ui_with_layout(
                    vec2(text_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(text_w);
                        ui.set_max_width(text_w);
                        ui.add(
                            egui::Label::new(
                                RichText::new(err_text)
                                    .size(13.0)
                                    .color(colors.text_primary),
                            )
                            .wrap(),
                        );
                    },
                );

                if android_circle_button(
                    ui,
                    colors,
                    IconKind::Close,
                    "Tutup pesan kesalahan",
                    false,
                    true,
                    false,
                )
                .clicked()
                {
                    *toolbar_action = ToolbarAction::DismissError;
                }
            });
        });
}

/// Banner status loading ringan saat tautan baru diperiksa sementara daftar unduhan tampil.
fn show_android_loading_banner(ui: &mut Ui, colors: &AndroidColors) {
    Frame::NONE
        .fill(colors.card_bg)
        .stroke(Stroke::new(1.0_f32, colors.accent))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let (spin_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                let angle = (ui.ctx().input(|i| i.time) * 5.0) as f32;
                paint_refresh_icon(ui.painter(), spin_rect, colors.accent_text, angle);
                ui.ctx().request_repaint();

                ui.label(
                    RichText::new("Memeriksa tautan video...")
                        .size(13.5)
                        .strong()
                        .color(colors.text_primary),
                );
            });
        });
}

/// Stage kosong Android: orbit 7 kelopak berputar di tengah layar (1:1 persis `See`,
/// tanpa teks pengganggu di bawahnya, ketuk orbit untuk jeda/lanjut per R-39).
fn show_android_empty_orbit_stage(
    ui: &mut Ui,
    ctx: &Context,
    visual: &mut AndroidVisualState,
    _colors: &AndroidColors,
    is_inspecting: bool,
    modal_blocking_orbit: bool,
) {
    let stage_rect = ui.available_rect_before_wrap();

    // Ketuk area latar belakang kosong untuk menurunkan keyboard lunak (composer tetap terbuka)
    if let Some(input_id) = visual.url_input_id {
        if ctx.memory(|m| m.has_focus(input_id)) {
            let bg_resp = ui.interact(
                stage_rect,
                Id::new("simpan_android_empty_bg_tap"),
                Sense::click(),
            );
            if bg_resp.clicked() {
                ctx.memory_mut(|m| m.surrender_focus(input_id));
            }
        }
    }

    let orbit_center = stage_rect.center();
    let orbit_rect = Rect::from_center_size(orbit_center, vec2(ORBIT_DISPLAY_DP, ORBIT_DISPLAY_DP));

    // Hentikan tick animasi saat modal menutup stage agar hemat baterai & 0% CPU latar
    let tex_id = if modal_blocking_orbit {
        if let Some(existing) = visual.orbit_tex.as_ref() {
            existing.id()
        } else {
            visual.update_and_get_orbit(ctx, is_inspecting).id()
        }
    } else {
        visual.update_and_get_orbit(ctx, is_inspecting).id()
    };

    let full_uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let tint = if visual.orbit_paused {
        Color32::from_white_alpha(150)
    } else {
        Color32::WHITE
    };
    ui.painter().add(egui::Shape::Rect(
        RectShape::filled(orbit_rect, CornerRadius::ZERO, tint).with_texture(tex_id, full_uv),
    ));

    // Target ketuk pada orbit untuk jeda/lanjut animasi (aksesibilitas gerak > 5 detik, R-39)
    let orbit_resp = ui
        .interact(
            orbit_rect,
            Id::new("simpan_android_orbit_tap"),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if visual.orbit_paused {
            "Ketuk untuk melanjutkan animasi"
        } else {
            "Ketuk untuk menjeda animasi"
        });
    if orbit_resp.clicked() {
        visual.toggle_orbit_pause();
    }
}

/// Stage daftar kartu unduhan Android dengan header ringkas, filter platform aktif,
/// dan kartu proporsional tanpa melar.
#[allow(clippy::too_many_arguments)]
fn show_android_downloads_stage(
    ui: &mut Ui,
    colors: &AndroidColors,
    palette: &SimpanPalette,
    tasks: &[DownloadTask],
    finished_count: usize,
    selected_platform: &mut Option<Platform>,
    postprocessors: &HashMap<String, String>,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
    row_action: &mut DownloadRowAction,
    toolbar_action: &mut ToolbarAction,
    save_bar_action: &mut SaveBarAction,
) {
    ui.spacing_mut().item_spacing.y = 10.0;

    let filtered_tasks: Vec<&DownloadTask> = tasks
        .iter()
        .rev()
        .filter(|t| task_matches_platform_filter(t.request.platform, *selected_platform))
        .collect();

    let header_title = match *selected_platform {
        None => format!("Unduhan ({})", tasks.len()),
        Some(p) => format!(
            "{} ({}/{})",
            p.display_name(),
            filtered_tasks.len(),
            tasks.len()
        ),
    };

    // Header ringkas layar penuh tanpa tombol berjejal (aksi Folder, Bersihkan & Pengaturan
    // kini rapi di bilah geser tepi kanan).
    let active_count = tasks.len().saturating_sub(finished_count);
    let status_summary = if active_count > 0 && finished_count > 0 {
        format!("{active_count} berjalan · {finished_count} selesai")
    } else if active_count > 0 {
        format!("{active_count} berjalan")
    } else if finished_count > 0 {
        format!("{finished_count} selesai")
    } else {
        String::new()
    };

    let _ = (toolbar_action, save_bar_action);
    Frame::NONE
        .fill(colors.card_bg)
        .stroke(Stroke::new(1.0_f32, colors.card_border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width((ui.available_width() - 28.0).max(160.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(header_title)
                        .size(15.0)
                        .strong()
                        .color(colors.text_primary),
                );
                if !status_summary.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(status_summary)
                                .size(12.5)
                                .color(colors.text_secondary),
                        );
                    });
                }
            });
        });

    if filtered_tasks.is_empty() {
        if let Some(p) = *selected_platform {
            Frame::NONE
                .fill(colors.card_bg)
                .stroke(Stroke::new(1.0_f32, colors.card_border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(16, 18))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.label(
                            RichText::new(format!("Belum ada unduhan {}", p.display_name()))
                                .size(14.5)
                                .strong()
                                .color(colors.text_primary),
                        );
                        let reset_btn = egui::Button::new(
                            RichText::new("Tampilkan semua (Auto)")
                                .size(13.5)
                                .strong()
                                .color(colors.accent_fg),
                        )
                        .fill(colors.accent)
                        .corner_radius(CornerRadius::same(12))
                        .min_size(vec2(170.0, 44.0));
                        if ui
                            .add(reset_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            *selected_platform = None;
                        }
                    });
                });
        }
        return;
    }

    android_smooth_scroll_vertical(
        ui,
        "simpan_android_downloads_scroll",
        None,
        [false, false],
        None,
        |ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            for task in filtered_tasks {
                let act = show_android_download_card(
                    ui,
                    colors,
                    palette,
                    task,
                    postprocessors.get(&task.id).map(String::as_str),
                    thumbnails,
                    proxy_url,
                    runtime,
                );
                if act != DownloadRowAction::None {
                    *row_action = act;
                }
            }
            // Ruang napas bawah agar kartu terakhir tidak pernah tertutup bilah input
            ui.add_space(12.0);
        },
    );
}

/// Menurunkan label ekstensi & resolusi bersih untuk kartu Android.
fn derive_android_badges(task: &DownloadTask) -> (String, Option<String>) {
    let ext = task
        .file_ext
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .or_else(|| {
            task.output_path
                .as_deref()
                .and_then(|p| Path::new(p).extension())
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
        })
        .unwrap_or_else(|| {
            match &task.request.preset {
                DownloadQualityPreset::AudioMp3 => "mp3",
                DownloadQualityPreset::AudioM4a => "m4a",
                DownloadQualityPreset::SubtitleOnly => "srt",
                _ => "mp4",
            }
            .to_string()
        });

    let fmt = task
        .format_display
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or_else(|| match &task.request.preset {
            DownloadQualityPreset::Best => Some("HD".to_string()),
            DownloadQualityPreset::P1080 => Some("1920x1080".to_string()),
            DownloadQualityPreset::P720 => Some("1280x720".to_string()),
            DownloadQualityPreset::P480 => Some("854x480".to_string()),
            DownloadQualityPreset::AudioMp3 => Some("MP3".to_string()),
            DownloadQualityPreset::AudioM4a => Some("AAC".to_string()),
            DownloadQualityPreset::SubtitleOnly => Some("SRT".to_string()),
            DownloadQualityPreset::Custom(_) => Some("HD".to_string()),
        });

    (ext, fmt)
}

/// Merender 1 kartu unduhan Android yang ringkas (~134 dp), padat informasi, dan bebas melar.
#[allow(clippy::too_many_arguments)]
fn show_android_download_card(
    ui: &mut Ui,
    colors: &AndroidColors,
    _palette: &SimpanPalette,
    task: &DownloadTask,
    postprocessor: Option<&str>,
    thumbnails: &mut ThumbnailCache,
    proxy_url: Option<&str>,
    runtime: &tokio::runtime::Handle,
) -> DownloadRowAction {
    let mut action = DownloadRowAction::None;

    let is_completed = task.status == DownloadStatus::Completed;
    let is_failed = task.status == DownloadStatus::Failed;
    let is_cancelled = task.status == DownloadStatus::Cancelled;
    let is_terminal = is_completed || is_failed || is_cancelled;
    let is_connecting = task.status == DownloadStatus::Downloading
        && task
            .progress
            .as_ref()
            .is_none_or(|p| p.downloaded_bytes == 0 && p.percent <= 0.0);
    let is_indeterminate = is_connecting
        || matches!(
            task.status,
            DownloadStatus::Queued | DownloadStatus::Inspecting | DownloadStatus::Muxing
        );
    let show_progress = !is_terminal;
    let percent = if is_completed {
        100.0
    } else {
        task.progress
            .as_ref()
            .map(|p| p.percent.clamp(0.0, 100.0))
            .unwrap_or(0.0)
    };

    const THUMB_W: f32 = 104.0;
    const THUMB_H: f32 = 62.0;

    Frame::NONE
        .fill(colors.card_bg)
        .stroke(Stroke::new(1.0_f32, colors.card_border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 10,
            bottom: 6,
        })
        .show(ui, |ui| {
            let card_w = ui.available_width();
            ui.set_width(card_w);
            ui.spacing_mut().item_spacing.y = 8.0;

            // 1. Baris informasi utama (Thumbnail 104x62 + Judul, URL, Pil, Status)
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;

                let (thumb_rect, thumb_resp) =
                    ui.allocate_exact_size(vec2(THUMB_W, THUMB_H), Sense::click());
                ui.painter()
                    .rect_filled(thumb_rect, CornerRadius::same(8), colors.badge_bg);

                let tex = task
                    .thumbnail_url
                    .as_deref()
                    .and_then(|url| thumbnails.get_or_request(url, proxy_url, runtime, ui.ctx()));
                if let Some(handle) = tex {
                    let uv = cover_uv_rect(handle.size(), THUMB_W, THUMB_H);
                    ui.painter().add(egui::Shape::Rect(
                        RectShape::filled(thumb_rect, CornerRadius::same(8), Color32::WHITE)
                            .with_texture(handle.id(), uv),
                    ));
                } else {
                    let fallback = if task.request.preset == DownloadQualityPreset::SubtitleOnly {
                        IconKind::Subtitles
                    } else if is_audio_preset(&task.request.preset) {
                        IconKind::Music
                    } else {
                        IconKind::Film
                    };
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(thumb_rect.center(), vec2(22.0, 22.0)),
                        fallback,
                        colors.text_secondary,
                    );
                }

                // Pil durasi pojok kanan bawah thumbnail
                if task.request.preset != DownloadQualityPreset::SubtitleOnly {
                    let dur = format_duration(task.duration_seconds)
                        .unwrap_or_else(|| "00:00".to_string());
                    let dur_galley = ui.painter().layout_no_wrap(
                        dur,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                    let bw = (dur_galley.size().x + 8.0).max(38.0);
                    let bh = 18.0;
                    let brect = Rect::from_min_size(
                        pos2(
                            thumb_rect.right() - bw - 4.0,
                            thumb_rect.bottom() - bh - 4.0,
                        ),
                        vec2(bw, bh),
                    );
                    ui.painter().rect_filled(
                        brect,
                        CornerRadius::same(4),
                        Color32::from_rgba_unmultiplied(10, 12, 16, 220),
                    );
                    ui.painter().galley(
                        pos2(
                            brect.center().x - dur_galley.size().x * 0.5,
                            brect.center().y - dur_galley.size().y * 0.5,
                        ),
                        dur_galley,
                        Color32::WHITE,
                    );
                }

                if is_completed {
                    if let Some(path) = task.output_path.as_ref() {
                        if thumb_resp.clicked() {
                            action = DownloadRowAction::OpenFile(path.clone());
                        }
                    }
                }

                // Kolom info kanan
                let info_w = (card_w - THUMB_W - 10.0).max(120.0);
                let title = task
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&task.request.url);

                let mut title_job = LayoutJob::default();
                title_job.wrap.max_width = info_w;
                title_job.wrap.max_rows = 2;
                title_job.wrap.overflow_character = Some('…');
                title_job.append(
                    title,
                    0.0,
                    TextFormat {
                        font_id: FontId::proportional(14.0),
                        color: colors.text_primary,
                        ..Default::default()
                    },
                );
                let title_galley = ui.painter().layout_job(title_job);
                let title_h = title_galley.size().y;

                ui.allocate_ui_with_layout(
                    vec2(info_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;

                        let (trect, _) =
                            ui.allocate_exact_size(vec2(info_w, title_h), Sense::hover());
                        ui.painter()
                            .galley(trect.min, title_galley.clone(), colors.text_primary);
                        ui.painter().galley(
                            pos2(trect.min.x + 0.3, trect.min.y),
                            title_galley,
                            colors.text_primary,
                        );

                        ui.add(
                            egui::Label::new(
                                RichText::new(&task.request.url)
                                    .size(12.0)
                                    .color(colors.text_secondary),
                            )
                            .truncate(),
                        );

                        let (ext_lbl, fmt_lbl) = derive_android_badges(task);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);

                            Frame::NONE
                                .fill(colors.badge_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&ext_lbl)
                                            .size(11.5)
                                            .strong()
                                            .color(colors.badge_fg),
                                    );
                                });

                            if let Some(ref fmt) = fmt_lbl {
                                Frame::NONE
                                    .fill(colors.badge_bg)
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(7, 2))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(fmt)
                                                .size(11.5)
                                                .strong()
                                                .color(colors.badge_fg),
                                        );
                                    });
                            }

                            match task.status {
                                DownloadStatus::Completed => {
                                    ui.label(
                                        RichText::new("Selesai")
                                            .size(12.5)
                                            .strong()
                                            .color(colors.success),
                                    );
                                }
                                DownloadStatus::Failed => {
                                    let err =
                                        task.error_message.as_deref().unwrap_or("Unduhan gagal");
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(err)
                                                .size(12.0)
                                                .strong()
                                                .color(colors.danger),
                                        )
                                        .truncate(),
                                    );
                                }
                                DownloadStatus::Cancelled => {
                                    ui.label(
                                        RichText::new("Dibatalkan")
                                            .size(12.0)
                                            .color(colors.text_secondary),
                                    );
                                }
                                DownloadStatus::Queued => {
                                    ui.label(
                                        RichText::new("Menunggu...")
                                            .size(12.0)
                                            .color(colors.text_secondary),
                                    );
                                }
                                DownloadStatus::Inspecting => {
                                    ui.label(
                                        RichText::new("Menyiapkan...")
                                            .size(12.0)
                                            .color(colors.text_secondary),
                                    );
                                }
                                DownloadStatus::Muxing => {
                                    let lbl = match postprocessor {
                                        Some(pp) => format!("Menggabungkan ({pp})..."),
                                        None => "Menggabungkan audio & video...".to_string(),
                                    };
                                    ui.label(
                                        RichText::new(lbl)
                                            .size(12.0)
                                            .strong()
                                            .color(colors.accent_text),
                                    );
                                }
                                DownloadStatus::Downloading => {
                                    if is_connecting {
                                        ui.label(
                                            RichText::new("Menghubungkan...")
                                                .size(12.0)
                                                .strong()
                                                .color(colors.accent_text),
                                        );
                                    } else {
                                        let spd = format_speed(
                                            task.progress
                                                .as_ref()
                                                .and_then(|p| p.speed_bytes_per_sec),
                                        );
                                        let eta = format_eta(
                                            task.progress.as_ref().and_then(|p| p.eta_seconds),
                                        );
                                        let mut parts = vec![format_percent(Some(percent))];
                                        if let Some(s) = spd {
                                            parts.push(s);
                                        }
                                        if let Some(e) = eta {
                                            parts.push(format!("ETA {e}"));
                                        }
                                        ui.label(
                                            RichText::new(parts.join(" · "))
                                                .size(12.0)
                                                .color(colors.text_secondary),
                                        );
                                    }
                                }
                            }
                        });

                        if show_progress {
                            let (track_rect, _) =
                                ui.allocate_exact_size(vec2(info_w, 4.0), Sense::hover());
                            ui.painter().rect_filled(
                                track_rect,
                                CornerRadius::same(2),
                                colors.progress_track,
                            );
                            if is_indeterminate {
                                let t = (ui.ctx().input(|i| i.time) % 1.35) as f32 / 1.35;
                                let seg_w = track_rect.width() * 0.34;
                                let x0 =
                                    (track_rect.left() - seg_w) + t * (track_rect.width() + seg_w);
                                let fill_rect = Rect::from_min_max(
                                    pos2(x0.max(track_rect.left()), track_rect.top()),
                                    pos2((x0 + seg_w).min(track_rect.right()), track_rect.bottom()),
                                );
                                if fill_rect.width() > 0.5 {
                                    ui.painter().rect_filled(
                                        fill_rect,
                                        CornerRadius::same(2),
                                        colors.accent,
                                    );
                                }
                                ui.ctx().request_repaint();
                            } else {
                                let ratio = (percent as f32 / 100.0).clamp(0.0, 1.0);
                                let fill_w = track_rect.width() * ratio;
                                if fill_w > 0.5 {
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(track_rect.min, vec2(fill_w, 4.0)),
                                        CornerRadius::same(2),
                                        colors.accent,
                                    );
                                }
                            }
                        }
                    },
                );
            });

            // 2. Garis pemisah tipis + Bilah 4 tombol aksi TINGGI TETAP 44 dp (bebas melar!)
            let (div_rect, _) = ui.allocate_exact_size(vec2(card_w, 1.0), Sense::hover());
            ui.painter()
                .rect_filled(div_rect, CornerRadius::ZERO, colors.card_divider);

            ui.allocate_ui_with_layout(
                vec2(card_w, 44.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Hapus / Batalkan (44x44 dp)
                    let trash_tip = if is_terminal {
                        "Hapus dari daftar"
                    } else {
                        "Batalkan unduhan"
                    };
                    if android_tinted_action_button(
                        ui,
                        IconKind::Trash,
                        colors.danger,
                        colors.danger_soft,
                        trash_tip,
                        true,
                    )
                    .clicked()
                    {
                        action = if is_terminal {
                            DownloadRowAction::Remove(task.id.clone())
                        } else {
                            DownloadRowAction::Cancel(task.id.clone())
                        };
                    }

                    // Buka folder (44x44 dp)
                    if android_tinted_action_button(
                        ui,
                        IconKind::FolderSolid,
                        colors.text_primary,
                        colors.circle_bg,
                        "Tampilkan di folder",
                        true,
                    )
                    .clicked()
                    {
                        action = DownloadRowAction::RevealInFolder {
                            output_path: task.output_path.clone(),
                            fallback_dir: task.request.output_dir.clone(),
                        };
                    }

                    // Ulangi / pilih kualitas lagi (44x44 dp)
                    let reload_tip = if is_completed {
                        "Pilih kualitas lagi"
                    } else {
                        "Coba unduh ulang"
                    };
                    if android_tinted_action_button(
                        ui,
                        IconKind::ReloadArrow,
                        colors.text_primary,
                        colors.circle_bg,
                        reload_tip,
                        true,
                    )
                    .clicked()
                    {
                        action = if is_failed || is_cancelled {
                            DownloadRowAction::Retry(task.id.clone())
                        } else {
                            DownloadRowAction::ExtractAgain(task.request.url.clone())
                        };
                    }

                    // Putar / Selesai / Lanjutkan / Spinner aktif (44x44 dp)
                    if is_completed {
                        let can_open = task.output_path.is_some();
                        if android_tinted_action_button(
                            ui,
                            IconKind::CheckCircle,
                            colors.success,
                            colors.success_soft,
                            if can_open {
                                "Selesai · Ketuk untuk memutar"
                            } else {
                                "Selesai diunduh"
                            },
                            can_open,
                        )
                        .clicked()
                        {
                            if let Some(path) = task.output_path.as_ref() {
                                action = DownloadRowAction::OpenFile(path.clone());
                            }
                        }
                    } else if is_failed || is_cancelled {
                        if android_tinted_action_button(
                            ui,
                            IconKind::Play,
                            colors.text_primary,
                            colors.circle_bg,
                            "Coba unduh ulang",
                            true,
                        )
                        .clicked()
                        {
                            action = DownloadRowAction::Retry(task.id.clone());
                        }
                    } else {
                        let (spin_rect, _) =
                            ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
                        let angle = (ui.ctx().input(|i| i.time) * 4.5) as f32;
                        paint_refresh_icon(
                            ui.painter(),
                            Rect::from_center_size(spin_rect.center(), vec2(18.0, 18.0)),
                            colors.accent_text,
                            angle,
                        );
                        ui.ctx().request_repaint();
                    }

                    // Tampilkan ukuran berkas unduhan di sisi kiri baris aksi (jika tersedia)
                    if let Some(size_lbl) = format_bytes(
                        task.progress
                            .as_ref()
                            .and_then(|p| p.total_bytes.or(Some(p.downloaded_bytes)))
                            .filter(|&b| b > 0),
                    ) {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label(
                                RichText::new(size_lbl)
                                    .size(12.0)
                                    .color(colors.text_secondary),
                            );
                        });
                    }
                },
            );
        });

    action
}

/// Tombol aksi kartu unduhan berukuran sentuh `44x44 dp` dengan umpan balik sentuh jelas.
fn android_tinted_action_button(
    ui: &mut Ui,
    icon: IconKind,
    color: Color32,
    pressed_bg: Color32,
    tooltip: &str,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 44.0), sense);
    if ui.is_rect_visible(rect) {
        if enabled && (resp.is_pointer_button_down_on() || resp.hovered()) {
            ui.painter().circle_filled(rect.center(), 18.0, pressed_bg);
        }
        let fg = if enabled {
            color
        } else {
            color.gamma_multiply(0.45)
        };
        paint_icon(
            ui.painter(),
            Rect::from_center_size(rect.center(), vec2(18.5, 18.5)),
            icon,
            fg,
        );
    }
    let resp = if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    resp.on_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doodle_wallpaper_decodes_see_zbin_for_dark_and_light_modes() {
        let dark = decode_doodle_wallpaper(ThemeMode::Dark);
        assert_eq!(dark.size, [WALLPAPER_W, WALLPAPER_H]);
        let has_base = dark
            .pixels
            .iter()
            .any(|&p| p == Color32::from_rgb(11, 20, 26));
        let has_doodle = dark.pixels.iter().any(|&p| p.r() > 14);
        assert!(
            has_base,
            "wallpaper gelap harus memiliki warna dasar #0B141A"
        );
        assert!(
            has_doodle,
            "wallpaper gelap harus memiliki garis doodle halus"
        );

        let light = decode_doodle_wallpaper(ThemeMode::Light);
        assert_eq!(light.size, [WALLPAPER_W, WALLPAPER_H]);
        assert!(light.pixels.iter().any(|&p| p.r() < 232));
    }

    #[test]
    fn see_orbit_renders_non_empty_gradient_petals_in_idle_and_busy_modes() {
        let mut buf = vec![Color32::TRANSPARENT; ORBIT_TEX_DIM * ORBIT_TEX_DIM];
        render_orbit_pixels(0.5, false, &mut buf);
        let idle_opaque = buf.iter().filter(|p| p.a() > 200).count();
        assert!(
            idle_opaque > 1500,
            "orbit idle harus merender 7 kelopak jelas"
        );

        render_orbit_pixels(0.5, true, &mut buf);
        let busy_visible = buf.iter().filter(|p| p.a() > 40).count();
        assert!(
            busy_visible > 1500,
            "orbit busy harus merender animasi komet 7 kelopak"
        );
    }

    #[test]
    fn platform_chips_update_placeholder_and_filter_downloads() {
        assert_eq!(platform_placeholder(None), "Tempel tautan video di sini...");
        assert_eq!(
            platform_placeholder(Some(Platform::TikTok)),
            "Tempel tautan TikTok di sini..."
        );
        assert_eq!(
            platform_placeholder(Some(Platform::YouTube)),
            "Tempel tautan YouTube di sini..."
        );
        assert!(task_matches_platform_filter(Platform::YouTube, None));
        assert!(task_matches_platform_filter(
            Platform::YouTube,
            Some(Platform::YouTube)
        ));
        assert!(!task_matches_platform_filter(
            Platform::YouTube,
            Some(Platform::TikTok)
        ));
    }

    #[test]
    fn official_platform_logos_atlas_decodes_all_seven_brand_slots() {
        let atlas = decode_platform_logos_atlas();
        assert_eq!(atlas.size, [448, 64]);
        assert_eq!(atlas.pixels[0].a(), 0, "latar atlas harus transparan");
        for slot in 0..PLATFORM_LOGO_SLOTS {
            let x0 = slot * 64;
            let mut opaque = 0usize;
            for y in 0..64 {
                for x in x0..x0 + 64 {
                    if atlas.pixels[y * 448 + x].a() > 200 {
                        opaque += 1;
                    }
                }
            }
            assert!(
                opaque > 400,
                "slot logo brand #{slot} harus berisi piksel logo yang jelas"
            );
        }
    }

    #[test]
    fn kinetic_scroll_glides_exponentially_and_clamps_to_bounds() {
        let mut offset = 0.0_f32;
        let mut vel = 900.0_f32;
        for _ in 0..90 {
            let (next_o, next_v) = step_kinetic_scroll(offset, vel, 1000.0, 1.0 / 60.0);
            assert!(next_o >= offset);
            assert!(next_v <= vel);
            offset = next_o;
            vel = next_v;
        }
        assert!(offset > 200.0 && offset < 300.0, "offset={offset}");
        assert!(
            vel < 12.0,
            "harus melambat halus hingga berhenti: vel={vel}"
        );

        // Pastikan tepi atas/bawah tertahan rapat tanpa overshoot keluar batas
        let (clamped, v_end) = step_kinetic_scroll(995.0, 800.0, 1000.0, 1.0 / 60.0);
        assert_eq!(clamped, 1000.0);
        assert_eq!(v_end, 0.0);
    }
}
