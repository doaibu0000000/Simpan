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
}

impl CpuTexture {
    fn from_image_data(image: &ImageData, options: TextureOptions) -> Self {
        let ImageData::Color(color_img) = image;
        let width = color_img.size[0];
        let height = color_img.size[1];
        let mut pixels = Vec::with_capacity(color_img.pixels.len());
        for c in &color_img.pixels {
            pixels.push(pack_rgba(c.r(), c.g(), c.b(), c.a()));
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
        };
        tex.rebuild_mipmaps_if_needed();
        tex
    }

    fn update_subrect(&mut self, pos: [usize; 2], image: &ImageData) {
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
                base.pixels[dst_off + x] = pack_rgba(c.r(), c.g(), c.b(), c.a());
            }
        }
        if let Some(&first) = base.pixels.first() {
            self.uv_zero = first;
        }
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

pub(crate) struct SoftwareRenderer {
    pub(crate) width: usize,
    pub(crate) height: usize,
    pub(crate) framebuffer: Vec<[u8; 4]>,
    textures: HashMap<TextureId, CpuTexture>,
}

impl SoftwareRenderer {
    pub(crate) fn new() -> Self {
        Self {
            width: 0,
            height: 0,
            framebuffer: Vec::new(),
            textures: HashMap::new(),
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn resize(&mut self, width: usize, height: usize) {
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.framebuffer
                .resize(width * height, pack_rgba(0x1C, 0x1C, 0x1C, 0xFF));
            if self.framebuffer.capacity() > width * height + 262_144 {
                self.framebuffer.shrink_to_fit();
            }
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn release_framebuffer(&mut self) {
        self.width = 0;
        self.height = 0;
        self.framebuffer = Vec::new();
    }

    pub(crate) fn apply_texture_delta(&mut self, id: TextureId, delta: &ImageDelta) {
        if let Some(pos) = delta.pos {
            if let Some(tex) = self.textures.get_mut(&id) {
                tex.update_subrect(pos, &delta.image);
                return;
            }
        }
        let tex = CpuTexture::from_image_data(&delta.image, delta.options);
        self.textures.insert(id, tex);
    }

    pub(crate) fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    #[cfg(any(windows, test))]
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
        let mut fb = std::mem::take(&mut self.framebuffer);
        self.paint_primitives_into(&mut fb, w, h, w, primitives, pixels_per_point, clear_rgb);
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
        let clear_px = pack_rgba(clear_rgb[0], clear_rgb[1], clear_rgb[2], 0xFF);
        if stride == width {
            fb[..width * height].fill(clear_px);
        } else {
            for y in 0..height {
                let row = y * stride;
                fb[row..row + width].fill(clear_px);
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
        if solid[3] == 255 {
            for y in y_start..y_end {
                let row_off = (y as usize) * stride;
                fb[row_off + xs..row_off + xe].fill(solid);
            }
        } else {
            for y in y_start..y_end {
                let row_off = (y as usize) * stride;
                for px in &mut fb[row_off + xs..row_off + xe] {
                    *px = blend_over(solid, *px);
                }
            }
        }
        return;
    }

    let rw = rx1 - rx0;
    let rh = ry1 - ry0;
    let du_dx = (uv_rect[2] - uv_rect[0]) / rw;
    let dv_dy = (uv_rect[3] - uv_rect[1]) / rh;
    let (tw, th) = tex.base_size();
    let texel_step = (du_dx * tw).abs().max((dv_dy * th).abs());
    let mip = tex.select_mip(texel_step);

    let is_white_tint = col == [255, 255, 255, 255];

    for y in y_start..y_end {
        let py = y as f32 + 0.5;
        let v = uv_rect[1] + (py - ry0) * dv_dy;
        let row_off = (y as usize) * stride;
        let mut u = uv_rect[0] + ((x_start as f32 + 0.5) - rx0) * du_dx;

        for x in x_start..x_end {
            let texel = tex.sample_level_bilinear(mip, u, v);
            let src = if is_white_tint {
                texel
            } else {
                mul_px(col, texel)
            };
            if src != [0, 0, 0, 0] {
                let idx = row_off + (x as usize);
                fb[idx] = blend_over(src, fb[idx]);
            }
            u += du_dx;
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

    let const_src = if !col_varies && !uv_varies {
        mul_px(c0, const_tex)
    } else {
        [0, 0, 0, 0]
    };

    for y in min_y..max_y {
        let mut w0 = row_w0;
        let mut w1 = row_w1;
        let mut w2 = row_w2;
        let row_off = (y as usize) * stride;

        for x in min_x..max_x {
            if w0 + b0 >= 0.0 && w1 + b1 >= 0.0 && w2 + b2 >= 0.0 {
                let src = if !col_varies && !uv_varies {
                    const_src
                } else {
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

                    mul_px(vc, tc)
                };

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
        let tex = CpuTexture::from_image_data(&ImageData::Color(Arc::new(img)), opts);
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
        let tex = CpuTexture::from_image_data(&ImageData::Color(Arc::new(img)), opts);
        let p_base = tex.sample_level_bilinear(&tex.mips[0], 0.25, 0.25);
        let p_tiled = tex.sample_level_bilinear(&tex.mips[0], 2.25, 3.25);
        assert_eq!(p_base, pack_rgba(250, 100, 50, 255));
        assert_eq!(p_tiled, p_base);
    }
}
