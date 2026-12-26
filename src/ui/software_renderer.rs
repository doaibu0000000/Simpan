//! Rasterizer 2D CPU murni Rust untuk `egui` Mesh (dipakai bersama oleh Windows GDI & Android `ANativeWindow`).
//!
//! - Nol driver GPU 3D di memori proses (tidak memuat `nvoglv64.dll` di Windows maupun shader cache Mali/Adreno di Android).
//! - Mendukung penulisan langsung ke buffer dengan `stride` sewenang-wenang (zero-copy ke `ANativeWindow_Buffer` Android).
//! - Menggunakan tata urutan piksel native (`BGRA` di Windows, `RGBA` di Android) dan piramida mipmap CPU ringkas.

use std::collections::HashMap;

use egui::epaint::{ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{Pos2, TextureFilter, TextureId, TextureOptions, TextureWrapMode};

#[inline(always)]
pub(crate) fn pack_rgba(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
    #[cfg(windows)]
    {
        [b, g, r, a]
    }
    #[cfg(not(windows))]
    {
        [r, g, b, a]
    }
}

// ---------------------------------------------------------------------------
// Tekstur CPU (premultiplied + mipmap piramida untuk thumbnail HD tajam)
// ---------------------------------------------------------------------------

struct MipLevel {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 4]>,
}

struct CpuTexture {
    mips: Vec<MipLevel>,
    uv_zero: [u8; 4],
    options: TextureOptions,
    is_opaque: bool,
    is_white_alpha: bool,
    generation: u64,
}

impl CpuTexture {
    fn from_image_data(image: &ImageData, options: TextureOptions, generation: u64) -> Self {
        let ImageData::Color(color_img) = image;
        let width = color_img.size[0];
        let height = color_img.size[1];
        let mut pixels = Vec::with_capacity(color_img.pixels.len());
        let mut is_opaque = true;
        let mut is_white_alpha = true;
        for c in &color_img.pixels {
            let a = c.a();
            if a != 255 {
                is_opaque = false;
            }
            if c.r() != a || c.g() != a || c.b() != a {
                is_white_alpha = false;
            }
            pixels.push(pack_rgba(c.r(), c.g(), c.b(), a));
        }
        let uv_zero = pixels.first().copied().unwrap_or([255, 255, 255, 255]);
        let mut tex = Self {
            mips: vec![MipLevel {
                width,
                height,
                pixels,
            }],
            uv_zero,
            options,
            is_opaque,
            is_white_alpha,
            generation,
        };
        tex.rebuild_mipmaps_if_needed();
        tex
    }

    /// Memperbarui seluruh piksel tekstur di tempat bila dimensi sama (0 alokasi heap per frame).
    fn overwrite_in_place(
        &mut self,
        image: &ImageData,
        options: TextureOptions,
        generation: u64,
    ) -> bool {
        let ImageData::Color(color_img) = image;
        let [w, h] = color_img.size;
        let Some(base) = self.mips.first_mut() else {
            return false;
        };
        if base.width != w || base.height != h || base.pixels.len() != color_img.pixels.len() {
            return false;
        }
        let mut is_opaque = true;
        let mut is_white_alpha = true;
        for (dst, c) in base.pixels.iter_mut().zip(color_img.pixels.iter()) {
            let a = c.a();
            if a != 255 {
                is_opaque = false;
            }
            if c.r() != a || c.g() != a || c.b() != a {
                is_white_alpha = false;
            }
            *dst = pack_rgba(c.r(), c.g(), c.b(), a);
        }
        self.uv_zero = base.pixels.first().copied().unwrap_or([255, 255, 255, 255]);
        self.options = options;
        self.is_opaque = is_opaque;
        self.is_white_alpha = is_white_alpha;
        self.generation = generation;
        self.rebuild_mipmaps_if_needed();
        true
    }

    fn update_subrect(&mut self, pos: [usize; 2], image: &ImageData, generation: u64) {
        let ImageData::Color(color_img) = image;
        let [sw, sh] = color_img.size;
        let Some(base) = self.mips.first_mut() else {
            return;
        };
        let [px, py] = pos;
        for y in 0..sh {
            let dy = py + y;
            if dy >= base.height {
                break;
            }
            let src_row = &color_img.pixels[y * sw..(y + 1) * sw];
            let dst_off = dy * base.width + px;
            let copy_w = sw.min(base.width.saturating_sub(px));
            for x in 0..copy_w {
                let c = src_row[x];
                let a = c.a();
                if a != 255 {
                    self.is_opaque = false;
                }
                if c.r() != a || c.g() != a || c.b() != a {
                    self.is_white_alpha = false;
                }
                base.pixels[dst_off + x] = pack_rgba(c.r(), c.g(), c.b(), a);
            }
        }
        if let Some(&first) = base.pixels.first() {
            self.uv_zero = first;
        }
        self.generation = generation;
        self.rebuild_mipmaps_if_needed();
    }

    fn rebuild_mipmaps_if_needed(&mut self) {
        self.mips.truncate(1);
        if self.options.mipmap_mode.is_none() {
            return;
        }
        // Cukup 1 tingkat mipmap (½ ukuran) bila sisi terpanjang > 180 px: hemat RAM & tetap tajam.
        for _ in 0..2 {
            let prev = self.mips.last().expect("mip 0 selalu ada");
            if prev.width.max(prev.height) <= 180 {
                break;
            }
            let nw = (prev.width / 2).max(1);
            let nh = (prev.height / 2).max(1);
            let mut next = vec![[0u8; 4]; nw * nh];
            for y in 0..nh {
                let sy0 = (y * 2).min(prev.height - 1);
                let sy1 = (sy0 + 1).min(prev.height - 1);
                for x in 0..nw {
                    let sx0 = (x * 2).min(prev.width - 1);
                    let sx1 = (sx0 + 1).min(prev.width - 1);
                    let p00 = prev.pixels[sy0 * prev.width + sx0];
                    let p10 = prev.pixels[sy0 * prev.width + sx1];
                    let p01 = prev.pixels[sy1 * prev.width + sx0];
                    let p11 = prev.pixels[sy1 * prev.width + sx1];
                    next[y * nw + x] = [
                        ((p00[0] as u16 + p10[0] as u16 + p01[0] as u16 + p11[0] as u16 + 2) >> 2)
                            as u8,
                        ((p00[1] as u16 + p10[1] as u16 + p01[1] as u16 + p11[1] as u16 + 2) >> 2)
                            as u8,
                        ((p00[2] as u16 + p10[2] as u16 + p01[2] as u16 + p11[2] as u16 + 2) >> 2)
                            as u8,
                        ((p00[3] as u16 + p10[3] as u16 + p01[3] as u16 + p11[3] as u16 + 2) >> 2)
                            as u8,
                    ];
                }
            }
            self.mips.push(MipLevel {
                width: nw,
                height: nh,
                pixels: next,
            });
        }
    }

    #[inline(always)]
    fn base_size(&self) -> (f32, f32) {
        let b = &self.mips[0];
        (b.width as f32, b.height as f32)
    }

    #[inline(always)]
    fn select_mip(&self, texel_step: f32) -> &MipLevel {
        if self.mips.len() <= 1 || texel_step <= 1.35 {
            return &self.mips[0];
        }
        let level = (texel_step.log2().floor().max(0.0) as usize).min(self.mips.len() - 1);
        &self.mips[level]
    }

    #[inline(always)]
    fn sample_level_bilinear(&self, mip: &MipLevel, u: f32, v: f32) -> [u8; 4] {
        let repeat = self.options.wrap_mode == TextureWrapMode::Repeat;
        if !repeat && u == 0.0 && v == 0.0 {
            return self.uv_zero;
        }
        let w = mip.width as i32;
        let h = mip.height as i32;
        if w <= 0 || h <= 0 {
            return [255, 255, 255, 255];
        }

        let sx = u * (w as f32) - 0.5;
        let sy = v * (h as f32) - 0.5;
        let x0 = sx.floor() as i32;
        let y0 = sy.floor() as i32;
        let fx = ((sx - x0 as f32) * 256.0) as u32;
        let fy = ((sy - y0 as f32) * 256.0) as u32;

        let (x0c, y0c) = if repeat {
            (x0.rem_euclid(w) as usize, y0.rem_euclid(h) as usize)
        } else {
            (x0.clamp(0, w - 1) as usize, y0.clamp(0, h - 1) as usize)
        };
        let c00 = mip.pixels[y0c * mip.width + x0c];

        if self.options.magnification == TextureFilter::Nearest || (fx == 0 && fy == 0) {
            return c00;
        }

        let (x1c, y1c) = if repeat {
            (
                (x0 + 1).rem_euclid(w) as usize,
                (y0 + 1).rem_euclid(h) as usize,
            )
        } else {
            (
                (x0 + 1).clamp(0, w - 1) as usize,
                (y0 + 1).clamp(0, h - 1) as usize,
            )
        };
        let c10 = mip.pixels[y0c * mip.width + x1c];
        let c01 = mip.pixels[y1c * mip.width + x0c];
        let c11 = mip.pixels[y1c * mip.width + x1c];

        let ifx = 256 - fx;
        let ify = 256 - fy;
        let w00 = ifx * ify;
        let w10 = fx * ify;
        let w01 = ifx * fy;
        let w11 = fx * fy;

        [
            ((c00[0] as u32 * w00
                + c10[0] as u32 * w10
                + c01[0] as u32 * w01
                + c11[0] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[1] as u32 * w00
                + c10[1] as u32 * w10
                + c01[1] as u32 * w01
                + c11[1] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[2] as u32 * w00
                + c10[2] as u32 * w10
                + c01[2] as u32 * w01
                + c11[2] as u32 * w11
                + 32768)
                >> 16) as u8,
            ((c00[3] as u32 * w00
                + c10[3] as u32 * w10
                + c01[3] as u32 * w01
                + c11[3] as u32 * w11
                + 32768)
                >> 16) as u8,
        ]
    }
}

// ---------------------------------------------------------------------------
// Rasterizer Software CPU untuk egui Mesh (premultiplied Porter-Duff Over)
// ---------------------------------------------------------------------------

#[inline(always)]
fn div255(x: u32) -> u8 {
    (((x + 128) * 257) >> 16) as u8
}

#[inline(always)]
fn mul_px(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    if b == [255, 255, 255, 255] {
        return a;
    }
    if a == [255, 255, 255, 255] {
        return b;
    }
    [
        div255(a[0] as u32 * b[0] as u32),
        div255(a[1] as u32 * b[1] as u32),
        div255(a[2] as u32 * b[2] as u32),
        div255(a[3] as u32 * b[3] as u32),
    ]
}

/// Blending Porter-Duff Source-Over premultiplied: `dst = src + dst * (1 - src.a)`.
#[inline(always)]
pub(crate) fn blend_over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
    let sa = src[3];
    if sa == 255 {
        return src;
    }
    if sa == 0 && src[0] == 0 && src[1] == 0 && src[2] == 0 {
        return dst;
    }
    let inv_a = 255 - sa as u32;
    [
        src[0].saturating_add(div255(dst[0] as u32 * inv_a)),
        src[1].saturating_add(div255(dst[1] as u32 * inv_a)),
        src[2].saturating_add(div255(dst[2] as u32 * inv_a)),
        sa.saturating_add(div255(dst[3] as u32 * inv_a)),
    ]
}

#[inline(always)]
fn vertex_px(v: &Vertex) -> [u8; 4] {
    pack_rgba(v.color.r(), v.color.g(), v.color.b(), v.color.a())
}

#[inline(always)]
fn edge_fn(ax: f32, ay: f32, bx: f32, by: f32, px: f32, py: f32) -> f32 {
    (bx - ax) * (py - ay) - (by - ay) * (px - ax)
}

#[inline(always)]
fn is_top_left(ax: f32, ay: f32, bx: f32, by: f32) -> bool {
    let dy = by - ay;
    let dx = bx - ax;
    dy < 0.0 || (dy == 0.0 && dx > 0.0)
}

#[cfg(any(target_os = "android", test))]
struct CachedFullscreenBg {
    tex_id: TextureId,
    tex_gen: u64,
    width: usize,
    height: usize,
    rect_bits: [u32; 4],
    uv_bits: [u32; 4],
    color: [u8; 4],
    pixels: Vec<[u8; 4]>,
}

pub(crate) struct SoftwareRenderer {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) framebuffer: Vec<[u8; 4]>,
    textures: HashMap<TextureId, CpuTexture>,
    next_tex_gen: u64,
    #[cfg(any(target_os = "android", test))]
    cached_bg: Option<CachedFullscreenBg>,
}

impl SoftwareRenderer {
    pub(crate) fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            framebuffer: Vec::new(),
            textures: HashMap::new(),
            next_tex_gen: 1,
            #[cfg(any(target_os = "android", test))]
            cached_bg: None,
        }
    }

    pub(crate) fn resize(&mut self, width: usize, height: usize) {
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.framebuffer
                .resize(width * height, pack_rgba(0x1C, 0x1C, 0x1C, 0xFF));
            if self.framebuffer.capacity() > width * height + 262_144 {
                self.framebuffer.shrink_to_fit();
            }
            #[cfg(any(target_os = "android", test))]
            {
                self.cached_bg = None;
            }
        }
    }

    pub(crate) fn release_framebuffer(&mut self) {
        self.width = 0;
        self.height = 0;
        self.framebuffer = Vec::new();
        #[cfg(any(target_os = "android", test))]
        {
            self.cached_bg = None;
        }
    }

    pub(crate) fn apply_texture_delta(&mut self, id: TextureId, delta: &ImageDelta) {
        self.next_tex_gen = self.next_tex_gen.wrapping_add(1).max(1);
        let generation = self.next_tex_gen;
        if let Some(pos) = delta.pos {
            if let Some(tex) = self.textures.get_mut(&id) {
                tex.update_subrect(pos, &delta.image, generation);
                return;
            }
        } else if let Some(tex) = self.textures.get_mut(&id) {
            if tex.overwrite_in_place(&delta.image, delta.options, generation) {
                return;
            }
        }
        let tex = CpuTexture::from_image_data(&delta.image, delta.options, generation);
        self.textures.insert(id, tex);
    }

    pub(crate) fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
        #[cfg(any(target_os = "android", test))]
        if self.cached_bg.as_ref().is_some_and(|bg| bg.tex_id == id) {
            self.cached_bg = None;
        }
    }

    /// Menyiapkan cache raster wallpaper layar penuh sekali saja untuk Android sehingga setiap
    /// redraw penuh (saat keyboard naik/turun, geser chip, atau buka Bottom Sheet) hanya perlu
    /// menyalin memori (`memcpy` < 0,5 ms) alih-alih menyaring ulang 1,15 juta piksel.
    #[cfg(any(target_os = "android", test))]
    fn ensure_cached_fullscreen_bg(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        width: usize,
        height: usize,
        pixels_per_point: f32,
    ) -> bool {
        let Some((tex_id, tex_gen, quad)) = extract_fullscreen_opaque_wallpaper(
            primitives,
            &self.textures,
            width,
            height,
            pixels_per_point,
        ) else {
            return false;
        };

        let rect_bits = [
            quad.rect[0].to_bits(),
            quad.rect[1].to_bits(),
            quad.rect[2].to_bits(),
            quad.rect[3].to_bits(),
        ];
        let uv_bits = [
            quad.uv_rect[0].to_bits(),
            quad.uv_rect[1].to_bits(),
            quad.uv_rect[2].to_bits(),
            quad.uv_rect[3].to_bits(),
        ];

        let cache_hit = self.cached_bg.as_ref().is_some_and(|bg| {
            bg.tex_id == tex_id
                && bg.tex_gen == tex_gen
                && bg.width == width
                && bg.height == height
                && bg.rect_bits == rect_bits
                && bg.uv_bits == uv_bits
                && bg.color == quad.color
                && bg.pixels.len() == width * height
        });

        if !cache_hit {
            let Some(tex) = self.textures.get(&tex_id) else {
                return false;
            };
            let mut pixels = vec![[0u8; 4]; width * height];
            draw_axis_aligned_quad(
                &mut pixels,
                width,
                quad.rect,
                quad.uv_rect,
                quad.color,
                quad.uv_varies,
                tex,
                [0, 0, width as i32, height as i32],
            );
            self.cached_bg = Some(CachedFullscreenBg {
                tex_id,
                tex_gen,
                width,
                height,
                rect_bits,
                uv_bits,
                color: quad.color,
                pixels,
            });
        }

        true
    }

    pub(crate) fn paint_primitives(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        clear_rgb: [u8; 3],
    ) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return;
        }
        #[cfg(any(target_os = "android", test))]
        if self.ensure_cached_fullscreen_bg(primitives, w, h, pixels_per_point) {
            let mut fb = std::mem::take(&mut self.framebuffer);
            if fb.len() >= w * h {
                if let Some(bg) = self.cached_bg.as_ref() {
                    fb[..w * h].copy_from_slice(&bg.pixels[..w * h]);
                }
                let fb_w = w as i32;
                let fb_h = h as i32;
                for cp in &primitives[1..] {
                    let Primitive::Mesh(mesh) = &cp.primitive else {
                        continue;
                    };
                    let min_x = (cp.clip_rect.min.x * pixels_per_point)
                        .floor()
                        .clamp(0.0, fb_w as f32) as i32;
                    let min_y = (cp.clip_rect.min.y * pixels_per_point)
                        .floor()
                        .clamp(0.0, fb_h as f32) as i32;
                    let max_x = (cp.clip_rect.max.x * pixels_per_point)
                        .ceil()
                        .clamp(0.0, fb_w as f32) as i32;
                    let max_y = (cp.clip_rect.max.y * pixels_per_point)
                        .ceil()
                        .clamp(0.0, fb_h as f32) as i32;
                    if min_x >= max_x || min_y >= max_y {
                        continue;
                    }
                    let Some(tex) = self.textures.get(&mesh.texture_id) else {
                        continue;
                    };
                    draw_mesh(
                        &mut fb,
                        w,
                        mesh,
                        tex,
                        pixels_per_point,
                        [min_x, min_y, max_x, max_y],
                    );
                }
            }
            self.framebuffer = fb;
            return;
        }

        let mut fb = std::mem::take(&mut self.framebuffer);
        self.paint_primitives_into(&mut fb, w, h, w, primitives, pixels_per_point, clear_rgb);
        self.framebuffer = fb;
    }

    /// Merasterisasi ulang hanya area kotak kotor (`region = [rx0, ry0, rx1, ry1]` dalam piksel)
    /// ke framebuffer CPU yang persisten sehingga animasi lokal (seperti orbit 124 dp) hanya
    /// menggambar ~4% piksel layar dan mengunci 60+ FPS stabil.
    #[cfg(any(target_os = "android", test))]
    pub(crate) fn paint_primitives_region(
        &mut self,
        primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        clear_rgb: [u8; 3],
        region: [i32; 4],
    ) {
        let w = self.width;
        let h = self.height;
        if w == 0 || h == 0 {
            return;
        }
        let rx0 = region[0].clamp(0, w as i32);
        let ry0 = region[1].clamp(0, h as i32);
        let rx1 = region[2].clamp(0, w as i32);
        let ry1 = region[3].clamp(0, h as i32);
        if rx0 >= rx1 || ry0 >= ry1 {
            return;
        }

        let occluder_idx = last_opaque_quad_covering_region(
            primitives,
            &self.textures,
            pixels_per_point,
            [rx0, ry0, rx1, ry1],
        );

        let used_cached_bg = if occluder_idx.is_some() {
            false
        } else {
            self.ensure_cached_fullscreen_bg(primitives, w, h, pixels_per_point)
        };

        let mut fb = std::mem::take(&mut self.framebuffer);
        if fb.len() < w * h {
            self.framebuffer = fb;
            return;
        }

        let start_idx = if let Some(occ_idx) = occluder_idx {
            // Primitif di `occ_idx` diawali quad buram penuh yang menutupi 100% area kotor
            // (misal viewport Bottom Sheet): lewati salin wallpaper, scrim, dan UI di bawahnya.
            occ_idx
        } else if used_cached_bg {
            if let Some(bg) = self.cached_bg.as_ref() {
                let xs = rx0 as usize;
                let xe = rx1 as usize;
                for y in ry0..ry1 {
                    let row = (y as usize) * w;
                    fb[row + xs..row + xe].copy_from_slice(&bg.pixels[row + xs..row + xe]);
                }
            }
            1
        } else {
            let skip_clear = first_primitive_covers_opaque_fullscreen(
                primitives,
                &self.textures,
                w,
                h,
                pixels_per_point,
            );
            if !skip_clear {
                let clear_px = pack_rgba(clear_rgb[0], clear_rgb[1], clear_rgb[2], 0xFF);
                let xs = rx0 as usize;
                let xe = rx1 as usize;
                for y in ry0..ry1 {
                    let row = (y as usize) * w;
                    fb[row + xs..row + xe].fill(clear_px);
                }
            }
            0
        };

        for cp in &primitives[start_idx..] {
            let Primitive::Mesh(mesh) = &cp.primitive else {
                continue;
            };
            let min_x = ((cp.clip_rect.min.x * pixels_per_point).floor() as i32).max(rx0);
            let min_y = ((cp.clip_rect.min.y * pixels_per_point).floor() as i32).max(ry0);
            let max_x = ((cp.clip_rect.max.x * pixels_per_point).ceil() as i32).min(rx1);
            let max_y = ((cp.clip_rect.max.y * pixels_per_point).ceil() as i32).min(ry1);

            if min_x >= max_x || min_y >= max_y {
                continue;
            }

            let Some(tex) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            draw_mesh(
                &mut fb,
                w,
                mesh,
                tex,
                pixels_per_point,
                [min_x, min_y, max_x, max_y],
            );
        }

        self.framebuffer = fb;
    }

    /// Merasterisasi langsung ke buffer target eksternal dengan `stride` baris tertentu
    /// (dipakai zero-copy oleh Android `ANativeWindow_Buffer` maupun internal Windows DIB).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_primitives_into(
        &self,
        fb: &mut [[u8; 4]],
        width: usize,
        height: usize,
        stride: usize,
        primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        clear_rgb: [u8; 3],
    ) {
        if width == 0 || height == 0 || stride < width || fb.len() < height * stride {
            return;
        }
        // Lewati pengosongan buffer awal bila primitif pertama adalah persegi buram layar penuh
        // (seperti wallpaper doodle Android) untuk memangkas 50% bandwidth tulis RAM per frame.
        let skip_clear = first_primitive_covers_opaque_fullscreen(
            primitives,
            &self.textures,
            width,
            height,
            pixels_per_point,
        );
        if !skip_clear {
            let clear_px = pack_rgba(clear_rgb[0], clear_rgb[1], clear_rgb[2], 0xFF);
            if stride == width {
                fb[..width * height].fill(clear_px);
            } else {
                for y in 0..height {
                    let row = y * stride;
                    fb[row..row + width].fill(clear_px);
                }
            }
        }

        let fb_w = width as i32;
        let fb_h = height as i32;

        for cp in primitives {
            let Primitive::Mesh(mesh) = &cp.primitive else {
                continue;
            };
            let min_x = (cp.clip_rect.min.x * pixels_per_point)
                .floor()
                .clamp(0.0, fb_w as f32) as i32;
            let min_y = (cp.clip_rect.min.y * pixels_per_point)
                .floor()
                .clamp(0.0, fb_h as f32) as i32;
            let max_x = (cp.clip_rect.max.x * pixels_per_point)
                .ceil()
                .clamp(0.0, fb_w as f32) as i32;
            let max_y = (cp.clip_rect.max.y * pixels_per_point)
                .ceil()
                .clamp(0.0, fb_h as f32) as i32;

            if min_x >= max_x || min_y >= max_y {
                continue;
            }

            let Some(tex) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            draw_mesh(
                fb,
                stride,
                mesh,
                tex,
                pixels_per_point,
                [min_x, min_y, max_x, max_y],
            );
        }
    }
}

struct AxisAlignedQuad {
    rect: [f32; 4],
    uv_rect: [f32; 4],
    color: [u8; 4],
    uv_varies: bool,
}

#[allow(clippy::too_many_arguments)]
fn try_extract_axis_aligned_quad(
    v0: &Vertex,
    v1: &Vertex,
    v2: &Vertex,
    v3: &Vertex,
    v4: &Vertex,
    v5: &Vertex,
    ppp: f32,
) -> Option<AxisAlignedQuad> {
    let c0 = vertex_px(v0);
    if vertex_px(v1) != c0
        || vertex_px(v2) != c0
        || vertex_px(v3) != c0
        || vertex_px(v4) != c0
        || vertex_px(v5) != c0
    {
        return None;
    }

    let verts = [v0, v1, v2, v3, v4, v5];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for v in verts {
        let px = v.pos.x * ppp;
        let py = v.pos.y * ppp;
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }

    if max_x - min_x <= 0.0 || max_y - min_y <= 0.0 {
        return None;
    }

    let eps = 0.01;
    let mut corner_uv: [Option<Pos2>; 4] = [None; 4];
    for v in verts {
        let px = v.pos.x * ppp;
        let py = v.pos.y * ppp;
        let is_left = (px - min_x).abs() <= eps;
        let is_right = (px - max_x).abs() <= eps;
        let is_top = (py - min_y).abs() <= eps;
        let is_bottom = (py - max_y).abs() <= eps;
        let idx = match (is_left, is_right, is_top, is_bottom) {
            (true, false, true, false) => 0,
            (false, true, true, false) => 1,
            (true, false, false, true) => 2,
            (false, true, false, true) => 3,
            _ => return None,
        };
        if let Some(prev_uv) = corner_uv[idx] {
            if (prev_uv.x - v.uv.x).abs() > 1e-5 || (prev_uv.y - v.uv.y).abs() > 1e-5 {
                return None;
            }
        } else {
            corner_uv[idx] = Some(v.uv);
        }
    }

    let uv_tl = corner_uv[0]?;
    let uv_tr = corner_uv[1]?;
    let uv_bl = corner_uv[2]?;
    let uv_br = corner_uv[3]?;

    if (uv_tl.y - uv_tr.y).abs() > 1e-5
        || (uv_bl.y - uv_br.y).abs() > 1e-5
        || (uv_tl.x - uv_bl.x).abs() > 1e-5
        || (uv_tr.x - uv_br.x).abs() > 1e-5
    {
        return None;
    }

    let a1 = edge_fn(
        v0.pos.x * ppp,
        v0.pos.y * ppp,
        v1.pos.x * ppp,
        v1.pos.y * ppp,
        v2.pos.x * ppp,
        v2.pos.y * ppp,
    )
    .abs();
    let a2 = edge_fn(
        v3.pos.x * ppp,
        v3.pos.y * ppp,
        v4.pos.x * ppp,
        v4.pos.y * ppp,
        v5.pos.x * ppp,
        v5.pos.y * ppp,
    )
    .abs();
    let expected = 2.0 * (max_x - min_x) * (max_y - min_y);
    if ((a1 + a2) - expected).abs() > 0.5 {
        return None;
    }

    let uv_varies = (uv_tl.x - uv_tr.x).abs() > 1e-6 || (uv_tl.y - uv_bl.y).abs() > 1e-6;
    Some(AxisAlignedQuad {
        rect: [min_x, min_y, max_x, max_y],
        uv_rect: [uv_tl.x, uv_tl.y, uv_br.x, uv_br.y],
        color: c0,
        uv_varies,
    })
}

fn draw_mesh(
    fb: &mut [[u8; 4]],
    stride: usize,
    mesh: &Mesh,
    tex: &CpuTexture,
    ppp: f32,
    clip: [i32; 4],
) {
    let indices = &mesh.indices;
    let vertices = &mesh.vertices;
    if indices.len() < 3 || vertices.is_empty() {
        return;
    }

    let [cx0, cy0, cx1, cy1] = clip;
    let mut i = 0usize;

    while i + 2 < indices.len() {
        let i0 = indices[i] as usize;
        let i1 = indices[i + 1] as usize;
        let i2 = indices[i + 2] as usize;
        if i0 >= vertices.len() || i1 >= vertices.len() || i2 >= vertices.len() {
            i += 3;
            continue;
        }

        if i + 5 < indices.len() {
            let i3 = indices[i + 3] as usize;
            let i4 = indices[i + 4] as usize;
            let i5 = indices[i + 5] as usize;
            if i3 < vertices.len() && i4 < vertices.len() && i5 < vertices.len() {
                if let Some(quad) = try_extract_axis_aligned_quad(
                    &vertices[i0],
                    &vertices[i1],
                    &vertices[i2],
                    &vertices[i3],
                    &vertices[i4],
                    &vertices[i5],
                    ppp,
                ) {
                    draw_axis_aligned_quad(
                        fb,
                        stride,
                        quad.rect,
                        quad.uv_rect,
                        quad.color,
                        quad.uv_varies,
                        tex,
                        clip,
                    );
                    i += 6;
                    continue;
                }
            }
        }

        draw_triangle(
            fb,
            stride,
            &vertices[i0],
            &vertices[i1],
            &vertices[i2],
            tex,
            ppp,
            [cx0, cy0, cx1, cy1],
        );
        i += 3;
    }
}

/// Memeriksa apakah primitif pertama adalah 1 quad wallpaper buram layar penuh yang dapat di-cache.
#[cfg(any(target_os = "android", test))]
fn extract_fullscreen_opaque_wallpaper(
    primitives: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, CpuTexture>,
    width: usize,
    height: usize,
    ppp: f32,
) -> Option<(TextureId, u64, AxisAlignedQuad)> {
    let cp = primitives.first()?;
    let Primitive::Mesh(mesh) = &cp.primitive else {
        return None;
    };
    if mesh.indices.len() != 6 || mesh.vertices.len() < 4 {
        return None;
    }
    let tex = textures.get(&mesh.texture_id)?;
    if !tex.is_opaque {
        return None;
    }
    let min_x = (cp.clip_rect.min.x * ppp).floor() as i32;
    let min_y = (cp.clip_rect.min.y * ppp).floor() as i32;
    let max_x = (cp.clip_rect.max.x * ppp).ceil() as i32;
    let max_y = (cp.clip_rect.max.y * ppp).ceil() as i32;
    if min_x > 0 || min_y > 0 || max_x < width as i32 || max_y < height as i32 {
        return None;
    }
    let (i0, i1, i2, i3, i4, i5) = (
        mesh.indices[0] as usize,
        mesh.indices[1] as usize,
        mesh.indices[2] as usize,
        mesh.indices[3] as usize,
        mesh.indices[4] as usize,
        mesh.indices[5] as usize,
    );
    if i0.max(i1).max(i2).max(i3).max(i4).max(i5) >= mesh.vertices.len() {
        return None;
    }
    let q = try_extract_axis_aligned_quad(
        &mesh.vertices[i0],
        &mesh.vertices[i1],
        &mesh.vertices[i2],
        &mesh.vertices[i3],
        &mesh.vertices[i4],
        &mesh.vertices[i5],
        ppp,
    )?;
    if q.color[3] == 255
        && q.uv_varies
        && q.rect[0] <= 0.5
        && q.rect[1] <= 0.5
        && q.rect[2] >= width as f32 - 0.5
        && q.rect[3] >= height as f32 - 0.5
    {
        Some((mesh.texture_id, tex.generation, q))
    } else {
        None
    }
}

/// Mencari indeks primitif terakhir yang diawali oleh quad buram 100% yang menutupi seluruh
/// `region = [rx0, ry0, rx1, ry1]`, sehingga seluruh lapisan di bawahnya (wallpaper, scrim,
/// layar utama) dapat dilewati saat menggulir di dalam Bottom Sheet.
#[cfg(any(target_os = "android", test))]
fn last_opaque_quad_covering_region(
    primitives: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, CpuTexture>,
    ppp: f32,
    region: [i32; 4],
) -> Option<usize> {
    let [rx0, ry0, rx1, ry1] = region;
    for (idx, cp) in primitives.iter().enumerate().rev() {
        let Primitive::Mesh(mesh) = &cp.primitive else {
            continue;
        };
        if mesh.indices.len() < 6 || mesh.vertices.len() < 4 {
            continue;
        }
        let cp_min_x = (cp.clip_rect.min.x * ppp).floor() as i32;
        let cp_min_y = (cp.clip_rect.min.y * ppp).floor() as i32;
        let cp_max_x = (cp.clip_rect.max.x * ppp).ceil() as i32;
        let cp_max_y = (cp.clip_rect.max.y * ppp).ceil() as i32;
        if cp_min_x > rx0 || cp_min_y > ry0 || cp_max_x < rx1 || cp_max_y < ry1 {
            continue;
        }
        let Some(tex) = textures.get(&mesh.texture_id) else {
            continue;
        };
        let (i0, i1, i2, i3, i4, i5) = (
            mesh.indices[0] as usize,
            mesh.indices[1] as usize,
            mesh.indices[2] as usize,
            mesh.indices[3] as usize,
            mesh.indices[4] as usize,
            mesh.indices[5] as usize,
        );
        if i0.max(i1).max(i2).max(i3).max(i4).max(i5) >= mesh.vertices.len() {
            continue;
        }
        let Some(q) = try_extract_axis_aligned_quad(
            &mesh.vertices[i0],
            &mesh.vertices[i1],
            &mesh.vertices[i2],
            &mesh.vertices[i3],
            &mesh.vertices[i4],
            &mesh.vertices[i5],
            ppp,
        ) else {
            continue;
        };
        let qx0 = (q.rect[0] - 0.5).ceil() as i32;
        let qy0 = (q.rect[1] - 0.5).ceil() as i32;
        let qx1 = (q.rect[2] - 0.5).ceil() as i32;
        let qy1 = (q.rect[3] - 0.5).ceil() as i32;
        if qx0 > rx0 || qy0 > ry0 || qx1 < rx1 || qy1 < ry1 {
            continue;
        }
        let is_solid_opaque = if q.uv_varies {
            tex.is_opaque && q.color[3] == 255
        } else {
            let texel = tex.sample_level_bilinear(&tex.mips[0], q.uv_rect[0], q.uv_rect[1]);
            mul_px(q.color, texel)[3] == 255
        };
        if is_solid_opaque {
            return Some(idx);
        }
    }
    None
}

/// Memeriksa apakah primitif pertama menutupi seluruh framebuffer secara buram 100%,
/// sehingga operasi `fb.fill(clear_px)` dapat dilewati tanpa artefak apa pun.
fn first_primitive_covers_opaque_fullscreen(
    primitives: &[egui::ClippedPrimitive],
    textures: &HashMap<TextureId, CpuTexture>,
    width: usize,
    height: usize,
    ppp: f32,
) -> bool {
    let Some(cp) = primitives.first() else {
        return false;
    };
    let Primitive::Mesh(mesh) = &cp.primitive else {
        return false;
    };
    if mesh.indices.len() < 6 || mesh.vertices.len() < 4 {
        return false;
    }
    let Some(tex) = textures.get(&mesh.texture_id) else {
        return false;
    };
    if !tex.is_opaque {
        return false;
    }
    let min_x = (cp.clip_rect.min.x * ppp).floor() as i32;
    let min_y = (cp.clip_rect.min.y * ppp).floor() as i32;
    let max_x = (cp.clip_rect.max.x * ppp).ceil() as i32;
    let max_y = (cp.clip_rect.max.y * ppp).ceil() as i32;
    if min_x > 0 || min_y > 0 || max_x < width as i32 || max_y < height as i32 {
        return false;
    }
    let (i0, i1, i2, i3, i4, i5) = (
        mesh.indices[0] as usize,
        mesh.indices[1] as usize,
        mesh.indices[2] as usize,
        mesh.indices[3] as usize,
        mesh.indices[4] as usize,
        mesh.indices[5] as usize,
    );
    if i0.max(i1).max(i2).max(i3).max(i4).max(i5) >= mesh.vertices.len() {
        return false;
    }
    let Some(q) = try_extract_axis_aligned_quad(
        &mesh.vertices[i0],
        &mesh.vertices[i1],
        &mesh.vertices[i2],
        &mesh.vertices[i3],
        &mesh.vertices[i4],
        &mesh.vertices[i5],
        ppp,
    ) else {
        return false;
    };
    q.color[3] == 255
        && q.rect[0] <= 0.5
        && q.rect[1] <= 0.5
        && q.rect[2] >= width as f32 - 0.5
        && q.rect[3] >= height as f32 - 0.5
}

/// Mengemas 4 kanal 8-bit ke 4 jalur 16-bit dalam 1 register `u64` (SWAR) untuk interpolasi
/// bilinear 4-kanal paralel tanpa overflow antar jalur (`255 * 256 + 128 < 65535`).
#[inline(always)]
fn unpack_rgba_u64(px: [u8; 4]) -> u64 {
    (px[0] as u64) | ((px[1] as u64) << 16) | ((px[2] as u64) << 32) | ((px[3] as u64) << 48)
}

#[inline(always)]
fn lerp_rgba_u64(a: u64, b: u64, t: u64) -> u64 {
    let it = 256 - t;
    ((a * it + b * t + 0x0080_0080_0080_0080) >> 8) & 0x00FF_00FF_00FF_00FF
}

#[inline(always)]
fn pack_rgba_u64(v: u64) -> [u8; 4] {
    [v as u8, (v >> 16) as u8, (v >> 32) as u8, (v >> 48) as u8]
}

/// Blending Porter-Duff Source-Over premultiplied 4-kanal paralel dalam 1 register `u64`
/// untuk span warna solid semi-transparan (`src[i] <= src[3]`): bit-eksak `div255`, 0 cabang.
#[inline(always)]
fn blend_span_const_premul(dst_slice: &mut [[u8; 4]], solid: [u8; 4]) {
    if solid[3] == 255 {
        dst_slice.fill(solid);
        return;
    }
    if solid == [0, 0, 0, 0] {
        return;
    }
    if solid[0] <= solid[3] && solid[1] <= solid[3] && solid[2] <= solid[3] {
        let inv_a = (255 - solid[3]) as u64;
        let src_u64 = unpack_rgba_u64(solid);
        const HALF: u64 = 0x0080_0080_0080_0080;
        const MASK: u64 = 0x00FF_00FF_00FF_00FF;
        for px in dst_slice {
            let dst_u64 = unpack_rgba_u64(*px);
            let t = dst_u64 * inv_a + HALF;
            let scaled = ((t + ((t >> 8) & MASK)) >> 8) & MASK;
            *px = pack_rgba_u64(src_u64 + scaled);
        }
    } else {
        for px in dst_slice {
            *px = blend_over(solid, *px);
        }
    }
}

#[inline(always)]
fn tighten_edge_span(v: f32, step_x: f32, inv_step_x: f32, k_lo: &mut i32, k_hi: &mut i32) -> bool {
    if step_x > 0.0 {
        if v < 0.0 {
            let need = (-v * inv_step_x).ceil() as i32;
            if need > *k_lo {
                *k_lo = need;
            }
        }
    } else if step_x < 0.0 {
        if v < 0.0 {
            return false;
        }
        let lim = (-v * inv_step_x).floor() as i32 + 1;
        if lim < *k_hi {
            *k_hi = lim;
        }
    } else if v < 0.0 {
        return false;
    }
    *k_lo < *k_hi
}

#[allow(clippy::too_many_arguments)]
fn draw_axis_aligned_quad(
    fb: &mut [[u8; 4]],
    stride: usize,
    rect: [f32; 4],
    uv_rect: [f32; 4],
    col: [u8; 4],
    uv_varies: bool,
    tex: &CpuTexture,
    clip: [i32; 4],
) {
    let [rx0, ry0, rx1, ry1] = rect;
    let [cx0, cy0, cx1, cy1] = clip;

    let x_start = ((rx0 - 0.5).ceil() as i32).max(cx0);
    let x_end = ((rx1 - 0.5).ceil() as i32).min(cx1);
    let y_start = ((ry0 - 0.5).ceil() as i32).max(cy0);
    let y_end = ((ry1 - 0.5).ceil() as i32).min(cy1);

    if x_start >= x_end || y_start >= y_end {
        return;
    }

    if !uv_varies {
        let texel = tex.sample_level_bilinear(&tex.mips[0], uv_rect[0], uv_rect[1]);
        let solid = mul_px(col, texel);
        if solid == [0, 0, 0, 0] {
            return;
        }
        let xs = x_start as usize;
        let xe = x_end as usize;
        for y in y_start..y_end {
            let row_off = (y as usize) * stride;
            blend_span_const_premul(&mut fb[row_off + xs..row_off + xe], solid);
        }
        return;
    }

    let rw = rx1 - rx0;
    let rh = ry1 - ry0;
    let du_dx = (uv_rect[2] - uv_rect[0]) / rw;
    let dv_dy = (uv_rect[3] - uv_rect[1]) / rh;
    let (tw_f, th_f) = tex.base_size();
    let texel_step = (du_dx * tw_f).abs().max((dv_dy * th_f).abs());
    let mip = tex.select_mip(texel_step);

    let tw = mip.width as i32;
    let th = mip.height as i32;
    if tw <= 0 || th <= 0 {
        return;
    }
    let tw_u = mip.width;
    let repeat = tex.options.wrap_mode == TextureWrapMode::Repeat;
    let nearest = tex.options.magnification == TextureFilter::Nearest;
    let is_white_tint = col == [255, 255, 255, 255];
    let opaque_direct = is_white_tint && tex.is_opaque;

    // Prekomputasi tabel kolom X sekali di luar loop Y di stack (0 alokasi heap untuk lebar <= 1024 px,
    // memangkas ribuan malloc/free per frame untuk ratusan glyph teks & quad antarmuka).
    const STACK_LUT_CAP: usize = 1024;
    let span_w = (x_end - x_start) as usize;
    let mut x0_stack = [0usize; STACK_LUT_CAP];
    let mut x1_stack = [0usize; STACK_LUT_CAP];
    let mut fx_stack = [0u64; STACK_LUT_CAP];
    let mut x0_heap = Vec::new();
    let mut x1_heap = Vec::new();
    let mut fx_heap = Vec::new();
    let (x0_lut, x1_lut, fx_lut): (&mut [usize], &mut [usize], &mut [u64]) =
        if span_w <= STACK_LUT_CAP {
            (
                &mut x0_stack[..span_w],
                &mut x1_stack[..span_w],
                &mut fx_stack[..span_w],
            )
        } else {
            x0_heap.resize(span_w, 0);
            x1_heap.resize(span_w, 0);
            fx_heap.resize(span_w, 0);
            (&mut x0_heap[..], &mut x1_heap[..], &mut fx_heap[..])
        };

    let mut u = uv_rect[0] + ((x_start as f32 + 0.5) - rx0) * du_dx;
    let tw_scale = tw as f32;
    for i in 0..span_w {
        let sx = u * tw_scale - 0.5;
        let xi0 = sx.floor() as i32;
        let fx = ((sx - xi0 as f32) * 256.0) as u64;
        let (c0, c1) = if repeat {
            (
                xi0.rem_euclid(tw) as usize,
                (xi0 + 1).rem_euclid(tw) as usize,
            )
        } else {
            (
                xi0.clamp(0, tw - 1) as usize,
                (xi0 + 1).clamp(0, tw - 1) as usize,
            )
        };
        x0_lut[i] = c0;
        x1_lut[i] = c1;
        fx_lut[i] = fx;
        u += du_dx;
    }

    let th_scale = th as f32;
    let xs = x_start as usize;

    for y in y_start..y_end {
        let py = y as f32 + 0.5;
        let v = uv_rect[1] + (py - ry0) * dv_dy;
        let sy = v * th_scale - 0.5;
        let yi0 = sy.floor() as i32;
        let fy = ((sy - yi0 as f32) * 256.0) as u64;
        let (y0c, y1c) = if repeat {
            (
                yi0.rem_euclid(th) as usize,
                (yi0 + 1).rem_euclid(th) as usize,
            )
        } else {
            (
                yi0.clamp(0, th - 1) as usize,
                (yi0 + 1).clamp(0, th - 1) as usize,
            )
        };
        let row0 = &mip.pixels[y0c * tw_u..(y0c + 1) * tw_u];
        let row1 = &mip.pixels[y1c * tw_u..(y1c + 1) * tw_u];
        let dst_row = &mut fb[(y as usize) * stride + xs..(y as usize) * stride + xs + span_w];

        if opaque_direct {
            if nearest {
                for (dst, &x0) in dst_row.iter_mut().zip(x0_lut.iter()) {
                    *dst = row0[x0];
                }
            } else if fy == 0 {
                for i in 0..span_w {
                    let h0 = lerp_rgba_u64(
                        unpack_rgba_u64(row0[x0_lut[i]]),
                        unpack_rgba_u64(row0[x1_lut[i]]),
                        fx_lut[i],
                    );
                    let mut p = pack_rgba_u64(h0);
                    p[3] = 255;
                    dst_row[i] = p;
                }
            } else {
                for i in 0..span_w {
                    let x0 = x0_lut[i];
                    let x1 = x1_lut[i];
                    let fx = fx_lut[i];
                    let h0 =
                        lerp_rgba_u64(unpack_rgba_u64(row0[x0]), unpack_rgba_u64(row0[x1]), fx);
                    let h1 =
                        lerp_rgba_u64(unpack_rgba_u64(row1[x0]), unpack_rgba_u64(row1[x1]), fx);
                    let mut p = pack_rgba_u64(lerp_rgba_u64(h0, h1, fy));
                    p[3] = 255;
                    dst_row[i] = p;
                }
            }
        } else if nearest {
            for (dst, &x0) in dst_row.iter_mut().zip(x0_lut.iter()) {
                let texel = row0[x0];
                let src = if is_white_tint {
                    texel
                } else {
                    mul_px(col, texel)
                };
                if src != [0, 0, 0, 0] {
                    *dst = blend_over(src, *dst);
                }
            }
        } else if tex.is_white_alpha && col[0] <= col[3] && col[1] <= col[3] && col[2] <= col[3] {
            // Jalur khusus atlas font egui (R == G == B == A): interpolasi bilinear 1 kanal alfa
            // + blending SWAR 64-bit, memangkas 4x biaya per piksel glyph saat menggulir daftar teks.
            let col_u64 = unpack_rgba_u64(col);
            let fy_u32 = fy as u32;
            let ify_u32 = 256 - fy_u32;
            const HALF: u64 = 0x0080_0080_0080_0080;
            const MASK: u64 = 0x00FF_00FF_00FF_00FF;
            for i in 0..span_w {
                let x0 = x0_lut[i];
                let x1 = x1_lut[i];
                let a00 = row0[x0][3] as u32;
                let a10 = row0[x1][3] as u32;
                let a01 = row1[x0][3] as u32;
                let a11 = row1[x1][3] as u32;
                if (a00 | a10 | a01 | a11) == 0 {
                    continue;
                }
                let fx_u32 = fx_lut[i] as u32;
                let ifx_u32 = 256 - fx_u32;
                let top = a00 * ifx_u32 + a10 * fx_u32;
                let bot = a01 * ifx_u32 + a11 * fx_u32;
                let alpha = ((top * ify_u32 + bot * fy_u32 + 32768) >> 16) as u64;
                if alpha == 0 {
                    continue;
                }
                let s_t = col_u64 * alpha + HALF;
                let src_u64 = ((s_t + ((s_t >> 8) & MASK)) >> 8) & MASK;
                let sa = src_u64 >> 48;
                if sa == 255 {
                    dst_row[i] = pack_rgba_u64(src_u64);
                } else {
                    let inv_a = 255 - sa;
                    let dst_u64 = unpack_rgba_u64(dst_row[i]);
                    let d_t = dst_u64 * inv_a + HALF;
                    let scaled = ((d_t + ((d_t >> 8) & MASK)) >> 8) & MASK;
                    dst_row[i] = pack_rgba_u64(src_u64 + scaled);
                }
            }
        } else {
            for i in 0..span_w {
                let x0 = x0_lut[i];
                let x1 = x1_lut[i];
                let fx = fx_lut[i];
                let p00 = row0[x0];
                let p10 = row0[x1];
                let p01 = row1[x0];
                let p11 = row1[x1];
                // Lewati cepat piksel transparan penuh (misal latar kosong sekitar orbit 7 kelopak)
                if (p00[3] | p10[3] | p01[3] | p11[3]) == 0 {
                    continue;
                }
                let h0 = lerp_rgba_u64(unpack_rgba_u64(p00), unpack_rgba_u64(p10), fx);
                let h1 = lerp_rgba_u64(unpack_rgba_u64(p01), unpack_rgba_u64(p11), fx);
                let texel = pack_rgba_u64(lerp_rgba_u64(h0, h1, fy));
                let src = if is_white_tint {
                    texel
                } else {
                    mul_px(col, texel)
                };
                if src != [0, 0, 0, 0] {
                    dst_row[i] = blend_over(src, dst_row[i]);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_triangle(
    fb: &mut [[u8; 4]],
    stride: usize,
    va: &Vertex,
    vb: &Vertex,
    vc: &Vertex,
    tex: &CpuTexture,
    ppp: f32,
    clip: [i32; 4],
) {
    let x0 = va.pos.x * ppp;
    let y0 = va.pos.y * ppp;
    let mut x1 = vb.pos.x * ppp;
    let mut y1 = vb.pos.y * ppp;
    let mut x2 = vc.pos.x * ppp;
    let mut y2 = vc.pos.y * ppp;

    let c0 = vertex_px(va);
    let mut c1 = vertex_px(vb);
    let mut c2 = vertex_px(vc);

    let u0 = va.uv.x;
    let v0 = va.uv.y;
    let mut u1 = vb.uv.x;
    let mut v1 = vb.uv.y;
    let mut u2 = vc.uv.x;
    let mut v2 = vc.uv.y;

    let mut area = edge_fn(x0, y0, x1, y1, x2, y2);
    if area.abs() < 1e-4 {
        return;
    }
    if area < 0.0 {
        std::mem::swap(&mut x1, &mut x2);
        std::mem::swap(&mut y1, &mut y2);
        std::mem::swap(&mut c1, &mut c2);
        std::mem::swap(&mut u1, &mut u2);
        std::mem::swap(&mut v1, &mut v2);
        area = -area;
    }

    let [cx0, cy0, cx1, cy1] = clip;
    let min_x = (x0.min(x1).min(x2).floor() as i32).max(cx0);
    let max_x = (x0.max(x1).max(x2).ceil() as i32).min(cx1);
    let min_y = (y0.min(y1).min(y2).floor() as i32).max(cy0);
    let max_y = (y0.max(y1).max(y2).ceil() as i32).min(cy1);

    if min_x >= max_x || min_y >= max_y {
        return;
    }

    let inv_area = 1.0 / area;
    let col_varies = c0 != c1 || c0 != c2;
    let uv_varies = (u0 - u1).abs() > 1e-6
        || (u0 - u2).abs() > 1e-6
        || (v0 - v1).abs() > 1e-6
        || (v0 - v2).abs() > 1e-6;

    let const_tex = if !uv_varies {
        tex.sample_level_bilinear(&tex.mips[0], u0, v0)
    } else {
        [255, 255, 255, 255]
    };

    let mip = if uv_varies && tex.mips.len() > 1 {
        let (tw, th) = tex.base_size();
        let du_dx = ((y1 - y2) * (u0 - u2) + (y2 - y0) * (u1 - u2)) * inv_area;
        let dv_dx = ((y1 - y2) * (v0 - v2) + (y2 - y0) * (v1 - v2)) * inv_area;
        let du_dy = ((x2 - x1) * (u0 - u2) + (x0 - x2) * (u1 - u2)) * inv_area;
        let dv_dy = ((x2 - x1) * (v0 - v2) + (x0 - x2) * (v1 - v2)) * inv_area;
        let step_x = (du_dx * tw).hypot(dv_dx * th);
        let step_y = (du_dy * tw).hypot(dv_dy * th);
        tex.select_mip(step_x.max(step_y))
    } else {
        &tex.mips[0]
    };

    let b0 = if is_top_left(x1, y1, x2, y2) {
        0.0
    } else {
        -1e-5
    };
    let b1 = if is_top_left(x2, y2, x0, y0) {
        0.0
    } else {
        -1e-5
    };
    let b2 = if is_top_left(x0, y0, x1, y1) {
        0.0
    } else {
        -1e-5
    };

    let step_w0_x = -(y2 - y1);
    let step_w1_x = -(y0 - y2);
    let step_w2_x = -(y1 - y0);

    let step_w0_y = x2 - x1;
    let step_w1_y = x0 - x2;
    let step_w2_y = x1 - x0;

    let start_px = min_x as f32 + 0.5;
    let start_py = min_y as f32 + 0.5;

    let mut row_w0 = edge_fn(x1, y1, x2, y2, start_px, start_py);
    let mut row_w1 = edge_fn(x2, y2, x0, y0, start_px, start_py);
    let mut row_w2 = edge_fn(x0, y0, x1, y1, start_px, start_py);

    // Jalur super cepat scanline-span untuk segitiga warna solid (!col_varies && !uv_varies):
    // memotong 95%+ biaya rasterisasi rounded-rect Bottom Sheet, kartu grup, tombol, & chip.
    if !col_varies && !uv_varies {
        let const_src = mul_px(c0, const_tex);
        if const_src == [0, 0, 0, 0] {
            return;
        }
        let span_limit = max_x - min_x;
        let inv_s0 = if step_w0_x != 0.0 {
            1.0 / step_w0_x
        } else {
            0.0
        };
        let inv_s1 = if step_w1_x != 0.0 {
            1.0 / step_w1_x
        } else {
            0.0
        };
        let inv_s2 = if step_w2_x != 0.0 {
            1.0 / step_w2_x
        } else {
            0.0
        };

        for y in min_y..max_y {
            let v0_row = row_w0 + b0;
            let v1_row = row_w1 + b1;
            let v2_row = row_w2 + b2;

            let mut k_lo = 0_i32;
            let mut k_hi = span_limit;
            if tighten_edge_span(v0_row, step_w0_x, inv_s0, &mut k_lo, &mut k_hi)
                && tighten_edge_span(v1_row, step_w1_x, inv_s1, &mut k_lo, &mut k_hi)
                && tighten_edge_span(v2_row, step_w2_x, inv_s2, &mut k_lo, &mut k_hi)
            {
                // Verifikasi presisi batas 1-piksel agar bebas celah antar segitiga bersebelahan
                while k_lo < k_hi {
                    let kf = k_lo as f32;
                    if v0_row + kf * step_w0_x >= 0.0
                        && v1_row + kf * step_w1_x >= 0.0
                        && v2_row + kf * step_w2_x >= 0.0
                    {
                        break;
                    }
                    k_lo += 1;
                }
                while k_lo < k_hi {
                    let kf = (k_hi - 1) as f32;
                    if v0_row + kf * step_w0_x >= 0.0
                        && v1_row + kf * step_w1_x >= 0.0
                        && v2_row + kf * step_w2_x >= 0.0
                    {
                        break;
                    }
                    k_hi -= 1;
                }
                if k_lo < k_hi {
                    let row_off = (y as usize) * stride;
                    let xs = (min_x + k_lo) as usize;
                    let xe = (min_x + k_hi) as usize;
                    blend_span_const_premul(&mut fb[row_off + xs..row_off + xe], const_src);
                }
            }

            row_w0 += step_w0_y;
            row_w1 += step_w1_y;
            row_w2 += step_w2_y;
        }
        return;
    }

    for y in min_y..max_y {
        let mut w0 = row_w0;
        let mut w1 = row_w1;
        let mut w2 = row_w2;
        let row_off = (y as usize) * stride;

        for x in min_x..max_x {
            if w0 + b0 >= 0.0 && w1 + b1 >= 0.0 && w2 + b2 >= 0.0 {
                let l0 = w0 * inv_area;
                let l1 = w1 * inv_area;
                let l2 = w2 * inv_area;

                let vc = if col_varies {
                    [
                        (c0[0] as f32 * l0 + c1[0] as f32 * l1 + c2[0] as f32 * l2 + 0.5)
                            .clamp(0.0, 255.0) as u8,
                        (c0[1] as f32 * l0 + c1[1] as f32 * l1 + c2[1] as f32 * l2 + 0.5)
                            .clamp(0.0, 255.0) as u8,
                        (c0[2] as f32 * l0 + c1[2] as f32 * l1 + c2[2] as f32 * l2 + 0.5)
                            .clamp(0.0, 255.0) as u8,
                        (c0[3] as f32 * l0 + c1[3] as f32 * l1 + c2[3] as f32 * l2 + 0.5)
                            .clamp(0.0, 255.0) as u8,
                    ]
                } else {
                    c0
                };

                let tc = if uv_varies {
                    let u = u0 * l0 + u1 * l1 + u2 * l2;
                    let v = v0 * l0 + v1 * l1 + v2 * l2;
                    tex.sample_level_bilinear(mip, u, v)
                } else {
                    const_tex
                };

                let src = mul_px(vc, tc);

                if src != [0, 0, 0, 0] {
                    let idx = row_off + (x as usize);
                    fb[idx] = blend_over(src, fb[idx]);
                }
            }
            w0 += step_w0_x;
            w1 += step_w1_x;
            w2 += step_w2_x;
        }

        row_w0 += step_w0_y;
        row_w1 += step_w1_y;
        row_w2 += step_w2_y;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use egui::{pos2, Color32, ColorImage};

    use super::*;

    #[test]
    fn premultiplied_porter_duff_over_blends_accurately() {
        assert_eq!(
            blend_over([10, 20, 30, 255], [90, 90, 90, 255]),
            [10, 20, 30, 255]
        );
        assert_eq!(
            blend_over([0, 0, 0, 0], [40, 50, 60, 255]),
            [40, 50, 60, 255]
        );
        let mid = blend_over([128, 128, 128, 128], [0, 0, 0, 255]);
        assert_eq!(mid, [128, 128, 128, 255]);
    }

    #[test]
    fn software_renderer_paints_solid_axis_aligned_quad_without_seams() {
        let mut r = SoftwareRenderer::new();
        r.resize(16, 16);
        let white_img = ColorImage::filled([2, 2], Color32::WHITE);
        r.apply_texture_delta(
            TextureId::Managed(0),
            &ImageDelta::full(white_img, TextureOptions::LINEAR),
        );

        let mut mesh = Mesh::with_texture(TextureId::Managed(0));
        let cyan = Color32::from_rgb(0x00, 0xC1, 0xCD);
        mesh.vertices = vec![
            Vertex {
                pos: pos2(2.0, 2.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(10.0, 2.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(2.0, 10.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
            Vertex {
                pos: pos2(10.0, 10.0),
                uv: pos2(0.0, 0.0),
                color: cyan,
            },
        ];
        mesh.indices = vec![0, 1, 2, 1, 3, 2];

        let prim = egui::ClippedPrimitive {
            clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 16.0)),
            primitive: Primitive::Mesh(mesh),
        };
        r.paint_primitives(&[prim], 1.0, [0x1C, 0x1C, 0x1C]);

        assert_eq!(r.framebuffer[5 * 16 + 5], pack_rgba(0x00, 0xC1, 0xCD, 0xFF));
        assert_eq!(r.framebuffer[0], pack_rgba(0x1C, 0x1C, 0x1C, 0xFF));
        r.free_texture(TextureId::Managed(0));
        r.release_framebuffer();
        assert!(r.framebuffer.is_empty());
    }

    #[test]
    fn software_renderer_paints_into_strided_external_surface() {
        let mut r = SoftwareRenderer::new();
        let white_img = ColorImage::filled([2, 2], Color32::WHITE);
        r.apply_texture_delta(
            TextureId::Managed(0),
            &ImageDelta::full(white_img, TextureOptions::LINEAR),
        );
        let mut surface = vec![[0u8; 4]; 20 * 12]; // width=12, height=12, stride=20
        r.paint_primitives_into(&mut surface, 12, 12, 20, &[], 1.0, [0x1C, 0x1C, 0x1C]);
        assert_eq!(surface[0], pack_rgba(0x1C, 0x1C, 0x1C, 0xFF));
        assert_eq!(surface[20 + 11], pack_rgba(0x1C, 0x1C, 0x1C, 0xFF));
        // Padding columns beyond width remain untouched
        assert_eq!(surface[15], [0, 0, 0, 0]);
    }

    #[test]
    fn cpu_texture_generates_mipmap_pyramid_for_hd_thumbnails() {
        let img = ColorImage::filled([256, 128], Color32::from_rgb(200, 100, 50));
        let opts = TextureOptions {
            mipmap_mode: Some(TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };
        let tex = CpuTexture::from_image_data(&ImageData::Color(Arc::new(img)), opts, 1);
        assert_eq!(tex.mips.len(), 2);
        assert_eq!((tex.mips[0].width, tex.mips[0].height), (256, 128));
        assert_eq!((tex.mips[1].width, tex.mips[1].height), (128, 64));
    }

    #[test]
    fn cpu_texture_repeat_wrap_mode_tiles_seamlessly() {
        let mut img = ColorImage::filled([2, 2], Color32::from_rgb(10, 20, 30));
        img.pixels[0] = Color32::from_rgb(250, 100, 50);
        let opts = TextureOptions {
            magnification: TextureFilter::Nearest,
            minification: TextureFilter::Nearest,
            wrap_mode: TextureWrapMode::Repeat,
            mipmap_mode: None,
        };
        let tex = CpuTexture::from_image_data(&ImageData::Color(Arc::new(img)), opts, 1);
        let p_base = tex.sample_level_bilinear(&tex.mips[0], 0.25, 0.25);
        let p_tiled = tex.sample_level_bilinear(&tex.mips[0], 2.25, 3.25);
        assert_eq!(p_base, pack_rgba(250, 100, 50, 255));
        assert_eq!(p_tiled, p_base);
    }

    #[test]
    fn hoisted_lut_opaque_fullscreen_repeat_renders_without_clear_artifacts() {
        let mut r = SoftwareRenderer::new();
        r.resize(16, 16);
        let mut img = ColorImage::filled([4, 4], Color32::from_rgb(11, 20, 26));
        img.pixels[0] = Color32::from_rgb(30, 40, 50);
        let opts = TextureOptions {
            magnification: TextureFilter::Linear,
            minification: TextureFilter::Linear,
            wrap_mode: TextureWrapMode::Repeat,
            mipmap_mode: None,
        };
        r.apply_texture_delta(TextureId::Managed(1), &ImageDelta::full(img, opts));

        let mut mesh = Mesh::with_texture(TextureId::Managed(1));
        mesh.vertices = vec![
            Vertex {
                pos: pos2(0.0, 0.0),
                uv: pos2(0.0, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(16.0, 0.0),
                uv: pos2(4.0, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(0.0, 16.0),
                uv: pos2(0.0, 4.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(16.0, 16.0),
                uv: pos2(4.0, 4.0),
                color: Color32::WHITE,
            },
        ];
        mesh.indices = vec![0, 1, 2, 1, 3, 2];
        let prim = egui::ClippedPrimitive {
            clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(16.0, 16.0)),
            primitive: Primitive::Mesh(mesh),
        };
        r.paint_primitives(&[prim], 1.0, [255, 0, 0]);
        assert!(r.framebuffer.iter().all(|p| p[3] == 255));
        assert_eq!(r.framebuffer[0], pack_rgba(30, 40, 50, 255));
        assert_eq!(r.framebuffer[4 * 16 + 4], pack_rgba(30, 40, 50, 255));
    }

    #[test]
    fn paint_primitives_region_matches_full_render_pixel_for_pixel() {
        let mut full = SoftwareRenderer::new();
        let mut partial = SoftwareRenderer::new();
        full.resize(24, 24);
        partial.resize(24, 24);

        let bg_img = ColorImage::filled([4, 4], Color32::from_rgb(11, 20, 26));
        let fg1 = ColorImage::filled([4, 4], Color32::from_rgba_unmultiplied(120, 90, 255, 200));
        let fg2 = ColorImage::filled([4, 4], Color32::from_rgba_unmultiplied(245, 92, 232, 220));
        let bg_opts = TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::LINEAR
        };

        for r in [&mut full, &mut partial] {
            r.apply_texture_delta(
                TextureId::Managed(1),
                &ImageDelta::full(bg_img.clone(), bg_opts),
            );
            r.apply_texture_delta(
                TextureId::Managed(2),
                &ImageDelta::full(fg1.clone(), TextureOptions::LINEAR),
            );
        }

        let make_quad = |tid: TextureId, x0: f32, y0: f32, x1: f32, y1: f32| {
            let mut m = Mesh::with_texture(tid);
            m.vertices = vec![
                Vertex {
                    pos: pos2(x0, y0),
                    uv: pos2(0.0, 0.0),
                    color: Color32::WHITE,
                },
                Vertex {
                    pos: pos2(x1, y0),
                    uv: pos2(1.0, 0.0),
                    color: Color32::WHITE,
                },
                Vertex {
                    pos: pos2(x0, y1),
                    uv: pos2(0.0, 1.0),
                    color: Color32::WHITE,
                },
                Vertex {
                    pos: pos2(x1, y1),
                    uv: pos2(1.0, 1.0),
                    color: Color32::WHITE,
                },
            ];
            m.indices = vec![0, 1, 2, 1, 3, 2];
            egui::ClippedPrimitive {
                clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(24.0, 24.0)),
                primitive: Primitive::Mesh(m),
            }
        };

        let prims = vec![
            make_quad(TextureId::Managed(1), 0.0, 0.0, 24.0, 24.0),
            make_quad(TextureId::Managed(2), 6.0, 6.0, 18.0, 18.0),
        ];

        full.paint_primitives(&prims, 1.0, [11, 20, 26]);
        partial.paint_primitives(&prims, 1.0, [11, 20, 26]);

        // Perbarui tekstur 2 saja lalu render ulang khusus kotak dirty [5, 5, 19, 19]
        full.apply_texture_delta(
            TextureId::Managed(2),
            &ImageDelta::full(fg2.clone(), TextureOptions::LINEAR),
        );
        partial.apply_texture_delta(
            TextureId::Managed(2),
            &ImageDelta::full(fg2, TextureOptions::LINEAR),
        );

        full.paint_primitives(&prims, 1.0, [11, 20, 26]);
        partial.paint_primitives_region(&prims, 1.0, [11, 20, 26], [5, 5, 19, 19]);

        assert_eq!(full.framebuffer, partial.framebuffer);
    }

    #[test]
    fn cached_fullscreen_wallpaper_matches_direct_render_and_invalidates() {
        let mut cached = SoftwareRenderer::new();
        cached.resize(20, 20);
        let mut direct_fb = vec![[0u8; 4]; 20 * 20];

        let mut img_a = ColorImage::filled([4, 4], Color32::from_rgb(11, 20, 26));
        img_a.pixels[0] = Color32::from_rgb(38, 52, 66);
        img_a.pixels[5] = Color32::from_rgb(24, 38, 48);
        let img_b = ColorImage::filled([4, 4], Color32::from_rgb(44, 60, 72));
        let opts = TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::LINEAR
        };

        cached.apply_texture_delta(TextureId::Managed(9), &ImageDelta::full(img_a, opts));

        let mut m = Mesh::with_texture(TextureId::Managed(9));
        m.vertices = vec![
            Vertex {
                pos: pos2(0.0, 0.0),
                uv: pos2(0.0, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(20.0, 0.0),
                uv: pos2(2.5, 0.0),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(0.0, 20.0),
                uv: pos2(0.0, 2.5),
                color: Color32::WHITE,
            },
            Vertex {
                pos: pos2(20.0, 20.0),
                uv: pos2(2.5, 2.5),
                color: Color32::WHITE,
            },
        ];
        m.indices = vec![0, 1, 2, 1, 3, 2];
        let prims = vec![egui::ClippedPrimitive {
            clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(20.0, 20.0)),
            primitive: Primitive::Mesh(m),
        }];

        cached.paint_primitives(&prims, 1.0, [0, 0, 0]);
        cached.paint_primitives_into(&mut direct_fb, 20, 20, 20, &prims, 1.0, [0, 0, 0]);
        assert!(cached.cached_bg.is_some());
        assert_eq!(cached.framebuffer, direct_fb);

        // Perbarui tekstur wallpaper dan pastikan cache otomatis segar ulang
        cached.apply_texture_delta(TextureId::Managed(9), &ImageDelta::full(img_b, opts));
        cached.paint_primitives(&prims, 1.0, [0, 0, 0]);
        cached.paint_primitives_into(&mut direct_fb, 20, 20, 20, &prims, 1.0, [0, 0, 0]);
        assert_eq!(cached.framebuffer, direct_fb);
    }

    #[test]
    fn swar_const_blend_matches_scalar_blend_over_bit_for_bit() {
        let solids = [
            [0, 0, 0, 155],
            [16, 45, 53, 255],
            [0, 100, 110, 128],
            [40, 20, 60, 80],
        ];
        let dsts: Vec<[u8; 4]> = (0..64)
            .map(|i| {
                [
                    (i * 4) as u8,
                    (255 - i * 3) as u8,
                    ((i * 7) & 255) as u8,
                    255,
                ]
            })
            .collect();
        for solid in solids {
            let mut swar_out = dsts.clone();
            blend_span_const_premul(&mut swar_out, solid);
            let scalar_out: Vec<[u8; 4]> = dsts.iter().map(|&d| blend_over(solid, d)).collect();
            assert_eq!(swar_out, scalar_out, "mismatch for solid={solid:?}");
        }
    }

    #[test]
    fn white_alpha_font_quad_matches_scalar_reference_bit_for_bit() {
        let mut pixels = Vec::with_capacity(16);
        for i in 0..16u8 {
            let a = i.saturating_mul(17);
            pixels.push(Color32::from_rgba_premultiplied(a, a, a, a));
        }
        let font_img = ImageData::Color(std::sync::Arc::new(ColorImage {
            size: [4, 4],
            source_size: egui::vec2(4.0, 4.0),
            pixels,
        }));
        let opts = TextureOptions {
            magnification: TextureFilter::Linear,
            minification: TextureFilter::Linear,
            wrap_mode: TextureWrapMode::ClampToEdge,
            mipmap_mode: None,
        };
        let fast_tex = CpuTexture::from_image_data(&font_img, opts, 1);
        assert!(fast_tex.is_white_alpha);

        let mut ref_tex = CpuTexture::from_image_data(&font_img, opts, 1);
        ref_tex.is_white_alpha = false;

        let bg = pack_rgba(0x1C, 0x20, 0x29, 0xFF);
        let mut fb_fast = vec![bg; 16 * 16];
        let mut fb_ref = vec![bg; 16 * 16];
        let col = pack_rgba(0xEA, 0xEE, 0xF5, 0xFF);
        draw_axis_aligned_quad(
            &mut fb_fast,
            16,
            [2.3, 3.7, 13.3, 12.7],
            [0.0, 0.0, 1.0, 1.0],
            col,
            true,
            &fast_tex,
            [0, 0, 16, 16],
        );
        draw_axis_aligned_quad(
            &mut fb_ref,
            16,
            [2.3, 3.7, 13.3, 12.7],
            [0.0, 0.0, 1.0, 1.0],
            col,
            true,
            &ref_tex,
            [0, 0, 16, 16],
        );
        // Jalur 1-kanal memakai bilinear 16-bit presisi penuh (1 kali pembulatan), sehingga
        // maksimal berbeda 1 LSB dari lerp 2-tahap referensi pada koordinat subpiksel pecahan.
        for (idx, (fast_px, ref_px)) in fb_fast.iter().zip(fb_ref.iter()).enumerate() {
            for ch in 0..4 {
                assert!(
                    (fast_px[ch] as i16 - ref_px[ch] as i16).abs() <= 1,
                    "pixel {idx} ch {ch}: fast={fast_px:?} ref={ref_px:?}"
                );
            }
        }
    }

    #[test]
    fn paint_primitives_region_skips_occluded_background_without_visual_diff() {
        let mut fast = SoftwareRenderer::new();
        fast.resize(24, 24);
        let mut direct_fb = vec![[0u8; 4]; 24 * 24];

        let white_img = ImageData::Color(std::sync::Arc::new(ColorImage::filled(
            [2, 2],
            Color32::WHITE,
        )));
        let opts = TextureOptions::NEAREST;
        fast.apply_texture_delta(TextureId::Managed(0), &ImageDelta::full(white_img, opts));

        let make_quad = |min: Pos2, max: Pos2, color: Color32| {
            let mut m = Mesh::with_texture(TextureId::Managed(0));
            m.vertices = vec![
                Vertex {
                    pos: pos2(min.x, min.y),
                    uv: pos2(0.0, 0.0),
                    color,
                },
                Vertex {
                    pos: pos2(max.x, min.y),
                    uv: pos2(0.0, 0.0),
                    color,
                },
                Vertex {
                    pos: pos2(min.x, max.y),
                    uv: pos2(0.0, 0.0),
                    color,
                },
                Vertex {
                    pos: pos2(max.x, max.y),
                    uv: pos2(0.0, 0.0),
                    color,
                },
            ];
            m.indices = vec![0, 1, 2, 1, 3, 2];
            m
        };

        let prims = vec![
            egui::ClippedPrimitive {
                clip_rect: egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(24.0, 24.0)),
                primitive: Primitive::Mesh(make_quad(
                    pos2(0.0, 0.0),
                    pos2(24.0, 24.0),
                    Color32::from_rgb(0xFF, 0x00, 0x00),
                )),
            },
            egui::ClippedPrimitive {
                clip_rect: egui::Rect::from_min_max(pos2(4.0, 4.0), pos2(20.0, 20.0)),
                primitive: Primitive::Mesh(make_quad(
                    pos2(3.0, 3.0),
                    pos2(21.0, 21.0),
                    Color32::from_rgb(0x13, 0x16, 0x1C),
                )),
            },
            egui::ClippedPrimitive {
                clip_rect: egui::Rect::from_min_max(pos2(4.0, 4.0), pos2(20.0, 20.0)),
                primitive: Primitive::Mesh(make_quad(
                    pos2(8.0, 8.0),
                    pos2(16.0, 16.0),
                    Color32::from_rgb(0x00, 0xC8, 0xD2),
                )),
            },
        ];

        assert_eq!(
            last_opaque_quad_covering_region(&prims, &fast.textures, 1.0, [4, 4, 20, 20]),
            Some(1)
        );

        fast.paint_primitives(&prims, 1.0, [0, 0, 0]);
        fast.paint_primitives_region(&prims, 1.0, [0, 0, 0], [4, 4, 20, 20]);
        fast.paint_primitives_into(&mut direct_fb, 24, 24, 24, &prims, 1.0, [0, 0, 0]);
        assert_eq!(fast.framebuffer, direct_fb);
    }

    #[test]
    fn real_egui_scroll_mesh_backdrop_triggers_opaque_occluder_skip() {
        let ctx = egui::Context::default();
        let sheet_bg = Color32::from_rgb(0x13, 0x16, 0x1C);
        let group_bg = Color32::from_rgb(0x1C, 0x20, 0x29);

        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                pos2(0.0, 0.0),
                egui::vec2(360.0, 800.0),
            )),
            ..Default::default()
        };
        let mut renderer = SoftwareRenderer::new();
        renderer.resize(720, 1600);
        let mut out = egui::FullOutput::default();
        for step in 0..4 {
            let mut frame_input = raw_input.clone();
            frame_input.time = Some(step as f64 * 0.25);
            out = ctx.run(frame_input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(Color32::from_rgb(0x0A, 0x12, 0x18)))
                    .show(ctx, |ui| {
                        ui.label("Home");
                    });
                egui::Area::new(egui::Id::new("test_scrim"))
                    .order(egui::Order::Middle)
                    .fixed_pos(pos2(0.0, 0.0))
                    .show(ctx, |ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(360.0, 800.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            r,
                            egui::CornerRadius::ZERO,
                            Color32::from_black_alpha(155),
                        );
                    });
                egui::Area::new(egui::Id::new("test_sheet"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, 0.0))
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(sheet_bg)
                            .corner_radius(egui::CornerRadius {
                                nw: 26,
                                ne: 26,
                                sw: 0,
                                se: 0,
                            })
                            .inner_margin(egui::Margin::same(16))
                            .show(ui, |ui| {
                                ui.set_width(328.0);
                                ui.label("Header");
                                crate::ui::android_ui::android_smooth_scroll_vertical(
                                    ui,
                                    "test_sheet_scroll",
                                    Some(380.0),
                                    [false, true],
                                    Some(sheet_bg),
                                    |ui| {
                                        for i in 0..12 {
                                            egui::Frame::NONE
                                                .fill(group_bg)
                                                .corner_radius(egui::CornerRadius::same(16))
                                                .inner_margin(egui::Margin::same(12))
                                                .show(ui, |ui| {
                                                    ui.label(format!(
                                                        "Baris format {i} - 1080p MP4"
                                                    ));
                                                });
                                        }
                                    },
                                );
                                ui.label("Footer");
                            });
                    });
            });
            for (id, delta) in &out.textures_delta.set {
                renderer.apply_texture_delta(*id, delta);
            }
        }

        let prims = ctx.tessellate(out.shapes, 2.0);
        // Hitung kotak kotor persis seperti `collect_primitive_digests` (bantalan +-2 px terklip)
        let scroll_reg = prims
            .iter()
            .filter_map(|cp| {
                let Primitive::Mesh(m) = &cp.primitive else {
                    return None;
                };
                let w = ((cp.clip_rect.max.x - cp.clip_rect.min.x) * 2.0).round() as i32;
                let h = ((cp.clip_rect.max.y - cp.clip_rect.min.y) * 2.0).round() as i32;
                if !(500..=700).contains(&w) || !(500..=820).contains(&h) {
                    return None;
                }
                let cx0 = (cp.clip_rect.min.x * 2.0).floor() as i32;
                let cy0 = (cp.clip_rect.min.y * 2.0).floor() as i32;
                let cx1 = (cp.clip_rect.max.x * 2.0).ceil() as i32;
                let cy1 = (cp.clip_rect.max.y * 2.0).ceil() as i32;
                let mut min_x = f32::INFINITY;
                let mut min_y = f32::INFINITY;
                let mut max_x = f32::NEG_INFINITY;
                let mut max_y = f32::NEG_INFINITY;
                for v in &m.vertices {
                    min_x = min_x.min(v.pos.x * 2.0);
                    min_y = min_y.min(v.pos.y * 2.0);
                    max_x = max_x.max(v.pos.x * 2.0);
                    max_y = max_y.max(v.pos.y * 2.0);
                }
                Some([
                    ((min_x.floor() as i32) - 2).max(cx0).clamp(0, 720),
                    ((min_y.floor() as i32) - 2).max(cy0).clamp(0, 1600),
                    ((max_x.ceil() as i32) + 2).min(cx1).clamp(0, 720),
                    ((max_y.ceil() as i32) + 2).min(cy1).clamp(0, 1600),
                ])
            })
            .next()
            .expect("clip rect ScrollArea harus ditemukan");

        let occ = last_opaque_quad_covering_region(&prims, &renderer.textures, 2.0, scroll_reg);
        assert!(
            occ.is_some_and(|idx| idx >= 1),
            "occluder harus melewati wallpaper/scrim/sheet frame di prim[0], got occ={occ:?} total={}",
            prims.len()
        );
    }
}
